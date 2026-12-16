// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Bus-level tests of the `smbus` drivers on [`FakeI2c`]: the scan is read-only and stays on
//! the allow-lists, every driver sends the expected bytes, and the forbidden packets (SPD /
//! TSOD writes, ENE save-to-flash, remap without opt-in) never reach the bus.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use orlum_core::{Direction, ErrorCode, ModeSettings, Result, Rgb};

use super::ene::{self, Ene};
use super::fury;
use super::guard::MemoryGeneration;
use super::guard::{
    CORSAIR_ADDRESSES, ENE_DRAM_ADDRESSES, ENE_MOBO_ADDRESSES, FURY_ADDRESSES, Guard,
    SPD_ADDRESSES, XTREEM_ADDRESSES,
};
use super::host::{Host, HostInfo};
use super::*;
use crate::i2c::{FakeI2c, I2cBus, I2cOp};
use crate::{Claim, DriverGate, DriversConfig, Frame, find_claim};

// ---------------------------------------------------------------------------------------
// Fakes

/// A [`FakeI2c`] shared between the test and the bus under test.
#[derive(Clone)]
struct SharedBus(Arc<Mutex<FakeI2c>>);

impl SharedBus {
    fn new(fake: FakeI2c) -> Self {
        Self(Arc::new(Mutex::new(fake)))
    }
    fn take_ops(&self) -> Vec<I2cOp> {
        self.0.lock().unwrap().take_ops()
    }
    fn ops(&self) -> Vec<I2cOp> {
        self.0.lock().unwrap().ops().to_vec()
    }
    fn groups(&self) -> Vec<Vec<I2cOp>> {
        self.0.lock().unwrap().groups()
    }
    fn ungrouped_writes(&self) -> Vec<I2cOp> {
        self.0.lock().unwrap().ungrouped_writes()
    }
}

impl I2cBus for SharedBus {
    fn label(&self) -> String {
        "shared fake".into()
    }
    fn read_byte(&mut self, addr: u8) -> Result<u8> {
        self.0.lock().unwrap().read_byte(addr)
    }
    fn read_byte_data(&mut self, addr: u8, command: u8) -> Result<u8> {
        self.0.lock().unwrap().read_byte_data(addr, command)
    }
    fn read_word_data(&mut self, addr: u8, command: u8) -> Result<u16> {
        self.0.lock().unwrap().read_word_data(addr, command)
    }
    fn read_block_data(&mut self, addr: u8, command: u8) -> Result<Vec<u8>> {
        self.0.lock().unwrap().read_block_data(addr, command)
    }
    fn write_byte(&mut self, addr: u8, value: u8) -> Result<()> {
        self.0.lock().unwrap().write_byte(addr, value)
    }
    fn write_byte_data(&mut self, addr: u8, command: u8, value: u8) -> Result<()> {
        self.0.lock().unwrap().write_byte_data(addr, command, value)
    }
    fn write_word_data(&mut self, addr: u8, command: u8, value: u16) -> Result<()> {
        self.0.lock().unwrap().write_word_data(addr, command, value)
    }
    fn write_block_data(&mut self, addr: u8, command: u8, data: &[u8]) -> Result<()> {
        self.0.lock().unwrap().write_block_data(addr, command, data)
    }
    fn i2c_write(&mut self, addr: u8, data: &[u8]) -> Result<()> {
        self.0.lock().unwrap().i2c_write(addr, data)
    }
    fn i2c_read(&mut self, addr: u8, buf: &mut [u8]) -> Result<()> {
        self.0.lock().unwrap().i2c_read(addr, buf)
    }
    fn begin_group(&mut self) -> Result<()> {
        self.0.lock().unwrap().begin_group()
    }
    fn end_group(&mut self) {
        self.0.lock().unwrap().end_group();
    }
}

/// Hosts over shared fakes. No program is ever reported running unless `conflict` is set.
struct FakeBackend {
    hosts: Vec<(SharedBus, HostInfo)>,
    conflict: Arc<std::sync::Mutex<Option<&'static str>>>,
}

impl Backend for FakeBackend {
    fn hosts(&self) -> Result<Vec<Host>> {
        let conflict = Arc::clone(&self.conflict);
        Ok(self
            .hosts
            .iter()
            .map(|(bus, info)| {
                let conflict = Arc::clone(&conflict);
                Host::new(info.clone(), Box::new(bus.clone()))
                    .with_pacer(Arc::new(|_| {}))
                    .with_conflict_check(Arc::new(move || {
                        conflict.lock().unwrap().map(str::to_owned)
                    }))
            })
            .collect())
    }
}

struct FailingBackend;

impl Backend for FailingBackend {
    fn hosts(&self) -> Result<Vec<Host>> {
        Err(Error::unsupported("PawnIO is not installed")
            .with_reason(orlum_core::reason::PAWNIO_MISSING))
    }
}

const SUBSYS_MSI: u16 = 0x1462;

fn amd_host(subsys_vendor: u16) -> HostInfo {
    HostInfo {
        driver: "PIIX4".into(),
        port: 0,
        pci_vendor: 0x1022,
        pci_device: 0x790B,
        pci_subsys_vendor: subsys_vendor,
        pci_subsys_device: 0x7E00,
        write_protection: None,
    }
}

fn smbus_config(allow_remap: bool) -> SmbusConfig {
    SmbusConfig {
        enabled: true,
        allow_remap,
        ..SmbusConfig::default()
    }
}

fn setup(fake: FakeI2c, info: HostInfo, allow_remap: bool) -> (SmbusBus, SharedBus) {
    setup_with_conflict(fake, info, allow_remap, None)
}

fn setup_with_conflict(
    fake: FakeI2c,
    info: HostInfo,
    allow_remap: bool,
    conflict: Option<&'static str>,
) -> (SmbusBus, SharedBus) {
    let shared = SharedBus::new(fake);
    let bus = SmbusBus::with_backend(
        &smbus_config(allow_remap),
        Box::new(FakeBackend {
            hosts: vec![(shared.clone(), info)],
            conflict: Arc::new(std::sync::Mutex::new(conflict)),
        }),
    );
    (bus, shared)
}

const DDR4_SPD: [(u8, u8); 3] = [(0, 0x23), (1, 0x11), (2, 0x0C)];
const DDR5_SPD: [(u8, u8); 3] = [(0, 0x51), (1, 0x18), (2, 0x00)];
/// Bytes that classify as neither (e.g. a DDR4 EEPROM with page 1 selected).
const UNKNOWN_SPD: [(u8, u8); 3] = [(0, 0x00), (1, 0x00), (2, 0x00)];

/// Register model of an ENE (or Xtreem) controller.
struct EneRegs {
    ptr: u16,
    regs: HashMap<u16, u8>,
    mirror: fn(u8) -> Option<u8>,
}

fn ene_mirror_fn(reg: u8) -> Option<u8> {
    (0xA0..=0xAF).contains(&reg).then(|| reg - 0xA0)
}

fn xtreem_mirror_fn(reg: u8) -> Option<u8> {
    (0x90..=0xA0).contains(&reg).then(|| reg - 0x80)
}

impl EneRegs {
    fn ene(string: &str, total: u8, zones: &[(u8, u8)], channel_cfg: u16) -> Self {
        let mut regs = HashMap::new();
        for (i, b) in string.bytes().enumerate() {
            regs.insert(ene::REG_DEVICE_NAME + i as u16, b);
        }
        regs.insert(ene::REG_CONFIG_TABLE + 2, total);
        for (n, &(count, channel)) in zones.iter().enumerate() {
            regs.insert(ene::REG_CONFIG_TABLE + 3 + n as u16, count);
            regs.insert(ene::REG_CONFIG_TABLE + channel_cfg + n as u16, channel);
        }
        Self {
            ptr: 0,
            regs,
            mirror: ene_mirror_fn,
        }
    }

    fn dimm() -> Self {
        Self::ene("DIMM_LED-0103", 5, &[(5, 0x8A)], 0x13)
    }

    fn xtreem() -> Self {
        Self {
            ptr: 0,
            regs: HashMap::new(),
            mirror: xtreem_mirror_fn,
        }
    }

    #[expect(
        clippy::unnecessary_wraps,
        reason = "answers like a fake bus handler, where `None` is a NACK"
    )]
    fn handle(&mut self, op: &I2cOp) -> Option<Vec<u8>> {
        match *op {
            I2cOp::ReadByteData {
                command: ene::CMD_READ,
                ..
            } => Some(vec![self.regs.get(&self.ptr).copied().unwrap_or(0)]),
            I2cOp::ReadByteData { command, .. } => Some(vec![(self.mirror)(command).unwrap_or(0)]),
            I2cOp::WriteWordData {
                command: ene::CMD_POINTER,
                value,
                ..
            } => {
                self.ptr = value.swap_bytes();
                Some(Vec::new())
            }
            I2cOp::WriteByteData {
                command: ene::CMD_WRITE,
                value,
                ..
            } => {
                self.regs.insert(self.ptr, value);
                Some(Vec::new())
            }
            I2cOp::WriteBlockData {
                command: ene::CMD_BLOCK,
                ref data,
                ..
            } => {
                for (i, b) in data.iter().enumerate() {
                    self.regs.insert(self.ptr + i as u16, *b);
                }
                Some(Vec::new())
            }
            _ => Some(vec![0, 0]),
        }
    }

    fn into_handler(mut self) -> crate::i2c::FakeHandler {
        Box::new(move |op| self.handle(op))
    }
}

fn fury_device(model: u8) -> crate::i2c::FakeHandler {
    Box::new(move |op| match *op {
        I2cOp::ReadWordData { command, .. } => {
            let hi = match command {
                1..=4 => b"FURY"[usize::from(command - 1)],
                6 => model,
                _ => 0,
            };
            Some(u16::to_le_bytes(u16::from(hi) << 8).to_vec())
        }
        I2cOp::ReadByteData { .. } => Some(vec![0]),
        _ => Some(Vec::new()),
    })
}

fn corsair_regs() -> Vec<(u8, u8)> {
    (0xA0..=0xAF).map(|r| (r, 0xBA)).collect()
}

// ---------------------------------------------------------------------------------------
// Helpers

fn candidate(cands: &[Candidate], addr: u8) -> &Candidate {
    cands
        .iter()
        .find(|c| c.as_smbus().is_some_and(|s| s.target.addr() == addr))
        .unwrap_or_else(|| panic!("no candidate at 0x{addr:02x} in {cands:?}"))
}

fn target(c: &Candidate) -> Target {
    c.as_smbus().unwrap().target
}

fn open(bus: &SmbusBus, c: &Candidate) -> Result<Box<dyn Device>> {
    let d = bus
        .detectors()
        .iter()
        .find(|d| d.matches(c))
        .expect("a detector matches");
    d.open(c)
}

fn mode(dev: &dyn Device, name: &str) -> usize {
    dev.info().mode_by_name(name).unwrap().0
}

/// ENE register writes at `addr`, decoded from pointer + data transactions.
fn ene_writes(ops: &[I2cOp], addr: u8) -> Vec<(u16, Vec<u8>)> {
    let mut ptr = 0u16;
    let mut out = Vec::new();
    for op in ops {
        match op {
            I2cOp::WriteWordData {
                addr: a,
                command: ene::CMD_POINTER,
                value,
            } if *a == addr => ptr = value.swap_bytes(),
            I2cOp::WriteByteData {
                addr: a,
                command: ene::CMD_WRITE,
                value,
            } if *a == addr => out.push((ptr, vec![*value])),
            I2cOp::WriteBlockData {
                addr: a,
                command: ene::CMD_BLOCK,
                data,
            } if *a == addr => out.push((ptr, data.clone())),
            _ => {}
        }
    }
    out
}

/// Byte writes `(register, value)` at `addr`.
fn byte_writes(ops: &[I2cOp], addr: u8) -> Vec<(u8, u8)> {
    ops.iter()
        .filter_map(|op| match *op {
            I2cOp::WriteByteData {
                addr: a,
                command,
                value,
            } if a == addr => Some((command, value)),
            _ => None,
        })
        .collect()
}

fn op_addr(op: &I2cOp) -> u8 {
    match *op {
        I2cOp::ReadByte { addr }
        | I2cOp::ReadByteData { addr, .. }
        | I2cOp::ReadWordData { addr, .. }
        | I2cOp::ReadBlockData { addr, .. }
        | I2cOp::WriteByte { addr, .. }
        | I2cOp::WriteByteData { addr, .. }
        | I2cOp::WriteWordData { addr, .. }
        | I2cOp::WriteBlockData { addr, .. }
        | I2cOp::I2cWrite { addr, .. }
        | I2cOp::I2cRead { addr, .. } => addr,
    }
}

/// The packets no driver may ever send, checked over a whole transcript.
fn assert_safe(ops: &[I2cOp], remap_allowed: bool) {
    for op in ops.iter().filter(|o| o.is_write()) {
        let a = op_addr(op);
        assert!(
            !(0x30..=0x37).contains(&a) && !(0x50..=0x57).contains(&a),
            "write to a protected SPD/TSOD address: {op:?}"
        );
        assert!(
            !matches!(op, I2cOp::WriteByte { .. } | I2cOp::I2cWrite { .. }),
            "unexpected raw write: {op:?}"
        );
        // Kingston FURY apply register: only begin / end.
        if FURY_ADDRESSES.contains(&a)
            && let I2cOp::WriteByteData {
                command: 0x08,
                value,
                ..
            } = *op
        {
            assert!(
                value == 0x53 || value == 0x44,
                "FURY apply value {value:#x}"
            );
        }
    }
    let addrs: std::collections::BTreeSet<u8> = ops.iter().map(op_addr).collect();
    for a in addrs {
        if !ENE_DRAM_ADDRESSES.contains(&a)
            && !ENE_MOBO_ADDRESSES.contains(&a)
            && !XTREEM_ADDRESSES.contains(&a)
        {
            continue;
        }
        for (reg, data) in ene_writes(ops, a) {
            if reg == ene::REG_APPLY || reg == ene::XTREEM_REG_APPLY {
                assert_eq!(data, [ene::APPLY_VAL], "apply value at 0x{a:02x}");
            }
            if !remap_allowed {
                assert!(
                    reg != ene::REG_SLOT_INDEX && reg != ene::REG_I2C_ADDRESS,
                    "remap register written without allow_remap"
                );
            }
        }
    }
}

fn rgb_frame(n: usize, f: impl Fn(usize) -> Rgb) -> Vec<Rgb> {
    (0..n).map(f).collect()
}

// ---------------------------------------------------------------------------------------
// Scan

/// A crowded DDR4 machine: three DIMMs, Corsair, FURY, ENE, Xtreem and an Aura board, plus
/// devices in the TSOD range and outside every table that must never be touched.
fn crowded_ddr4() -> FakeI2c {
    FakeI2c::new()
        .with_registers(0x50, DDR4_SPD)
        .with_registers(0x51, DDR4_SPD)
        .with_registers(0x52, DDR4_SPD)
        .with_device(0x58, fury_device(0x23))
        .with_registers(0x5A, corsair_regs())
        .with_device(0x77, EneRegs::dimm().into_handler())
        .with_device(0x71, EneRegs::xtreem().into_handler())
        .with_device(
            0x40,
            EneRegs::ene("AUMA0-E6K5-0104", 3, &[(1, 0x85), (2, 0x86)], 0x1B).into_handler(),
        )
        .with_registers(0x30, [(0, 0xAA)])
        .with_registers(0x2D, [(0, 0x5C)])
        .with_registers(0x08, [(0, 0x00)])
}

#[test]
fn scan_is_read_only_and_stays_on_the_allow_lists() {
    let (bus, fake) = setup(crowded_ddr4(), amd_host(host::PCI_SUBSYS_ASUS), false);
    let cands = bus.scan().unwrap();
    let ops = fake.ops();

    assert!(ops.iter().all(|o| !o.is_write()), "scan wrote: {ops:?}");
    let allowed: Vec<u8> = [
        SPD_ADDRESSES,
        CORSAIR_ADDRESSES,
        FURY_ADDRESSES,
        ENE_DRAM_ADDRESSES,
        XTREEM_ADDRESSES,
        ENE_MOBO_ADDRESSES,
    ]
    .concat();
    for op in &ops {
        assert!(allowed.contains(&op_addr(op)), "off-table access {op:?}");
        assert!(
            !matches!(op, I2cOp::ReadByte { .. } | I2cOp::I2cRead { .. }),
            "unexpected transaction kind {op:?}"
        );
        // SPD: only type bytes 0..=2 with plain byte reads (no paging, no block reads).
        if SPD_ADDRESSES.contains(&op_addr(op)) {
            assert!(
                matches!(op, I2cOp::ReadByteData { command: 0..=2, .. }),
                "SPD access {op:?}"
            );
        }
    }
    assert!(
        !ops.iter()
            .any(|o| matches!(op_addr(o), 0x30..=0x37 | 0x08 | 0x2D))
    );

    let ids: Vec<String> = cands
        .iter()
        .map(|c| c.as_smbus().unwrap().id.to_string())
        .collect();
    assert!(
        ids.contains(&"smbus:1022:790b:p0-a77".to_owned()),
        "{ids:?}"
    );
    assert_eq!(target(candidate(&cands, 0x77)), Target::Ene { addr: 0x77 });
    assert_eq!(
        target(candidate(&cands, 0x71)),
        Target::Xtreem { addr: 0x71 }
    );
    assert_eq!(target(candidate(&cands, 0x40)), Target::Ene { addr: 0x40 });
    assert_eq!(
        target(candidate(&cands, 0x5A)),
        Target::Corsair { addr: 0x5A }
    );
    assert_eq!(
        target(candidate(&cands, 0x58)),
        Target::Fury {
            addr: 0x58,
            slot: 0,
            ddr5: false,
            signature_seen: true,
            slots: 1,
        }
    );
    assert_eq!(cands.len(), 5, "{ids:?}");
    // The Corsair address of slot 2 is not probed again as FURY.
    assert!(
        !ops.iter()
            .any(|o| matches!(o, I2cOp::ReadWordData { addr: 0x5A, .. }))
    );
}

#[test]
fn scan_result_is_cached() {
    let (bus, fake) = setup(crowded_ddr4(), amd_host(SUBSYS_MSI), false);
    let first = bus.scan().unwrap().len();
    fake.take_ops();
    assert_eq!(bus.scan().unwrap().len(), first);
    assert!(fake.ops().is_empty(), "a rescan touched the bus");
}

#[test]
fn ddr5_scan_skips_ddr4_families_and_pmic_addresses() {
    let fake = FakeI2c::new()
        .with_registers(0x50, DDR5_SPD)
        .with_registers(0x51, DDR5_SPD)
        .with_device(0x60, fury_device(0x11))
        .with_device(0x61, fury_device(0x11))
        .with_registers(0x48, [(0, 1)])
        .with_registers(0x4F, [(0, 1)]);
    let (bus, fake) = setup(fake, amd_host(host::PCI_SUBSYS_ASUS), false);
    let cands = bus.scan().unwrap();
    let ops = fake.ops();
    assert!(ops.iter().all(|o| !o.is_write()));
    for op in &ops {
        let a = op_addr(op);
        assert!(
            SPD_ADDRESSES.contains(&a) || (0x60..=0x67).contains(&a) || a == 0x40,
            "DDR5 scan touched 0x{a:02x}: {op:?}"
        );
    }
    assert_eq!(cands.len(), 2);
    assert_eq!(
        target(candidate(&cands, 0x61)),
        Target::Fury {
            addr: 0x61,
            slot: 1,
            ddr5: true,
            signature_seen: true,
            slots: 2,
        }
    );
}

/// Two hosts (AMD port 0 with the DIMMs, a second host without SPDs) sharing one machine.
fn two_hosts(a: FakeI2c, b: FakeI2c) -> (SmbusBus, SharedBus, SharedBus) {
    let (a, b) = (SharedBus::new(a), SharedBus::new(b));
    let mut second = amd_host(host::PCI_SUBSYS_ASUS);
    second.port = 1;
    let bus = SmbusBus::with_backend(
        &smbus_config(false),
        Box::new(FakeBackend {
            hosts: vec![
                (a.clone(), amd_host(host::PCI_SUBSYS_ASUS)),
                (b.clone(), second),
            ],
            conflict: Arc::default(),
        }),
    );
    (bus, a, b)
}

/// Every DDR4 family address and the DDR5 PMIC range, populated so that a probe there
/// would be acknowledged (and recorded).
fn ddr4_family_devices(fake: FakeI2c) -> FakeI2c {
    let mut fake = fake;
    for a in (0x48..=0x4F)
        .chain(0x58..=0x5F)
        .chain(0x18..=0x1F)
        .chain([0x39, 0x3A, 0x3B, 0x3C, 0x3D, 0x66, 0x67])
        .chain(0x70..=0x77)
    {
        fake = fake.with_registers(a, [(0, 1)]);
    }
    fake
}

fn touched(ops: &[I2cOp], range: impl Fn(u8) -> bool) -> Vec<I2cOp> {
    ops.iter().filter(|o| range(op_addr(o))).cloned().collect()
}

#[test]
fn ddr5_with_unknown_slots_never_probes_ddr4_families_or_pmics_machine_wide() {
    // Host A: one DDR5 hub and one unclassified slot. Host B (no SPD at all, like the AMD
    // second port) still belongs to the DDR5 machine.
    let a = ddr4_family_devices(
        FakeI2c::new()
            .with_registers(0x50, DDR5_SPD)
            .with_registers(0x51, UNKNOWN_SPD),
    );
    let b = ddr4_family_devices(FakeI2c::new().with_registers(0x52, UNKNOWN_SPD));
    let (bus, a, b) = two_hosts(a, b);
    bus.scan().unwrap();
    assert_eq!(bus.memory_generation().unwrap(), MemoryGeneration::Ddr5);
    for fake in [&a, &b] {
        let ops = fake.ops();
        assert!(ops.iter().all(|o| !o.is_write()));
        let ddr4_only = |x: u8| {
            (0x48..=0x4F).contains(&x)
                || (0x58..=0x5F).contains(&x)
                || (0x18..=0x1F).contains(&x)
                || (0x70..=0x77).contains(&x)
                || (0x39..=0x3D).contains(&x)
                || x == 0x66
                || x == 0x67
        };
        assert!(touched(&ops, ddr4_only).is_empty(), "{ops:?}");
    }
    // Only the DDR5 slot of host A got a FURY DDR5 probe.
    assert!(a.ops().iter().any(|o| op_addr(o) == 0x60));
    assert!(!b.ops().iter().any(|o| (0x60..=0x67).contains(&op_addr(o))));

    // The host handle refuses writes to the DDR5 ranges on this machine, without a Guard.
    let bound = bus.bind().unwrap();
    for (host, _) in &bound.hosts {
        let mut lock = host.lock();
        for addr in [0x10, 0x4E, 0x4F, 0x58, 0x5F, 0x50, 0x36] {
            let e = lock.write_byte_data(addr, 0, 0).unwrap_err();
            assert_eq!(e.reason(), Some(orlum_core::reason::PROTECTED_ADDRESS));
        }
    }
    assert!(a.ops().iter().all(|o| !o.is_write()));
}

#[test]
fn undetermined_machine_probes_no_dram_family_and_only_aura_0x40() {
    let fake = ddr4_family_devices(
        FakeI2c::new()
            .with_registers(0x50, UNKNOWN_SPD)
            .with_registers(0x51, UNKNOWN_SPD)
            .with_device(
                0x40,
                EneRegs::ene("AUMA0-E6K5-0104", 3, &[(1, 0x85), (2, 0x86)], 0x1B).into_handler(),
            ),
    );
    let (bus, fake) = setup(fake, amd_host(host::PCI_SUBSYS_ASUS), false);
    let cands = bus.scan().unwrap();
    assert_eq!(
        bus.memory_generation().unwrap(),
        MemoryGeneration::Undetermined
    );
    let ops = fake.ops();
    for op in &ops {
        let a = op_addr(op);
        assert!(SPD_ADDRESSES.contains(&a) || a == 0x40, "{op:?}");
    }
    assert_eq!(cands.len(), 1);
    assert_eq!(target(&cands[0]), Target::Ene { addr: 0x40 });
}

#[test]
fn ddr4_machine_probes_aura_0x4e_and_corsair_low_range_only_after_a_nack() {
    // Slot 0: Corsair at 0x58 (no 0x18 probe). Slot 1: nothing at 0x59, so 0x19 is read.
    let fake = FakeI2c::new()
        .with_registers(0x50, DDR4_SPD)
        .with_registers(0x51, DDR4_SPD)
        .with_registers(0x58, corsair_regs())
        .with_registers(0x18, [(0, 0)])
        .with_registers(0x19, [(0, 0)])
        .with_registers(0x4E, [(0, 0)]);
    let (bus, fake) = setup(fake, amd_host(host::PCI_SUBSYS_ASUS), false);
    bus.scan().unwrap();
    assert_eq!(bus.memory_generation().unwrap(), MemoryGeneration::Ddr4);
    let ops = fake.ops();
    assert!(
        !ops.iter().any(|o| op_addr(o) == 0x18),
        "0x18 probed after 0x58 answered"
    );
    assert!(ops.iter().any(|o| op_addr(o) == 0x19));
    assert!(ops.iter().any(|o| op_addr(o) == 0x4E));
}

#[test]
fn scan_without_backend_reports_the_reason_and_sends_nothing() {
    let bus = SmbusBus::with_backend(&SmbusConfig::default(), Box::new(FailingBackend));
    let err = bus.scan().unwrap_err();
    assert_eq!(err.code(), ErrorCode::Unsupported);
    assert_eq!(err.reason(), Some(orlum_core::reason::PAWNIO_MISSING));
}

#[test]
fn hosts_off_the_pci_allow_list_are_left_alone() {
    let mut info = amd_host(SUBSYS_MSI);
    info.pci_vendor = 0x8086;
    info.pci_device = 0x1234;
    let (bus, fake) = setup(crowded_ddr4(), info, false);
    assert!(bus.scan().unwrap().is_empty());
    assert!(fake.ops().is_empty());
}

// ---------------------------------------------------------------------------------------
// ENE

fn ene_dimm_machine(allow_remap: bool) -> (SmbusBus, SharedBus, Vec<Candidate>) {
    let fake = FakeI2c::new()
        .with_registers(0x50, DDR4_SPD)
        .with_device(0x77, EneRegs::dimm().into_handler());
    let (bus, fake) = setup(fake, amd_host(SUBSYS_MSI), allow_remap);
    let cands = bus.scan().unwrap();
    fake.take_ops();
    (bus, fake, cands)
}

#[test]
fn ene_open_direct_frame_off_static_golden_bytes() {
    let (bus, fake, cands) = ene_dimm_machine(false);
    assert_eq!(cands.len(), 1);
    let mut dev = open(&bus, candidate(&cands, 0x77)).unwrap();
    let ops = fake.take_ops();
    let mut all = ops.clone();

    // open(): mirror reads, then register reads only (pointer writes are the only writes).
    let writes: Vec<I2cOp> = ops.iter().filter(|o| o.is_write()).cloned().collect();
    // The last one parks the pointer on the first direct-colour register.
    assert_eq!(writes.len(), 16 + 16 + 64 + 1);
    assert!(writes.iter().all(|w| matches!(
        w,
        I2cOp::WriteWordData {
            addr: 0x77,
            command: 0x00,
            ..
        }
    )));
    // The pointer goes high byte first on the wire: 0x1030 → word 0x3010.
    assert_eq!(
        writes[0],
        I2cOp::WriteWordData {
            addr: 0x77,
            command: 0x00,
            value: 0x3010
        }
    );
    let info = dev.info();
    assert_eq!(info.led_count(), 5);
    assert_eq!(info.zones[0].name(), "DRAM");
    assert_eq!(info.firmware_version.as_deref(), Some("DIMM_LED-0103"));

    // Direct.
    dev.set_mode(mode(&*dev, "Direct"), &ModeSettings::default())
        .unwrap();
    let (groups, ungrouped) = (fake.groups(), fake.ungrouped_writes());
    let ops = fake.take_ops();
    assert_eq!(
        ops,
        [
            I2cOp::WriteWordData {
                addr: 0x77,
                command: 0x00,
                value: 0x2080
            },
            I2cOp::WriteByteData {
                addr: 0x77,
                command: 0x01,
                value: 0x01
            },
            I2cOp::WriteWordData {
                addr: 0x77,
                command: 0x00,
                value: 0xA080
            },
            I2cOp::WriteByteData {
                addr: 0x77,
                command: 0x01,
                value: 0x01
            },
            // After the apply register the pointer is parked on the first colour register.
            I2cOp::WriteWordData {
                addr: 0x77,
                command: 0x00,
                value: 0x0080
            },
        ]
    );
    // Pointer + data (+ park) are one group each.
    assert_eq!(groups.len(), 2);
    assert_eq!(groups[0], ops[..2]);
    assert_eq!(groups[1], ops[2..]);
    assert!(ungrouped.is_empty());
    all.extend(ops);

    // One colour frame: R,B,G per LED, one 3-byte block each, no apply.
    let colors = rgb_frame(5, |i| Rgb::new(i as u8, 0x10 + i as u8, 0x20 + i as u8));
    dev.write_frame(Frame::Rgb(&colors)).unwrap();
    let ops = fake.take_ops();
    assert_eq!(
        ene_writes(&ops, 0x77),
        (0..5u8)
            .map(|i| (0x8000 + 3 * u16::from(i), vec![i, 0x20 + i, 0x10 + i]))
            .collect::<Vec<_>>()
    );
    assert_eq!(ops.len(), 10);
    all.extend(ops);

    // An unchanged frame sends nothing; one changed LED sends one block.
    dev.write_frame(Frame::Rgb(&colors)).unwrap();
    assert!(fake.take_ops().is_empty());
    let mut changed = colors.clone();
    changed[3] = Rgb::new(9, 8, 7);
    dev.write_frame(Frame::Rgb(&changed)).unwrap();
    let ops = fake.take_ops();
    assert_eq!(ene_writes(&ops, 0x77), [(0x8009, vec![9, 7, 8])]);
    all.extend(ops);

    // Off.
    dev.set_mode(mode(&*dev, "Off"), &ModeSettings::default())
        .unwrap();
    let ops = fake.take_ops();
    assert_eq!(
        ene_writes(&ops, 0x77),
        [
            (0x8021, vec![0x00]),
            (0x8022, vec![0x00]),
            (0x8023, vec![0x00]),
            (0x80A0, vec![0x01]),
            (0x8020, vec![0x00]),
            (0x80A0, vec![0x01]),
        ]
    );
    all.extend(ops);

    // Static red: effect colours, apply, mode, apply, leave direct.
    let settings = ModeSettings {
        colors: vec![Rgb::new(0xFF, 0x00, 0x00)],
        ..ModeSettings::default()
    };
    dev.set_mode(mode(&*dev, "Static"), &settings).unwrap();
    let ops = fake.take_ops();
    let mut expected: Vec<(u16, Vec<u8>)> = (0..5u16)
        .map(|i| (0x8010 + 3 * i, vec![0xFF, 0x00, 0x00]))
        .collect();
    expected.extend([
        (0x80A0, vec![0x01]),
        (0x8021, vec![0x01]),
        (0x8022, vec![0x00]),
        (0x8023, vec![0x00]),
        (0x80A0, vec![0x01]),
        (0x8020, vec![0x00]),
        (0x80A0, vec![0x01]),
    ]);
    assert_eq!(ene_writes(&ops, 0x77), expected);
    all.extend(ops);

    // Rainbow, fastest, to the right.
    let settings = ModeSettings {
        speed: Some(4),
        direction: Some(Direction::Right),
        ..ModeSettings::default()
    };
    dev.set_mode(mode(&*dev, "Rainbow"), &settings).unwrap();
    let ops = fake.take_ops();
    assert_eq!(
        ene_writes(&ops, 0x77)[..3],
        [
            (0x8021, vec![0x05]),
            (0x8022, vec![0x00]),
            (0x8023, vec![0x01]),
        ]
    );
    all.extend(ops);

    // A frame after a hardware mode re-enters direct mode first.
    dev.write_frame(Frame::Rgb(&colors)).unwrap();
    let ops = fake.take_ops();
    assert_eq!(
        ene_writes(&ops, 0x77)[..2],
        [(0x8020, vec![0x01]), (0x80A0, vec![0x01])]
    );
    all.extend(ops);

    assert!(dev.save_to_flash().is_err());
    assert_safe(&all, false);
}

#[test]
fn ene_failed_pointer_write_is_never_followed_by_its_data() {
    // A controller that acknowledges reads and data writes but refuses pointer writes.
    let mut fake = FakeI2c::new().with_device(
        0x77,
        Box::new(|op| match op {
            I2cOp::WriteWordData { .. } => None,
            _ => Some(vec![0]),
        }),
    );
    {
        let addrs = [0x77];
        let mut g = Guard::new(&mut fake, &addrs, "test");
        let mut e = Ene::new(&mut g, 0x77);
        assert!(e.write(ene::REG_MODE, 1).is_err());
        assert!(e.write(ene::REG_APPLY, ene::APPLY_VAL).is_err());
        assert!(e.write_block(ene::REG_COLORS_DIRECT, &[1, 2, 3]).is_err());
        assert!(e.read(ene::REG_DEVICE_NAME).is_err());
    }
    let ops = fake.ops();
    assert_eq!(ops.len(), 4);
    assert!(
        ops.iter()
            .all(|o| matches!(o, I2cOp::WriteWordData { command: 0x00, .. })),
        "{ops:?}"
    );
}

#[test]
fn ene_pointer_is_parked_after_every_apply() {
    let (bus, fake, cands) = ene_dimm_machine(false);
    let mut dev = open(&bus, candidate(&cands, 0x77)).unwrap();
    fake.take_ops();
    let settings = ModeSettings {
        colors: vec![Rgb::new(1, 2, 3)],
        ..ModeSettings::default()
    };
    dev.set_mode(mode(&*dev, "Static"), &settings).unwrap();
    let groups = fake.groups();
    assert!(fake.ungrouped_writes().is_empty());
    let mut applies = 0;
    for g in &groups {
        if ene_writes(g, 0x77)
            .iter()
            .any(|(r, _)| *r == ene::REG_APPLY)
        {
            applies += 1;
            // pointer, data, park: the pointer never stays on the apply register.
            assert_eq!(g.len(), 3, "{g:?}");
            assert_eq!(
                g[2],
                I2cOp::WriteWordData {
                    addr: 0x77,
                    command: 0x00,
                    value: ene::REG_COLORS_DIRECT.swap_bytes()
                }
            );
        }
    }
    assert_eq!(applies, 3);
}

#[test]
fn ene_writes_and_remap_are_refused_while_another_tool_runs() {
    let fake = FakeI2c::new()
        .with_registers(0x50, DDR4_SPD)
        .with_device(0x77, EneRegs::dimm().into_handler());
    // The tool starts after the device was opened: every later write is refused.
    let running = Arc::new(std::sync::Mutex::new(None));
    let fake = SharedBus::new(fake);
    let bus = SmbusBus::with_backend(
        &smbus_config(false),
        Box::new(FakeBackend {
            hosts: vec![(fake.clone(), amd_host(SUBSYS_MSI))],
            conflict: Arc::clone(&running),
        }),
    );
    let cands = bus.scan().unwrap();
    let mut dev = open(&bus, candidate(&cands, 0x77)).unwrap();
    fake.take_ops();
    *running.lock().unwrap() = Some("OpenRGB");
    for e in [
        dev.set_mode(mode(&*dev, "Direct"), &ModeSettings::default())
            .unwrap_err(),
        dev.write_frame(Frame::Rgb(&rgb_frame(5, |_| Rgb::WHITE)))
            .unwrap_err(),
    ] {
        assert_eq!(e.code(), ErrorCode::OwnershipConflict);
        assert_eq!(e.reason(), Some(orlum_core::reason::SMBUS_TOOL_RUNNING));
        assert!(e.hint().unwrap().contains("OpenRGB"));
    }
    assert!(fake.ops().is_empty());

    // With the tool already running, open() itself is refused before its pointer writes.
    let e = open(&bus, candidate(&cands, 0x77)).err().expect("refused");
    assert_eq!(e.code(), ErrorCode::OwnershipConflict);
    assert!(fake.ops().is_empty());

    let (bus, fake) = setup_with_conflict(
        remap_machine(),
        amd_host(SUBSYS_MSI),
        true,
        Some("SignalRGB"),
    );
    let cands = bus.scan().unwrap();
    let e = open(&bus, candidate(&cands, 0x77)).err().expect("refused");
    assert_eq!(e.code(), ErrorCode::OwnershipConflict);
    // Identification reads (pointer writes only); no remap register was written.
    assert_safe(&fake.ops(), false);
}

#[test]
fn ene_motherboard_v2_zones_and_colour_registers() {
    let fake = FakeI2c::new().with_device(
        0x40,
        EneRegs::ene("AUMA0-E6K5-0104", 3, &[(1, 0x85), (2, 0x86)], 0x1B).into_handler(),
    );
    let (bus, fake) = setup(fake, amd_host(host::PCI_SUBSYS_ASUS), false);
    let cands = bus.scan().unwrap();
    fake.take_ops();
    let mut dev = open(&bus, candidate(&cands, 0x40)).unwrap();
    let names: Vec<&str> = dev
        .info()
        .zones
        .iter()
        .map(orlum_core::Zone::name)
        .collect();
    assert_eq!(names, ["Back I/O", "RGB Header"]);
    assert_eq!(dev.info().kind, DeviceKind::Motherboard);
    fake.take_ops();
    let colors = rgb_frame(3, |_| Rgb::new(1, 2, 3));
    dev.write_frame(Frame::Rgb(&colors)).unwrap();
    let ops = fake.take_ops();
    assert_eq!(
        ene_writes(&ops, 0x40),
        [
            (0x8020, vec![0x01]),
            (0x80A0, vec![0x01]),
            (0x8100, vec![1, 3, 2]),
            (0x8103, vec![1, 3, 2]),
            (0x8106, vec![1, 3, 2]),
        ]
    );
    assert_safe(&ops, false);
}

#[test]
fn ene_micron_modules_are_fenced() {
    let mut regs = EneRegs::dimm();
    for (i, b) in b"Micron".iter().enumerate() {
        regs.regs.insert(ene::REG_MICRON_CHECK + i as u16, *b);
    }
    let fake = FakeI2c::new()
        .with_registers(0x50, DDR4_SPD)
        .with_device(0x77, regs.into_handler());
    let (bus, fake) = setup(fake, amd_host(SUBSYS_MSI), true);
    let cands = bus.scan().unwrap();
    fake.take_ops();
    let err = open(&bus, candidate(&cands, 0x77)).err().expect("fenced");
    assert_eq!(err.code(), ErrorCode::Unsupported);
    assert_eq!(err.reason(), Some(orlum_core::reason::MICRON_FENCED));
    let ops = fake.ops();
    // Only register-pointer writes, and no remap even though it is allowed.
    assert!(
        ops.iter()
            .filter(|o| o.is_write())
            .all(|o| matches!(o, I2cOp::WriteWordData { command: 0x00, .. }))
    );
    assert_safe(&ops, false);
}

#[test]
fn ene_unknown_or_misplaced_controllers_are_unsupported() {
    for (addr, string) in [(0x77, "AUDA0-E6K5-9999"), (0x77, "AUMA0-E6K5-0104")] {
        let fake = FakeI2c::new().with_registers(0x50, DDR4_SPD).with_device(
            addr,
            EneRegs::ene(string, 5, &[(5, 0x8A)], 0x13).into_handler(),
        );
        let (bus, fake) = setup(fake, amd_host(SUBSYS_MSI), false);
        let cands = bus.scan().unwrap();
        let err = open(&bus, candidate(&cands, addr)).err().expect(string);
        assert_eq!(err.code(), ErrorCode::Unsupported, "{string}");
        assert_eq!(
            err.reason(),
            Some(orlum_core::reason::UNKNOWN_CONTROLLER),
            "{string}"
        );
        let ops = fake.ops();
        assert!(
            ops.iter()
                .filter(|o| o.is_write())
                .all(|o| matches!(o, I2cOp::WriteWordData { command: 0x00, .. }))
        );
    }
}

#[test]
fn ene_inconsistent_config_table_is_unsupported() {
    let fake = FakeI2c::new().with_registers(0x50, DDR4_SPD).with_device(
        0x77,
        EneRegs::ene("DIMM_LED-0103", 5, &[(4, 0x8A)], 0x13).into_handler(),
    );
    let (bus, _fake) = setup(fake, amd_host(SUBSYS_MSI), false);
    let cands = bus.scan().unwrap();
    let err = open(&bus, candidate(&cands, 0x77))
        .err()
        .expect("bad table");
    assert_eq!(err.reason(), Some(orlum_core::reason::UNKNOWN_CONTROLLER));
}

#[test]
fn ene_save_value_and_off_table_registers_never_reach_the_bus() {
    let mut fake = FakeI2c::new().with_device(0x77, EneRegs::dimm().into_handler());
    {
        let addrs = [0x77];
        let mut g = Guard::new(&mut fake, &addrs, "test");
        let mut e = Ene::new(&mut g, 0x77);
        for (reg, val) in [
            (ene::REG_APPLY, ene::FORBIDDEN_SAVE_VAL),
            (ene::XTREEM_REG_APPLY, ene::FORBIDDEN_SAVE_VAL),
            (ene::REG_SLOT_INDEX, 0),
            (ene::REG_I2C_ADDRESS, 0xE0),
            (ene::REG_DEVICE_NAME, 0x41),
            (ene::REG_CONFIG_TABLE, 0x01),
        ] {
            let err = e.write(reg, val).unwrap_err();
            assert_eq!(err.code(), ErrorCode::Internal);
        }
    }
    assert!(fake.ops().is_empty());
}

#[test]
fn protected_addresses_are_refused_by_the_guard_for_every_driver_path() {
    let mut fake = FakeI2c::new()
        .with_registers(0x50, DDR4_SPD)
        .with_registers(0x30, [(0, 0)]);
    {
        // Even a guard that lists the protected addresses refuses writes there.
        let addrs = [0x30, 0x37, 0x50, 0x57];
        let mut g = Guard::new(&mut fake, &addrs, "test");
        for a in addrs {
            assert_eq!(
                g.write_byte_data(a, 0x00, 0x00).unwrap_err().code(),
                ErrorCode::Internal
            );
            assert_eq!(
                g.write_word_data(a, 0x00, 0x0000).unwrap_err().code(),
                ErrorCode::Internal
            );
            assert_eq!(
                g.write_block_data(a, 0x00, &[0]).unwrap_err().code(),
                ErrorCode::Internal
            );
            assert_eq!(
                g.write_byte(a, 0x00).unwrap_err().code(),
                ErrorCode::Internal
            );
            let mut e = Ene::new(&mut g, a);
            assert_eq!(
                e.write(ene::REG_MODE, 1).unwrap_err().code(),
                ErrorCode::Internal
            );
        }
    }
    assert!(fake.ops().is_empty());
}

// ---------------------------------------------------------------------------------------
// ENE remap

/// Two ENE DIMMs sharing 0x77 that move when their slot index and address are written.
fn remap_machine() -> FakeI2c {
    struct State {
        remaining: u8,
        moved: Vec<u8>,
        shared: EneRegs,
        at: HashMap<u8, EneRegs>,
    }
    let state = Arc::new(Mutex::new(State {
        remaining: 2,
        moved: Vec::new(),
        shared: EneRegs::dimm(),
        at: HashMap::new(),
    }));
    let s = Arc::clone(&state);
    let mut fake = FakeI2c::new().with_registers(0x50, DDR4_SPD).with_device(
        0x77,
        Box::new(move |op| {
            let mut st = s.lock().unwrap();
            if st.remaining == 0 {
                return None;
            }
            let r = st.shared.handle(op);
            if let I2cOp::WriteByteData {
                command: ene::CMD_WRITE,
                value,
                ..
            } = *op
                && st.shared.ptr == ene::REG_I2C_ADDRESS
            {
                st.remaining -= 1;
                st.moved.push(value >> 1);
            }
            r
        }),
    );
    for addr in 0x70..=0x76u8 {
        let s = Arc::clone(&state);
        fake = fake.with_device(
            addr,
            Box::new(move |op| {
                let mut st = s.lock().unwrap();
                if !st.moved.contains(&addr) {
                    return None;
                }
                st.at.entry(addr).or_insert_with(EneRegs::dimm).handle(op)
            }),
        );
    }
    fake
}

#[test]
fn ene_remap_is_off_by_default() {
    let (bus, fake) = setup(remap_machine(), amd_host(SUBSYS_MSI), false);
    let cands = bus.scan().unwrap();
    let mut dev = open(&bus, candidate(&cands, 0x77)).unwrap();
    let colors = rgb_frame(5, |_| Rgb::new(1, 2, 3));
    dev.write_frame(Frame::Rgb(&colors)).unwrap();
    let ops = fake.ops();
    assert_safe(&ops, false);
    assert!(
        !ene_writes(&ops, 0x77)
            .iter()
            .any(|(r, _)| *r == ene::REG_SLOT_INDEX || *r == ene::REG_I2C_ADDRESS)
    );
}

#[test]
fn ene_remap_with_opt_in_moves_dimms_and_rescans() {
    let (bus, fake) = setup(remap_machine(), amd_host(SUBSYS_MSI), true);
    let notified = Arc::new(AtomicBool::new(false));
    let n = Arc::clone(&notified);
    bus.set_change_notifier(Arc::new(move || n.store(true, Ordering::SeqCst)));
    let cands = bus.scan().unwrap();
    assert_eq!(cands.len(), 1);
    fake.take_ops();

    let err = open(&bus, candidate(&cands, 0x77)).err().expect("remapped");
    assert_eq!(err.reason(), Some(orlum_core::reason::REMAPPED));
    assert!(notified.load(Ordering::SeqCst));
    let (groups, ungrouped) = (fake.groups(), fake.ungrouped_writes());
    let ops = fake.take_ops();
    assert_eq!(
        ene_writes(&ops, 0x77),
        [
            (ene::REG_SLOT_INDEX, vec![0]),
            (ene::REG_I2C_ADDRESS, vec![0x70 << 1]),
            (ene::REG_SLOT_INDEX, vec![1]),
            (ene::REG_I2C_ADDRESS, vec![0x71 << 1]),
        ]
    );
    assert_safe(&ops, true);
    for op in ops.iter().filter(|o| o.is_write()) {
        // Besides 0x77, only the pointer park of a moved controller (0x8000, high byte
        // first) at its new address.
        assert!(
            op_addr(op) == 0x77
                || matches!(
                    op,
                    I2cOp::WriteWordData {
                        addr: 0x70 | 0x71,
                        command: 0x00,
                        value: 0x0080
                    }
                ),
            "remap wrote elsewhere: {op:?}"
        );
    }
    // Every write of a remap step is inside one group, and each step ends with the pointers
    // parked: at the shared address (while a controller is left there) and at the target.
    assert!(ungrouped.is_empty());
    let park = |addr| I2cOp::WriteWordData {
        addr,
        command: 0x00,
        value: 0x0080,
    };
    let steps: Vec<Vec<I2cOp>> = groups
        .into_iter()
        .filter(|g| g.iter().any(I2cOp::is_write))
        .filter(|g| g.len() > 2)
        .collect();
    assert_eq!(steps.len(), 2, "{steps:?}");
    for (step, target) in steps.iter().zip([0x70u8, 0x71]) {
        assert_eq!(step.last(), Some(&park(target)), "{step:?}");
        assert!(step.contains(&park(0x77)), "{step:?}");
        assert_eq!(ene_writes(step, 0x77).len(), 2);
    }

    let cands = bus.scan().unwrap();
    let ids: Vec<String> = cands
        .iter()
        .map(|c| c.as_smbus().unwrap().id.to_string())
        .collect();
    assert_eq!(
        ids,
        ["smbus:1022:790b:p0-a70", "smbus:1022:790b:p0-a71"],
        "{ids:?}"
    );
    open(&bus, candidate(&cands, 0x70)).unwrap();
}

// ---------------------------------------------------------------------------------------
// T-Force Xtreem

#[test]
fn xtreem_direct_frame_zigzag_golden_bytes() {
    let fake = FakeI2c::new()
        .with_registers(0x50, DDR4_SPD)
        .with_device(0x3A, EneRegs::xtreem().into_handler());
    let (bus, fake) = setup(fake, amd_host(SUBSYS_MSI), false);
    let cands = bus.scan().unwrap();
    assert_eq!(
        target(candidate(&cands, 0x3A)),
        Target::Xtreem { addr: 0x3A }
    );
    fake.take_ops();
    let mut dev = open(&bus, candidate(&cands, 0x3A)).unwrap();
    let ops = fake.take_ops();
    assert!(ops.iter().all(|o| !o.is_write()), "open wrote: {ops:?}");
    assert_eq!(ops.len(), 17);
    assert_eq!(dev.info().led_count(), 15);

    let mut colors = vec![Rgb::BLACK; 15];
    colors[0] = Rgb::new(0xFF, 0, 0);
    colors[1] = Rgb::new(0, 0xFF, 0);
    dev.write_frame(Frame::Rgb(&colors)).unwrap();
    let ops = fake.take_ops();
    let w = ene_writes(&ops, 0x3A);
    assert_eq!(w[..2], [(0xE020, vec![1]), (0xE02F, vec![1])]);
    assert_eq!(w.len(), 2 + 15);
    // Logical LED 1 is physical LED 14 (zig-zag), colours R,B,G.
    assert!(w.contains(&(0xE100, vec![0xFF, 0, 0])));
    assert!(w.contains(&(0xE100 + 14 * 3, vec![0, 0, 0xFF])));
    assert!(w.contains(&(0xE100 + 3, vec![0, 0, 0])));
    let mut all = ops;

    // Off and Rainbow (direction inverted on Xtreem).
    dev.set_mode(mode(&*dev, "Off"), &ModeSettings::default())
        .unwrap();
    let ops = fake.take_ops();
    assert_eq!(
        ene_writes(&ops, 0x3A),
        [
            (0xE021, vec![0]),
            (0xE022, vec![0]),
            (0xE023, vec![0]),
            (0xE02F, vec![1]),
            (0xE020, vec![0]),
            (0xE02F, vec![1]),
        ]
    );
    all.extend(ops);
    let settings = ModeSettings {
        speed: Some(0),
        direction: Some(Direction::Right),
        ..ModeSettings::default()
    };
    dev.set_mode(mode(&*dev, "Rainbow"), &settings).unwrap();
    let ops = fake.take_ops();
    assert_eq!(
        ene_writes(&ops, 0x3A)[..3],
        [(0xE021, vec![5]), (0xE022, vec![4]), (0xE023, vec![0])]
    );
    all.extend(ops);
    assert_safe(&all, false);
}

// ---------------------------------------------------------------------------------------
// Kingston FURY

/// FURY byte writes `regs` as begin…end transactions of at most `fury::CHUNK_REGISTERS`.
fn fury_chunks(regs: &[(u8, u8)]) -> Vec<(u8, u8)> {
    let mut out = Vec::new();
    for chunk in regs.chunks(fury::CHUNK_REGISTERS) {
        out.push((0x08, 0x53));
        out.extend_from_slice(chunk);
        out.push((0x08, 0x44));
    }
    out
}

#[test]
fn fury_ddr4_open_frame_off_golden_bytes() {
    let fake = FakeI2c::new()
        .with_registers(0x50, DDR4_SPD)
        .with_device(0x58, fury_device(0x23));
    let (bus, fake) = setup(fake, amd_host(SUBSYS_MSI), false);
    let cands = bus.scan().unwrap();
    fake.take_ops();
    let mut dev = open(&bus, candidate(&cands, 0x58)).unwrap();
    // open(): signature and model re-read read-only, no begin/end, no write at all.
    let ops = fake.take_ops();
    assert_eq!(
        ops,
        [1u8, 2, 3, 4, 6].map(|command| I2cOp::ReadWordData {
            addr: 0x58,
            command
        })
    );
    let mut all = ops;
    assert_eq!(dev.info().led_count(), 10);
    assert_eq!(dev.info().name, "Kingston FURY Beast RGB DDR4");

    dev.set_mode(mode(&*dev, "Direct"), &ModeSettings::default())
        .unwrap();
    let (groups, ungrouped) = (fake.groups(), fake.ungrouped_writes());
    let ops = fake.take_ops();
    assert_eq!(
        byte_writes(&ops, 0x58),
        [
            (0x08, 0x53),
            (0x0B, 0x00),
            (0x08, 0x44),
            (0x08, 0x53),
            (0x09, 0x10),
            (0x20, 100),
            (0x27, 1),
            (0x08, 0x44),
        ]
    );
    // Each begin…end transaction is one mutex hold.
    assert!(ungrouped.is_empty());
    assert_eq!(groups.len(), 2);
    assert_eq!(groups[0].len(), 3);
    assert_eq!(groups[1].len(), 5);
    all.extend(ops);

    let colors = rgb_frame(10, |i| Rgb::new(i as u8, 0x10 + i as u8, 0x20 + i as u8));
    dev.write_frame(Frame::Rgb(&colors)).unwrap();
    let (groups, ungrouped) = (fake.groups(), fake.ungrouped_writes());
    let ops = fake.take_ops();
    let mut regs = Vec::new();
    for i in 0..10u8 {
        let base = 0x50 + 3 * i;
        regs.extend([(base, i), (base + 2, 0x20 + i), (base + 1, 0x10 + i)]);
    }
    assert_eq!(byte_writes(&ops, 0x58), fury_chunks(&regs));
    // 30 colour registers in bounded transactions: 8 + 8 + 8 + 6, one hold each.
    assert!(ungrouped.is_empty());
    assert_eq!(
        groups.iter().map(Vec::len).collect::<Vec<_>>(),
        [10, 10, 10, 8]
    );
    for g in &groups {
        assert_eq!(byte_writes(g, 0x58).first(), Some(&(0x08, 0x53)));
        assert_eq!(byte_writes(g, 0x58).last(), Some(&(0x08, 0x44)));
    }
    all.extend(ops);

    dev.write_frame(Frame::Rgb(&colors)).unwrap();
    assert!(fake.take_ops().is_empty(), "unchanged frame was resent");

    dev.set_mode(mode(&*dev, "Off"), &ModeSettings::default())
        .unwrap();
    let ops = fake.take_ops();
    let mut expected = vec![(0x08, 0x53), (0x0B, 0x00), (0x08, 0x44)];
    expected.extend(fury_chunks(&[
        (0x09, 0x00),
        (0x0C, 0x01),
        (0x0D, 0x00),
        (0x0E, 0x00),
        (0x30, 0x01),
        (0x31, 0x00),
        (0x32, 0x00),
        (0x33, 0x00),
        (0x20, 0x00),
    ]));
    assert_eq!(byte_writes(&ops, 0x58), expected);
    all.extend(ops);
    assert!(dev.save_to_flash().is_err());
    assert_safe(&all, false);
}

#[test]
fn fury_ddr5_has_twelve_leds_and_unknown_models_are_refused_without_writing() {
    let fake = FakeI2c::new()
        .with_registers(0x50, DDR5_SPD)
        .with_registers(0x51, DDR5_SPD)
        .with_device(0x60, fury_device(0x11))
        .with_device(0x61, fury_device(0x7F));
    let (bus, fake) = setup(fake, amd_host(SUBSYS_MSI), false);
    let cands = bus.scan().unwrap();
    let dev = open(&bus, candidate(&cands, 0x60)).unwrap();
    assert_eq!(dev.info().led_count(), 12);
    assert_eq!(dev.info().name, "Kingston FURY Renegade RGB DDR5");
    let err = open(&bus, candidate(&cands, 0x61))
        .err()
        .expect("unknown model");
    assert_eq!(err.reason(), Some(orlum_core::reason::UNKNOWN_CONTROLLER));
    // Neither the scan nor either open() wrote anything.
    assert!(fake.ops().iter().all(|o| !o.is_write()));
}

/// Something that acknowledges at a FURY address but shows no signature without a begin
/// write (word reads return zeros), and counts every write it receives.
fn silent_fury(writes: Arc<Mutex<u32>>) -> crate::i2c::FakeHandler {
    Box::new(move |op| {
        if op.is_write() {
            *writes.lock().unwrap() += 1;
        }
        Some(vec![0, 0])
    })
}

#[test]
fn fury_without_visible_signature_gets_zero_writes_in_scan_and_open() {
    let writes = Arc::new(Mutex::new(0));
    let fake = FakeI2c::new()
        .with_registers(0x50, DDR4_SPD)
        .with_device(0x58, silent_fury(Arc::clone(&writes)));
    let (bus, fake) = setup(fake, amd_host(SUBSYS_MSI), false);
    let cands = bus.scan().unwrap();
    // An acknowledge alone creates no candidate.
    assert!(
        cands
            .iter()
            .all(|c| !matches!(target(c), Target::Fury { .. })),
        "{cands:?}"
    );
    // The evidence was gathered read-only: two signature reads and, without the signature,
    // nothing more.
    let reads = fake
        .ops()
        .iter()
        .filter(|o| matches!(o, I2cOp::ReadWordData { addr: 0x58, .. }))
        .count();
    assert_eq!(reads, 4 + 4);

    // Even a candidate made by hand (as an older scan did) is refused without a write, both
    // when the scan saw no signature and when it claims to have seen one.
    let host = bus.bind().unwrap().hosts[0].0.clone();
    for signature_seen in [false, true] {
        let c = Candidate::Smbus(SmbusCandidate {
            id: device_id(host.info(), 0x58).unwrap(),
            target: Target::Fury {
                addr: 0x58,
                slot: 0,
                ddr5: false,
                signature_seen,
                slots: 1,
            },
            host: Arc::clone(&host),
            shared: Arc::clone(&bus.shared),
        });
        let err = open(&bus, &c).err().expect("no FURY");
        assert_eq!(err.reason(), Some(orlum_core::reason::SIGNATURE_MISMATCH));
    }
    assert_eq!(*writes.lock().unwrap(), 0);
    assert!(fake.ops().iter().all(|o| !o.is_write()));
}

#[test]
fn fury_slots_count_verified_modules_only() {
    let writes = Arc::new(Mutex::new(0));
    let fake = FakeI2c::new()
        .with_registers(0x50, DDR4_SPD)
        .with_registers(0x51, DDR4_SPD)
        .with_device(0x58, fury_device(0x23))
        .with_device(0x59, silent_fury(Arc::clone(&writes)));
    let (bus, _fake) = setup(fake, amd_host(SUBSYS_MSI), false);
    let cands = bus.scan().unwrap();
    assert_eq!(
        target(candidate(&cands, 0x58)),
        Target::Fury {
            addr: 0x58,
            slot: 0,
            ddr5: false,
            signature_seen: true,
            slots: 1,
        }
    );
}

// ---------------------------------------------------------------------------------------
// Corsair Vengeance RGB

#[test]
fn corsair_open_frame_off_golden_bytes() {
    let fake = FakeI2c::new()
        .with_registers(0x52, DDR4_SPD)
        .with_registers(0x5A, corsair_regs());
    let (bus, fake) = setup(fake, amd_host(SUBSYS_MSI), false);
    let cands = bus.scan().unwrap();
    assert_eq!(cands.len(), 1);
    fake.take_ops();
    let mut dev = open(&bus, candidate(&cands, 0x5A)).unwrap();
    let ops = fake.take_ops();
    assert!(ops.iter().all(|o| !o.is_write()));
    assert_eq!(ops.len(), 16);
    let mut all = ops;

    dev.write_frame(Frame::Rgb(&[Rgb::new(10, 20, 30)]))
        .unwrap();
    let ops = fake.take_ops();
    assert_eq!(
        byte_writes(&ops, 0x5A),
        [(0xA4, 0), (0xB0, 10), (0xB1, 20), (0xB2, 30), (0xA6, 0)]
    );
    all.extend(ops);
    dev.write_frame(Frame::Rgb(&[Rgb::new(10, 20, 30)]))
        .unwrap();
    assert!(fake.take_ops().is_empty());

    dev.set_mode(mode(&*dev, "Off"), &ModeSettings::default())
        .unwrap();
    let ops = fake.take_ops();
    assert_eq!(
        byte_writes(&ops, 0x5A),
        [(0xA4, 0), (0xB0, 0), (0xB1, 0), (0xB2, 0), (0xA6, 0)]
    );
    all.extend(ops);
    assert_safe(&all, false);
}

// ---------------------------------------------------------------------------------------
// Gating and configuration

struct WithGate(SmbusBus, DriverGate);

impl Bus for WithGate {
    fn name(&self) -> &'static str {
        self.0.name()
    }
    fn scan(&self) -> Result<Vec<Candidate>> {
        self.0.scan()
    }
    fn detectors(&self) -> &'static [&'static dyn Detector] {
        self.0.detectors()
    }
    fn gate(&self) -> Arc<DriverGate> {
        Arc::new(self.1.clone())
    }
}

#[test]
fn all_drivers_are_experimental_and_gated_by_default() {
    for d in DETECTORS {
        assert_eq!(d.stability(), Stability::Experimental, "{}", d.name());
        assert!(DRIVER_NAMES.contains(&d.name()));
    }
    let (bus, fake) = setup(crowded_ddr4(), amd_host(host::PCI_SUBSYS_ASUS), false);
    let bus = WithGate(bus, DriverGate::default());
    let cands = bus.scan().unwrap();
    fake.take_ops();
    for c in &cands {
        let claim = find_claim(&bus, c).expect("claimed");
        let Claim::Gated(d) = claim else {
            panic!("an smbus driver opened without being enabled");
        };
        let err = crate::gated_error(d, d.identify(c).as_ref());
        assert_eq!(
            err.reason(),
            Some(orlum_core::reason::EXPERIMENTAL_DISABLED)
        );
    }
    assert!(fake.ops().is_empty());

    let mut gate = DriverGate::default();
    gate.enable.insert(ene::ENE_DRIVER.to_owned());
    let bus = WithGate(bus.0, gate);
    let c = candidate(&cands, 0x77);
    assert!(matches!(find_claim(&bus, c), Some(Claim::Open(d)) if d.name() == ene::ENE_DRIVER));
    let c = candidate(&cands, 0x58);
    assert!(matches!(find_claim(&bus, c), Some(Claim::Gated(_))));
}

#[test]
fn blanket_experimental_does_not_open_smbus_drivers() {
    let (bus, fake) = setup(crowded_ddr4(), amd_host(host::PCI_SUBSYS_ASUS), false);
    let cands = bus.scan().unwrap();
    fake.take_ops();
    // `[drivers] experimental = true` alone: every smbus candidate stays gated.
    let gate = DriverGate {
        experimental: true,
        ..DriverGate::default()
    };
    let bus = WithGate(bus, gate);
    assert!(!cands.is_empty());
    for c in &cands {
        let Some(Claim::Gated(d)) = find_claim(&bus, c) else {
            panic!("an smbus driver opened under the blanket experimental switch");
        };
        assert!(d.requires_enable_by_name());
        let err = crate::gated_error(d, d.identify(c).as_ref());
        assert_eq!(
            err.reason(),
            Some(orlum_core::reason::EXPERIMENTAL_DISABLED)
        );
        assert!(err.hint().unwrap().contains("enabled by name"), "{err:?}");
    }
    let report = crate::detect(&[&bus as &dyn Bus]);
    assert!(report.devices.is_empty());
    assert!(fake.ops().is_empty(), "a gated driver touched the bus");

    // Named, it opens; `disable` still wins.
    let mut gate = DriverGate::allow_all();
    gate.enable.insert(fury::DRIVER.to_owned());
    let bus = WithGate(bus.0, gate);
    assert!(matches!(
        find_claim(&bus, candidate(&cands, 0x58)),
        Some(Claim::Open(_))
    ));
    assert!(matches!(
        find_claim(&bus, candidate(&cands, 0x77)),
        Some(Claim::Gated(_))
    ));
    let mut gate = bus.1.clone();
    gate.disable.insert(fury::DRIVER.to_owned());
    let bus = WithGate(bus.0, gate);
    assert!(matches!(
        find_claim(&bus, candidate(&cands, 0x58)),
        Some(Claim::Gated(_))
    ));

    // `buses()` gives the smbus bus a gate without the blanket switch (nothing is loaded or
    // scanned by building it).
    let mut cfg = DriversConfig::new();
    cfg.gate.set(DriverGate::allow_all());
    cfg.smbus = Some(smbus_config(false));
    let built = crate::buses(&cfg);
    let smbus = built.iter().find(|b| b.name() == BUS).unwrap();
    assert!(!smbus.gate().experimental);
}

#[test]
fn piix4_aux_port_is_off_by_default() {
    assert!(!SmbusConfig::default().piix4_aux_port);
}

#[test]
fn bus_exists_only_when_enabled() {
    let mut cfg = DriversConfig::new();
    cfg.smbus = Some(SmbusConfig::default());
    assert!(!crate::buses(&cfg).iter().any(|b| b.name() == BUS));
    // Building the bus loads nothing; it is never scanned here.
    cfg.smbus = Some(SmbusConfig {
        enabled: true,
        ..SmbusConfig::default()
    });
    assert!(crate::buses(&cfg).iter().any(|b| b.name() == BUS));
}

#[test]
fn paging_addresses_refuse_reads_too_and_ddr4_needs_all_three_spd_bytes() {
    // A read at 0x30-0x37 starts with a write-addressed phase (page select / write protect
    // on DDR4), so the host refuses it before the bus.
    let fake = FakeI2c::new().with_registers(0x50, DDR4_SPD);
    let (bus, fake) = setup(fake, amd_host(SUBSYS_MSI), false);
    let host = bus.bind().unwrap().hosts[0].0.clone();
    fake.take_ops();
    for addr in 0x30..=0x37u8 {
        let e = host.lock().read_byte_data(addr, 0).unwrap_err();
        assert_eq!(e.reason(), Some(orlum_core::reason::PROTECTED_ADDRESS));
        assert!(host.lock().read_byte(addr).is_err());
    }
    assert!(fake.ops().is_empty());

    assert_eq!(
        probe::classify_spd(&[0x23, 0x11, 0x0C]),
        probe::SpdKind::Ddr4
    );
    // Device type 0x0C alone (some other EEPROM) is not positive DDR4 evidence.
    assert_eq!(
        probe::classify_spd(&[0x00, 0x00, 0x0C]),
        probe::SpdKind::Unknown
    );
    assert_eq!(
        probe::classify_spd(&[0x23, 0x40, 0x0C]),
        probe::SpdKind::Unknown
    );
}
