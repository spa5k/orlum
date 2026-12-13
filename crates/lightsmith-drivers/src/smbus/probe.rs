// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! Read-only evidence gathering: what the bus scan and the probe example learn from a host
//! without sending a single write.
//!
//! Every access goes through [`ReadOnly`] (writes are refused before the bus) and through a
//! per-family [`Guard`] (addresses off the family's table are refused). There is no SMBus
//! quick command, no SPD page select, no ENE register-pointer write, no Kingston FURY
//! begin-transaction write and no remap here.
//!
//! Two stages:
//!
//! 1. [`probe_spd`] reads SPD bytes 0-2 at `0x50`-`0x57` of every host, and
//!    [`machine_generation`] decides the memory generation of the whole machine from all of
//!    them together.
//! 2. [`probe_host`] probes the controller families that generation allows: DDR4-only
//!    families (ENE DIMM, T-Force Xtreem, Corsair Vengeance, FURY DDR4) only on a machine
//!    positively identified as DDR4; FURY DDR5 only on DDR5; Aura `0x4E`/`0x4F` only on DDR4
//!    (DDR5 PMICs live at `0x48`-`0x4F`); nothing but Aura `0x40` on an undetermined machine.

use std::time::Duration;

use super::guard::{
    CORSAIR_ADDRESSES, ENE_DRAM_ADDRESSES, ENE_MOBO_ADDRESSES, FURY_ADDRESSES, FURY_DDR4_BASE,
    FURY_DDR5_BASE, Guard, MemoryGeneration, SPD_ADDRESSES, XTREEM_ADDRESSES,
};
use super::host::HostInfo;
use crate::i2c::{I2cBus, ReadOnly};

/// Delay between SPD transactions (OpenRGB `SPDAccessor`: 1 ms).
pub const SPD_DELAY: Duration = Duration::from_millis(1);
/// Delay after probing one controller address (OpenRGB ENE detector: 1 ms).
pub const ADDRESS_DELAY: Duration = Duration::from_millis(1);
/// Delay around Kingston FURY transactions (OpenRGB `FURY_DELAY`: 10 ms).
pub const FURY_DELAY: Duration = Duration::from_millis(10);
/// Pause between the two read-only reads of the FURY signature words.
pub const FURY_REREAD_DELAY: Duration = Duration::from_millis(50);
/// FURY registers read (read-only, word reads) for the evidence record, besides the
/// signature (1-4) and the model (`0x06`): apply, mode, brightness, slot count.
pub const FURY_EXTRA_REGISTERS: [u8; 4] = [0x08, 0x09, 0x20, 0x27];

/// ENE mirror registers: `0xA0..=0xAF` read back `0x00..=0x0F`.
pub const ENE_MIRROR: (u8, u8, u8) = (0xA0, 0xAF, 0xA0);
/// T-Force Xtreem mirror registers: `0x90..=0xA0` read back `reg - 0x80`.
pub const XTREEM_MIRROR: (u8, u8, u8) = (0x90, 0xA0, 0x80);
/// Corsair Vengeance RGB signature: registers `0xA0..=0xAF` all read `0xBA`.
pub const CORSAIR_SIGNATURE: (u8, u8, u8) = (0xA0, 0xAF, 0xBA);

/// Aura motherboard address probed on every machine (outside the DDR5 PMIC range).
pub const AURA_MOBO_SAFE_ADDRESS: u8 = 0x40;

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

impl SpdSlot {
    /// An unclassified slot whose byte 0 is `0x51` (an SPD5 hub signature byte).
    pub fn maybe_ddr5(&self) -> bool {
        self.kind == SpdKind::Ddr5
            || (self.kind == SpdKind::Unknown && self.bytes.first() == Some(&0x51))
    }
}

/// Classify SPD bytes 0..=2.
pub fn classify_spd(bytes: &[u8]) -> SpdKind {
    match bytes {
        [0x51, b1, ..] if b1 & 0xEF == 0x08 => SpdKind::Ddr5,
        // DDR4: bytes-used code 0x23, SPD revision 1.0-1.3, device type 0x0C.
        [0x23, 0x10..=0x13, 0x0C, ..] => SpdKind::Ddr4,
        _ => SpdKind::Unknown,
    }
}

/// Memory generation of the whole machine from the SPD evidence of every host together:
/// DDR5 when any slot is DDR5 or reads `0x51` at byte 0; DDR4 when at least one slot is
/// positively DDR4 and none is (or may be) DDR5; undetermined otherwise (no SPD, or only
/// unclassified slots).
pub fn machine_generation<'a>(slots: impl IntoIterator<Item = &'a SpdSlot>) -> MemoryGeneration {
    let mut ddr4 = false;
    for s in slots {
        if s.maybe_ddr5() {
            return MemoryGeneration::Ddr5;
        }
        ddr4 |= s.kind == SpdKind::Ddr4;
    }
    if ddr4 {
        MemoryGeneration::Ddr4
    } else {
        MemoryGeneration::Undetermined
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

/// Read-only evidence at a Kingston FURY address. Nothing here is a write: in particular no
/// begin-transaction write (`0x08` = `0x53`) is sent, so `signature` records whether the
/// signature is visible without one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FuryEvidence {
    pub slot: u8,
    pub addr: u8,
    pub ddr5: bool,
    pub ack: bool,
    /// Words read from registers 1..=4.
    pub words: Vec<u16>,
    /// The same words read again [`FURY_REREAD_DELAY`] later.
    pub words_again: Vec<u16>,
    /// Both reads spell `FURY` in the high bytes of registers 1..=4.
    pub signature: bool,
    /// Word read from register `0x06` (model code in the high byte).
    pub model_word: Option<u16>,
    /// High byte of register 6, when the signature was seen.
    pub model: Option<u8>,
    /// Words read from [`FURY_EXTRA_REGISTERS`] (`None`: no acknowledge).
    pub registers: Vec<(u8, Option<u16>)>,
}

/// Everything the read-only scan learned about one host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostEvidence {
    pub spd: Vec<SpdSlot>,
    /// The machine-wide generation the families were chosen by.
    pub generation: MemoryGeneration,
    pub corsair: Vec<MirrorEvidence>,
    pub fury: Vec<FuryEvidence>,
    pub ene_dram: Vec<MirrorEvidence>,
    pub xtreem: Vec<MirrorEvidence>,
    pub ene_mobo: Vec<MirrorEvidence>,
}

impl HostEvidence {
    fn new(spd: Vec<SpdSlot>, generation: MemoryGeneration) -> Self {
        Self {
            spd,
            generation,
            corsair: Vec::new(),
            fury: Vec::new(),
            ene_dram: Vec::new(),
            xtreem: Vec::new(),
            ene_mobo: Vec::new(),
        }
    }

    /// FURY modules whose signature was verified read-only, per generation.
    pub fn verified_fury(&self, ddr5: bool) -> usize {
        self.fury
            .iter()
            .filter(|f| f.signature && f.ddr5 == ddr5)
            .count()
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

/// Stage 1: read-only SPD type scan of `0x50`-`0x57` (bytes 0-2 only, no paging).
pub fn probe_spd(bus: &mut dyn I2cBus, pause: &dyn Fn(Duration)) -> Vec<SpdSlot> {
    let mut ro = ReadOnly(bus);
    let mut g = Guard::new(&mut ro, SPD_ADDRESSES, "scan:spd");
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

fn read_words(g: &mut Guard<'_>, addr: u8, pause: &dyn Fn(Duration)) -> Vec<u16> {
    let mut words = Vec::with_capacity(4);
    for reg in 1..=4u8 {
        let r = g.read_word_data(addr, reg);
        pause(FURY_DELAY);
        match r {
            Ok(w) => words.push(w),
            Err(_) => break,
        }
    }
    words
}

/// Read-only FURY evidence: signature words twice, model word and the extra registers.
pub fn probe_fury(
    bus: &mut dyn I2cBus,
    slot: u8,
    ddr5: bool,
    pause: &dyn Fn(Duration),
) -> FuryEvidence {
    let addr = if ddr5 { FURY_DDR5_BASE } else { FURY_DDR4_BASE } + slot;
    let mut ro = ReadOnly(bus);
    let mut g = Guard::new(&mut ro, FURY_ADDRESSES, "scan:kingston_fury_dram");
    let words = read_words(&mut g, addr, pause);
    let mut ev = FuryEvidence {
        slot,
        addr,
        ddr5,
        ack: !words.is_empty(),
        words,
        words_again: Vec::new(),
        signature: false,
        model_word: None,
        model: None,
        registers: Vec::new(),
    };
    if !ev.ack {
        return ev;
    }
    pause(FURY_REREAD_DELAY);
    ev.words_again = read_words(&mut g, addr, pause);
    ev.signature = fury_signature(&ev.words) && fury_signature(&ev.words_again);
    // Whatever acknowledged without the signature is not a FURY controller: read no more.
    if !ev.signature {
        return ev;
    }
    ev.model_word = g.read_word_data(addr, 0x06).ok();
    pause(FURY_DELAY);
    ev.model = ev.model_word.map(|w| (w >> 8) as u8);
    for reg in FURY_EXTRA_REGISTERS {
        ev.registers.push((reg, g.read_word_data(addr, reg).ok()));
        pause(FURY_DELAY);
    }
    ev
}

/// Stage 2: gather the read-only evidence for one host, choosing the families by the
/// machine-wide `generation` (from [`machine_generation`] over every host's `spd`). Every
/// access is a read through [`ReadOnly`] and a per-family [`Guard`]; `pause` paces the bus.
pub fn probe_host(
    bus: &mut dyn I2cBus,
    info: &HostInfo,
    spd: &[SpdSlot],
    generation: MemoryGeneration,
    pause: &dyn Fn(Duration),
) -> HostEvidence {
    let mut ro = ReadOnly(bus);
    let mut ev = HostEvidence::new(spd.to_vec(), generation);
    let ddr4_slots: Vec<&SpdSlot> = spd.iter().filter(|s| s.kind == SpdKind::Ddr4).collect();

    match generation {
        MemoryGeneration::Ddr4 => {
            // Corsair Vengeance RGB: SPD address + 8; SPD address - 0x40 + 8 (the DDR4
            // temperature-sensor range) only when nothing answered at the first.
            for s in &ddr4_slots {
                let mut g = Guard::new(&mut ro, CORSAIR_ADDRESSES, "scan:corsair_vengeance_dram");
                let m = corsair_signature(&mut g, s.addr + 8);
                pause(ADDRESS_DELAY);
                let ack = m.ack;
                ev.corsair.push(m);
                if !ack {
                    let m = corsair_signature(&mut g, s.addr - 0x40 + 8);
                    pause(ADDRESS_DELAY);
                    ev.corsair.push(m);
                }
            }
            // Kingston FURY DDR4 at 0x58 + slot, unless a Corsair signature is there.
            for s in &ddr4_slots {
                let addr = FURY_DDR4_BASE + s.slot;
                if ev.corsair.iter().any(|c| c.addr == addr && c.passed) {
                    continue;
                }
                ev.fury.push(probe_fury(&mut ro, s.slot, false, pause));
            }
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
        MemoryGeneration::Ddr5 => {
            // Kingston FURY DDR5 at 0x60 + slot, for slots positively DDR5.
            for s in spd.iter().filter(|s| s.kind == SpdKind::Ddr5) {
                ev.fury.push(probe_fury(&mut ro, s.slot, true, pause));
            }
        }
        MemoryGeneration::Undetermined => {}
    }

    // Aura motherboard controllers: only on ASUS (or blank-subsystem) hosts; 0x4E/0x4F only
    // on a machine positively identified as DDR4.
    if info.may_have_aura_motherboard() {
        for &addr in ENE_MOBO_ADDRESSES {
            if addr != AURA_MOBO_SAFE_ADDRESS && generation != MemoryGeneration::Ddr4 {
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

    fn slot(bytes: &[u8]) -> SpdSlot {
        SpdSlot {
            slot: 0,
            addr: 0x50,
            bytes: bytes.to_vec(),
            kind: classify_spd(bytes),
        }
    }

    #[test]
    fn machine_generation_needs_positive_evidence() {
        let ddr4 = slot(&[0x23, 0x11, 0x0C]);
        let ddr5 = slot(&[0x51, 0x18, 0x00]);
        let unknown = slot(&[0x00, 0x00, 0x00]);
        let hub_like = slot(&[0x51, 0x00, 0x00]);
        assert_eq!(
            machine_generation([] as [&SpdSlot; 0]),
            MemoryGeneration::Undetermined
        );
        assert_eq!(
            machine_generation([&unknown, &unknown]),
            MemoryGeneration::Undetermined
        );
        assert_eq!(
            machine_generation([&ddr4, &unknown]),
            MemoryGeneration::Ddr4
        );
        assert_eq!(machine_generation([&ddr4, &ddr5]), MemoryGeneration::Ddr5);
        assert_eq!(
            machine_generation([&unknown, &ddr5]),
            MemoryGeneration::Ddr5
        );
        // An unclassified slot with the SPD5 hub byte forbids DDR4 probes.
        assert_eq!(
            machine_generation([&ddr4, &hub_like]),
            MemoryGeneration::Ddr5
        );
    }

    #[test]
    fn fury_signature_needs_all_four_letters() {
        assert!(fury_signature(&[0x4600, 0x5500, 0x5200, 0x5900]));
        assert!(fury_signature(&[0x4612, 0x5534, 0x5256, 0x5978]));
        assert!(!fury_signature(&[0x4600, 0x5500, 0x5200]));
        assert!(!fury_signature(&[0x4600, 0x5500, 0x5200, 0x5800]));
    }
}
