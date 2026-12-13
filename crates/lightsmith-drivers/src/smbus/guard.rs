// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! The address guard every SMBus driver goes through (docs/PLAN.md §5 "SMBus safety rules").
//!
//! - A driver names the addresses it may touch; any transaction to another address is an
//!   `internal` error that never reaches the bus (reads included).
//! - Writes to the SPD EEPROM / SPD5 hub (`0x50`-`0x57`) and to the DDR4 SPD page-select and
//!   write-protect addresses (`0x30`-`0x37`) are refused for every driver, whatever its list
//!   says. There is no way around this check.
//! - [`WritePolicy`] repeats that ban below every driver (in the host handle and inside the
//!   PawnIO backend), and adds the DDR5 ban (`0x10`-`0x17`, `0x48`-`0x4F`, `0x58`-`0x5F`)
//!   on any machine not positively identified as DDR4.
//!
//! The per-family address tables live here too, so the full set of addresses Lightsmith can
//! ever put on an SMBus is visible in one file.

use std::fmt;
use std::sync::OnceLock;

use lightsmith_core::{Error, Result};

use crate::i2c::{I2cBus, check_addr};

/// Error reason: an address outside the driver's allow-list.
pub const REASON_ADDRESS_NOT_ALLOWED: &str = "address_not_allowed";
/// Error reason: a write to a protected address (SPD, SPD page select / write protect).
pub const REASON_PROTECTED_ADDRESS: &str = "protected_address";

/// Whether a write to `addr` is forbidden for every driver: `0x30`-`0x37` (DDR4 SPD page
/// select `0x36`/`0x37` and the EE1004 write-protect commands) and `0x50`-`0x57` (SPD
/// EEPROM, DDR5 SPD5 hub). Source: docs/protocols/smbus-dram.md "Risks and the safeguards".
pub const fn is_write_protected(addr: u8) -> bool {
    matches!(addr, 0x30..=0x37 | 0x50..=0x57)
}

/// Whether a write to `addr` is forbidden on a machine that is not positively DDR4 (DDR5 or
/// undetermined): the DDR5 sideband device ranges `0x10`-`0x17` (temperature sensor TS0),
/// `0x48`-`0x4F` (PMIC) and `0x58`-`0x5F` (RCD on registered modules; the DDR4 RGB addresses
/// on a DDR4 machine). TS1 (`0x30`-`0x37`) and the SPD5 hub (`0x50`-`0x57`) are covered by
/// [`is_write_protected`]. Source: docs/protocols/smbus-dram.md "Implementation notes".
pub const fn is_ddr5_write_banned(addr: u8) -> bool {
    matches!(addr, 0x10..=0x17 | 0x48..=0x4F | 0x58..=0x5F)
}

/// Memory generation of the whole machine, from the read-only SPD evidence of every host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemoryGeneration {
    /// At least one slot is positively DDR4 and no slot is (or may be) DDR5.
    Ddr4,
    /// At least one slot is DDR5, or reads `0x51` at byte 0 (an SPD5 hub).
    Ddr5,
    /// No positive evidence either way (no SPD answered, or only unclassified bytes).
    Undetermined,
}

impl fmt::Display for MemoryGeneration {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Ddr4 => "DDR4",
            Self::Ddr5 => "DDR5",
            Self::Undetermined => "undetermined",
        })
    }
}

/// The address-level write policy of one host, applied below every driver: in the host
/// handle ([`super::host::Host`]) and in the PawnIO backend before the SMBus mutex is taken.
///
/// The SPD / page-select ban ([`is_write_protected`]) always applies. The DDR5 ban
/// ([`is_ddr5_write_banned`]) applies until the machine's memory generation is fixed as
/// [`MemoryGeneration::Ddr4`]; the generation can be fixed exactly once, right after the
/// host is bound and the SPD type bytes of every host were read.
#[derive(Debug, Default)]
pub struct WritePolicy {
    generation: OnceLock<MemoryGeneration>,
}

impl WritePolicy {
    pub fn new() -> Self {
        Self::default()
    }

    /// Fix the machine's memory generation. A second call with another value is refused.
    pub fn fix(&self, generation: MemoryGeneration) -> Result<()> {
        let fixed = *self.generation.get_or_init(|| generation);
        if fixed == generation {
            Ok(())
        } else {
            Err(Error::internal(format!(
                "the memory generation of this SMBus host is already fixed as {fixed}; refused to change it to {generation}"
            )))
        }
    }

    /// The fixed generation, if any.
    pub fn generation(&self) -> Option<MemoryGeneration> {
        self.generation.get().copied()
    }

    /// Refuse any transfer, reads included, to `0x30`-`0x37`: on DDR4 a read there starts
    /// with a write-addressed phase that acts as an SPD page select or write-protect
    /// command (`internal`, reason [`REASON_PROTECTED_ADDRESS`]); nothing is sent.
    pub fn check_access(&self, addr: u8) -> Result<()> {
        check_addr(addr)?;
        if matches!(addr, 0x30..=0x37) {
            return Err(Error::internal(format!(
                "refused a transfer to SMBus address 0x{addr:02x} (SPD page select / write protect range)"
            ))
            .with_reason(REASON_PROTECTED_ADDRESS));
        }
        Ok(())
    }

    /// Refuse a write to `addr` that this policy forbids (`internal`, reason
    /// [`REASON_PROTECTED_ADDRESS`]); nothing is sent.
    pub fn check_write(&self, addr: u8) -> Result<()> {
        check_addr(addr)?;
        if is_write_protected(addr) {
            return Err(Error::internal(format!(
                "refused a write to protected SMBus address 0x{addr:02x} (SPD / page select)"
            ))
            .with_reason(REASON_PROTECTED_ADDRESS));
        }
        if is_ddr5_write_banned(addr) && self.generation() != Some(MemoryGeneration::Ddr4) {
            let generation = self.generation().unwrap_or(MemoryGeneration::Undetermined);
            return Err(Error::internal(format!(
                "refused a write to SMBus address 0x{addr:02x}: the memory generation of this machine is {generation}, and that address may belong to a DDR5 module device"
            ))
            .with_reason(REASON_PROTECTED_ADDRESS));
        }
        Ok(())
    }
}

/// SPD EEPROM / SPD5 hub addresses, one per DIMM slot. Read-only (type bytes only).
/// Source: JEDEC SPD addressing; OpenRGB `SPDAccessor/SPDDetector.cpp` (scan of 0x50-0x57).
pub const SPD_ADDRESSES: &[u8] = &[0x50, 0x51, 0x52, 0x53, 0x54, 0x55, 0x56, 0x57];

/// ENE DIMM controllers: the shared power-on address `0x77` first, then the addresses
/// OpenRGB remaps modules to (other software may already have moved them there).
/// Source: OpenRGB `Controllers/ENESMBusController/ENESMBusControllerDetect.cpp`
/// (`ene_ram_addresses`), docs/protocols/asus.md §13.
pub const ENE_DRAM_ADDRESSES: &[u8] = &[
    0x77, 0x70, 0x71, 0x72, 0x73, 0x74, 0x75, 0x76, 0x4F, 0x66, 0x67, 0x39, 0x3A, 0x3B, 0x3C, 0x3D,
];

/// The shared address all ENE DIMM controllers answer at after power-on.
pub const ENE_SHARED_ADDRESS: u8 = 0x77;

/// Addresses Lightsmith itself remaps ENE DIMM controllers to (`[smbus] allow_remap`).
/// A deliberate subset of [`ENE_DRAM_ADDRESSES`]: `0x4F` (Aura motherboard / DDR5 PMIC
/// range), `0x66`/`0x67` (Aura GPU address) and `0x39`-`0x3D` are never used as targets.
pub const ENE_REMAP_TARGETS: &[u8] = &[0x70, 0x71, 0x72, 0x73, 0x74, 0x75, 0x76];

/// ENE (ASUS Aura) motherboard controllers. Source: OpenRGB `ENESMBusControllerDetect.cpp`
/// (`aura_mobo_addresses`), docs/protocols/asus.md §13.
pub const ENE_MOBO_ADDRESSES: &[u8] = &[0x40, 0x4E, 0x4F];

/// T-Force Xtreem ARGB controllers: shared `0x77` and OpenRGB's remap targets.
/// Source: OpenRGB `Controllers/TForceXtreemController/TForceXtreemControllerDetect.cpp`
/// (`xtreem_ram_addresses`), docs/protocols/teamgroup.md §2. Upstream also lists `0x78`;
/// that is the reserved 10-bit-address prefix (`0x78`-`0x7B`), which the I2C layer never
/// addresses, so it is left out.
pub const XTREEM_ADDRESSES: &[u8] = &[
    0x77, 0x70, 0x71, 0x72, 0x73, 0x74, 0x75, 0x76, 0x39, 0x3A, 0x3B, 0x3C, 0x3D,
];

/// Kingston FURY DDR4 controllers: `0x58` + slot. Source: OpenRGB
/// `Controllers/KingstonFuryDRAMController/KingstonFuryDRAMController.h`
/// (`FURY_BASE_ADDR_DDR4`), docs/protocols/kingston-fury.md §1.
pub const FURY_DDR4_BASE: u8 = 0x58;
/// Kingston FURY DDR5 controllers: `0x60` + slot (`FURY_BASE_ADDR_DDR5`, same sources).
pub const FURY_DDR5_BASE: u8 = 0x60;
/// Every FURY address (`0x58`-`0x5F` DDR4, `0x60`-`0x67` DDR5).
pub const FURY_ADDRESSES: &[u8] = &[
    0x58, 0x59, 0x5A, 0x5B, 0x5C, 0x5D, 0x5E, 0x5F, 0x60, 0x61, 0x62, 0x63, 0x64, 0x65, 0x66, 0x67,
];

/// Corsair Vengeance RGB (original DDR4, one LED): SPD address + 8 (`0x58`-`0x5F`) and
/// SPD address - 0x40 + 8 (`0x18`-`0x1F`). Source: OpenRGB
/// `Controllers/CorsairVengeanceController/CorsairVengeanceControllerDetect.cpp`,
/// docs/protocols/corsair.md §10.
pub const CORSAIR_ADDRESSES: &[u8] = &[
    0x58, 0x59, 0x5A, 0x5B, 0x5C, 0x5D, 0x5E, 0x5F, 0x18, 0x19, 0x1A, 0x1B, 0x1C, 0x1D, 0x1E, 0x1F,
];

/// A bus view restricted to `allowed` addresses, with the protected-address write ban.
/// Every SMBus driver and the scan talk to the bus only through a `Guard`.
pub struct Guard<'a> {
    bus: &'a mut dyn I2cBus,
    allowed: &'a [u8],
    owner: &'static str,
}

impl<'a> Guard<'a> {
    /// `owner` names the driver (or `scan`) in refusal messages.
    pub fn new(bus: &'a mut dyn I2cBus, allowed: &'a [u8], owner: &'static str) -> Self {
        Self {
            bus,
            allowed,
            owner,
        }
    }

    fn check(&self, addr: u8, write: bool) -> Result<()> {
        check_addr(addr)?;
        if write && is_write_protected(addr) {
            return Err(Error::internal(format!(
                "{}: refused a write to protected SMBus address 0x{addr:02x} (SPD / page select)",
                self.owner
            ))
            .with_reason(REASON_PROTECTED_ADDRESS));
        }
        if !self.allowed.contains(&addr) {
            return Err(Error::internal(format!(
                "{}: SMBus address 0x{addr:02x} is not on this driver's allow-list",
                self.owner
            ))
            .with_reason(REASON_ADDRESS_NOT_ALLOWED));
        }
        Ok(())
    }
}

impl I2cBus for Guard<'_> {
    fn label(&self) -> String {
        self.bus.label()
    }
    fn read_byte(&mut self, addr: u8) -> Result<u8> {
        self.check(addr, false)?;
        self.bus.read_byte(addr)
    }
    fn read_byte_data(&mut self, addr: u8, command: u8) -> Result<u8> {
        self.check(addr, false)?;
        self.bus.read_byte_data(addr, command)
    }
    fn read_word_data(&mut self, addr: u8, command: u8) -> Result<u16> {
        self.check(addr, false)?;
        self.bus.read_word_data(addr, command)
    }
    fn read_block_data(&mut self, addr: u8, command: u8) -> Result<Vec<u8>> {
        self.check(addr, false)?;
        self.bus.read_block_data(addr, command)
    }
    fn write_byte(&mut self, addr: u8, value: u8) -> Result<()> {
        self.check(addr, true)?;
        self.bus.write_byte(addr, value)
    }
    fn write_byte_data(&mut self, addr: u8, command: u8, value: u8) -> Result<()> {
        self.check(addr, true)?;
        self.bus.write_byte_data(addr, command, value)
    }
    fn write_word_data(&mut self, addr: u8, command: u8, value: u16) -> Result<()> {
        self.check(addr, true)?;
        self.bus.write_word_data(addr, command, value)
    }
    fn write_block_data(&mut self, addr: u8, command: u8, data: &[u8]) -> Result<()> {
        self.check(addr, true)?;
        self.bus.write_block_data(addr, command, data)
    }
    fn i2c_write(&mut self, addr: u8, data: &[u8]) -> Result<()> {
        self.check(addr, true)?;
        self.bus.i2c_write(addr, data)
    }
    fn i2c_read(&mut self, addr: u8, buf: &mut [u8]) -> Result<()> {
        self.check(addr, false)?;
        self.bus.i2c_read(addr, buf)
    }
    fn begin_group(&mut self) -> Result<()> {
        self.bus.begin_group()
    }
    fn end_group(&mut self) {
        self.bus.end_group()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i2c::FakeI2c;

    #[test]
    fn protected_writes_never_reach_the_bus_even_when_allow_listed() {
        let all: Vec<u8> = (0x08..=0x77).collect();
        let mut bus = FakeI2c::new()
            .with_registers(0x50, [])
            .with_registers(0x36, [])
            .with_registers(0x58, []);
        {
            let mut g = Guard::new(&mut bus, &all, "test");
            for addr in (0x30..=0x37).chain(0x50..=0x57) {
                for e in [
                    g.write_byte(addr, 0).unwrap_err(),
                    g.write_byte_data(addr, 0, 0).unwrap_err(),
                    g.write_word_data(addr, 0, 0).unwrap_err(),
                    g.write_block_data(addr, 0, &[0]).unwrap_err(),
                    g.i2c_write(addr, &[0]).unwrap_err(),
                ] {
                    assert_eq!(e.reason(), Some(REASON_PROTECTED_ADDRESS));
                    assert_eq!(e.code(), lightsmith_core::ErrorCode::Internal);
                }
            }
            // Reads of an allowed SPD address pass; writes elsewhere pass.
            g.read_byte_data(0x50, 0).unwrap();
            g.write_byte_data(0x58, 1, 2).unwrap();
        }
        assert_eq!(bus.writes().len(), 1);
    }

    #[test]
    fn addresses_off_the_list_are_refused_for_reads_too() {
        let mut bus = FakeI2c::new().with_registers(0x40, []);
        {
            let mut g = Guard::new(&mut bus, &[0x77], "test");
            let e = g.read_byte_data(0x40, 0).unwrap_err();
            assert_eq!(e.reason(), Some(REASON_ADDRESS_NOT_ALLOWED));
            assert!(g.write_byte_data(0x40, 0, 0).is_err());
        }
        assert!(bus.ops().is_empty());
    }

    #[test]
    fn write_policy_bans_ddr5_ranges_until_ddr4_is_fixed() {
        let p = WritePolicy::new();
        for a in [0x10, 0x17, 0x48, 0x4F, 0x58, 0x5F] {
            assert_eq!(
                p.check_write(a).unwrap_err().reason(),
                Some(REASON_PROTECTED_ADDRESS)
            );
        }
        p.check_write(0x77).unwrap();
        p.check_write(0x40).unwrap();
        p.fix(MemoryGeneration::Ddr4).unwrap();
        p.check_write(0x58).unwrap();
        p.check_write(0x4F).unwrap();
        assert!(p.check_write(0x50).is_err());
        assert!(p.check_write(0x36).is_err());
        // Fixed once: the same value is accepted, another is refused.
        p.fix(MemoryGeneration::Ddr4).unwrap();
        assert!(p.fix(MemoryGeneration::Ddr5).is_err());
        assert_eq!(p.generation(), Some(MemoryGeneration::Ddr4));

        let p = WritePolicy::new();
        p.fix(MemoryGeneration::Ddr5).unwrap();
        assert!(p.check_write(0x4E).is_err());
        let p = WritePolicy::new();
        p.fix(MemoryGeneration::Undetermined).unwrap();
        assert!(p.check_write(0x5A).is_err());
    }

    #[test]
    fn family_tables_never_list_protected_addresses() {
        for table in [
            ENE_DRAM_ADDRESSES,
            ENE_REMAP_TARGETS,
            ENE_MOBO_ADDRESSES,
            XTREEM_ADDRESSES,
            FURY_ADDRESSES,
            CORSAIR_ADDRESSES,
        ] {
            for &a in table {
                assert!(!is_write_protected(a), "0x{a:02x}");
                check_addr(a).unwrap();
            }
        }
        for &t in ENE_REMAP_TARGETS {
            assert!(ENE_DRAM_ADDRESSES.contains(&t));
        }
    }
}
