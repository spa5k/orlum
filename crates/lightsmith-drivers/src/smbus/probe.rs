// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! Read-only evidence gathering: what the bus scan and the probe example learn from a host
//! without sending a single write.
//!
//! Every access goes through [`ReadOnly`] (writes are refused before the bus) and through a
//! per-family [`Guard`] (addresses off the family's table are refused). There is no SMBus
//! quick command, no SPD page select, no ENE register-pointer write and no remap here. A
//! family that cannot be recognised by plain reads gets a candidate from the read-only
//! evidence, and the remaining identification happens in the driver's `open()`.

use std::time::Duration;

use super::guard::{
    CORSAIR_ADDRESSES, ENE_DRAM_ADDRESSES, ENE_MOBO_ADDRESSES, FURY_ADDRESSES, FURY_DDR4_BASE,
    FURY_DDR5_BASE, Guard, SPD_ADDRESSES, XTREEM_ADDRESSES,
};
use super::host::HostInfo;
use crate::i2c::{I2cBus, ReadOnly};

/// Delay between SPD transactions (OpenRGB `SPDAccessor`: 1 ms).
pub const SPD_DELAY: Duration = Duration::from_millis(1);
/// Delay after probing one controller address (OpenRGB ENE detector: 1 ms).
pub const ADDRESS_DELAY: Duration = Duration::from_millis(1);
/// Delay around Kingston FURY transactions (OpenRGB `FURY_DELAY`: 10 ms).
pub const FURY_DELAY: Duration = Duration::from_millis(10);

/// ENE mirror registers: `0xA0..=0xAF` read back `0x00..=0x0F`.
pub const ENE_MIRROR: (u8, u8, u8) = (0xA0, 0xAF, 0xA0);
/// T-Force Xtreem mirror registers: `0x90..=0xA0` read back `reg - 0x80`.
pub const XTREEM_MIRROR: (u8, u8, u8) = (0x90, 0xA0, 0x80);
/// Corsair Vengeance RGB signature: registers `0xA0..=0xAF` all read `0xBA`.
pub const CORSAIR_SIGNATURE: (u8, u8, u8) = (0xA0, 0xAF, 0xBA);

/// Memory generation read from the SPD type bytes that are readable without paging.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpdKind {
    /// DDR4 EE1004 with page 0 selected: byte 2 (memory type) is `0x0C`.
    Ddr4,
    /// DDR5 SPD5 hub: register 0 is `0x51` and register 1 masked with `0xEF` is `0x08`.
    Ddr5,
    /// Something answered, but the bytes match neither (e.g. DDR4 with page 1 selected).
    Unknown,
}

/// A populated SPD slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpdSlot {
    pub slot: u8,
    pub addr: u8,
    /// Bytes 0, 1, 2 (only the ones read before a failure).
    pub bytes: Vec<u8>,
    pub kind: SpdKind,
}

/// Classify SPD bytes 0..=2.
pub fn classify_spd(bytes: &[u8]) -> SpdKind {
    match bytes {
        [0x51, b1, ..] if b1 & 0xEF == 0x08 => SpdKind::Ddr5,
        [_, _, 0x0C, ..] => SpdKind::Ddr4,
        _ => SpdKind::Unknown,
    }
}

/// Result of a mirror / signature register test at one address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MirrorEvidence {
    pub addr: u8,
    /// Whether the first read was acknowledged.
    pub ack: bool,
    /// Bytes read, in register order, up to and including the first mismatch.
    pub read: Vec<u8>,
    pub passed: bool,
}

/// Read-only evidence at a Kingston FURY address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FuryEvidence {
    pub slot: u8,
    pub addr: u8,
    pub ddr5: bool,
    pub ack: bool,
    /// Words read from registers 1..=4 (without a begin-transaction write).
    pub words: Vec<u16>,
    /// The high bytes of registers 1..=4 spell `FURY`.
    pub signature: bool,
    /// High byte of register 6, when the signature was seen.
    pub model: Option<u8>,
}

/// Everything the read-only scan learned about one host.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HostEvidence {
    pub spd: Vec<SpdSlot>,
    pub corsair: Vec<MirrorEvidence>,
    pub fury: Vec<FuryEvidence>,
    pub ene_dram: Vec<MirrorEvidence>,
    pub xtreem: Vec<MirrorEvidence>,
    pub ene_mobo: Vec<MirrorEvidence>,
}

impl HostEvidence {
    pub fn any_ddr5(&self) -> bool {
        self.spd.iter().any(|s| s.kind == SpdKind::Ddr5)
    }

    /// A DDR4 (or not-yet-classified) module is present: DDR4-only families are probed.
    pub fn ddr4_possible(&self) -> bool {
        self.spd.iter().any(|s| s.kind != SpdKind::Ddr5)
    }
}

/// Read `first..=last` with read-byte-data; each must equal `expect(reg)`. Stops at the first
/// nack or mismatch.
fn mirror_test(
    bus: &mut dyn I2cBus,
    addr: u8,
    (first, last, k): (u8, u8, u8),
    expect: fn(u8, u8) -> u8,
) -> MirrorEvidence {
    let mut ev = MirrorEvidence {
        addr,
        ack: false,
        read: Vec::new(),
        passed: false,
    };
    for reg in first..=last {
        match bus.read_byte_data(addr, reg) {
            Ok(v) => {
                ev.ack = true;
                ev.read.push(v);
                if v != expect(reg, k) {
                    return ev;
                }
            }
            Err(_) => return ev,
        }
    }
    ev.passed = true;
    ev
}

/// ENE mirror test (`0xA0..=0xAF` → `0x00..=0x0F`), read-only.
pub fn ene_mirror(bus: &mut dyn I2cBus, addr: u8) -> MirrorEvidence {
    mirror_test(bus, addr, ENE_MIRROR, |reg, base| reg - base)
}

/// T-Force Xtreem mirror test (`0x90..=0xA0` → `0x10..=0x20`), read-only.
pub fn xtreem_mirror(bus: &mut dyn I2cBus, addr: u8) -> MirrorEvidence {
    mirror_test(bus, addr, XTREEM_MIRROR, |reg, base| reg - base)
}

/// Corsair Vengeance RGB signature (`0xA0..=0xAF` all `0xBA`), read-only.
pub fn corsair_signature(bus: &mut dyn I2cBus, addr: u8) -> MirrorEvidence {
    mirror_test(bus, addr, CORSAIR_SIGNATURE, |_, v| v)
}

/// High bytes of FURY registers 1..=4 spell `FURY`.
pub fn fury_signature(words: &[u16]) -> bool {
    words.len() == 4
        && words
            .iter()
            .zip(b"FURY")
            .all(|(w, c)| (w >> 8) as u8 == *c && *w != 0xFFFF)
}

/// Read-only SPD type scan of `0x50`-`0x57`.
fn probe_spd(bus: &mut dyn I2cBus, pause: &dyn Fn(Duration)) -> Vec<SpdSlot> {
    let mut g = Guard::new(bus, SPD_ADDRESSES, "scan:spd");
    let mut out = Vec::new();
    for (slot, &addr) in SPD_ADDRESSES.iter().enumerate() {
        let mut bytes = Vec::new();
        for offset in 0..3u8 {
            let r = g.read_byte_data(addr, offset);
            pause(SPD_DELAY);
            match r {
                Ok(b) => bytes.push(b),
                Err(_) => break,
            }
        }
        if bytes.is_empty() {
            continue;
        }
        out.push(SpdSlot {
            slot: slot as u8,
            addr,
            kind: classify_spd(&bytes),
            bytes,
        });
    }
    out
}

fn probe_fury(
    bus: &mut dyn I2cBus,
    slot: u8,
    ddr5: bool,
    pause: &dyn Fn(Duration),
) -> FuryEvidence {
    let addr = if ddr5 { FURY_DDR5_BASE } else { FURY_DDR4_BASE } + slot;
    let mut g = Guard::new(bus, FURY_ADDRESSES, "scan:kingston_fury_dram");
    let mut ev = FuryEvidence {
        slot,
        addr,
        ddr5,
        ack: false,
        words: Vec::new(),
        signature: false,
        model: None,
    };
    for reg in 1..=4u8 {
        let r = g.read_word_data(addr, reg);
        pause(FURY_DELAY);
        match r {
            Ok(w) => {
                ev.ack = true;
                ev.words.push(w);
            }
            Err(_) => break,
        }
    }
    ev.signature = fury_signature(&ev.words);
    if ev.signature {
        if let Ok(w) = g.read_word_data(addr, 0x06) {
            ev.model = Some((w >> 8) as u8);
        }
        pause(FURY_DELAY);
    }
    ev
}

/// Gather the read-only evidence for one host. Every access is a read through
/// [`ReadOnly`] and a per-family [`Guard`]; `pause` paces the bus.
pub fn probe_host(bus: &mut dyn I2cBus, info: &HostInfo, pause: &dyn Fn(Duration)) -> HostEvidence {
    let mut ro = ReadOnly(bus);
    let mut ev = HostEvidence {
        spd: probe_spd(&mut ro, pause),
        ..HostEvidence::default()
    };

    // Corsair Vengeance RGB (DDR4 only): SPD address + 8, then SPD address - 0x40 + 8.
    for s in ev.spd.iter().filter(|s| s.kind == SpdKind::Ddr4) {
        for addr in [s.addr + 8, s.addr - 0x40 + 8] {
            let mut g = Guard::new(&mut ro, CORSAIR_ADDRESSES, "scan:corsair_vengeance_dram");
            let m = corsair_signature(&mut g, addr);
            pause(ADDRESS_DELAY);
            ev.corsair.push(m);
        }
    }

    // Kingston FURY: 0x58 + slot for DDR4 slots, 0x60 + slot for DDR5 slots. A slot whose type
    // is unknown is not probed. An address that carries a Corsair signature is skipped.
    let slots: Vec<(u8, SpdKind)> = ev.spd.iter().map(|s| (s.slot, s.kind)).collect();
    for (slot, kind) in slots {
        let ddr5 = match kind {
            SpdKind::Ddr4 => false,
            SpdKind::Ddr5 => true,
            SpdKind::Unknown => continue,
        };
        let addr = if ddr5 { FURY_DDR5_BASE } else { FURY_DDR4_BASE } + slot;
        if ev.corsair.iter().any(|c| c.addr == addr && c.passed) {
            continue;
        }
        ev.fury.push(probe_fury(&mut ro, slot, ddr5, pause));
    }

    // ENE DIMM_LED and T-Force Xtreem exist only on DDR4: probe them only when a non-DDR5
    // module is present on this host.
    if ev.ddr4_possible() {
        for &addr in ENE_DRAM_ADDRESSES {
            let mut g = Guard::new(&mut ro, ENE_DRAM_ADDRESSES, "scan:ene_smbus");
            let m = ene_mirror(&mut g, addr);
            pause(ADDRESS_DELAY);
            ev.ene_dram.push(m);
        }
        for &addr in XTREEM_ADDRESSES {
            // Skip addresses already known to be empty or to be ENE controllers.
            if let Some(e) = ev.ene_dram.iter().find(|e| e.addr == addr)
                && (!e.ack || e.passed)
            {
                continue;
            }
            let mut g = Guard::new(&mut ro, XTREEM_ADDRESSES, "scan:tforce_xtreem_dram");
            let m = xtreem_mirror(&mut g, addr);
            pause(ADDRESS_DELAY);
            ev.xtreem.push(m);
        }
    }

    // Aura motherboard controllers: only on ASUS (or blank-subsystem) hosts. On a DDR5
    // machine 0x4E/0x4F can be DDR5 PMICs (0x48-0x4F), so only 0x40 is probed there.
    if info.may_have_aura_motherboard() {
        let ddr5 = ev.any_ddr5();
        for &addr in ENE_MOBO_ADDRESSES {
            if ddr5 && addr != 0x40 {
                continue;
            }
            if let Some(m) = ev.ene_dram.iter().find(|e| e.addr == addr) {
                ev.ene_mobo.push(m.clone());
                continue;
            }
            let mut g = Guard::new(&mut ro, ENE_MOBO_ADDRESSES, "scan:ene_smbus");
            let m = ene_mirror(&mut g, addr);
            pause(ADDRESS_DELAY);
            ev.ene_mobo.push(m);
        }
    }
    ev
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spd_classification() {
        assert_eq!(classify_spd(&[0x51, 0x18, 0x00]), SpdKind::Ddr5);
        assert_eq!(classify_spd(&[0x51, 0x08, 0x00]), SpdKind::Ddr5);
        assert_eq!(classify_spd(&[0x23, 0x11, 0x0C]), SpdKind::Ddr4);
        assert_eq!(classify_spd(&[0x23, 0x11, 0x0B]), SpdKind::Unknown);
        assert_eq!(classify_spd(&[0x51]), SpdKind::Unknown);
    }

    #[test]
    fn fury_signature_needs_all_four_letters() {
        assert!(fury_signature(&[0x4600, 0x5500, 0x5200, 0x5900]));
        assert!(fury_signature(&[0x4612, 0x5534, 0x5256, 0x5978]));
        assert!(!fury_signature(&[0x4600, 0x5500, 0x5200]));
        assert!(!fury_signature(&[0x4600, 0x5500, 0x5200, 0x5800]));
    }
}
