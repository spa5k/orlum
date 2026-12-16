// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Portable core of the PawnIO SMBus backend: the transfer layer between the drivers and a
//! loaded module, independent of the Win32 calls, so it is unit-tested with a fake module
//! executor and a fake system lock.
//!
//! - Every write is checked against the host's [`WritePolicy`] before the SMBus mutex is
//!   taken: SPD / page-select addresses always, the DDR5 sideband ranges until the machine is
//!   fixed as DDR4. No driver `Guard` is needed for that.
//! - The system-wide SMBus mutex (and, on PIIX4, the port selection and its restore) is held
//!   around one transfer, or around a whole group ([`I2cBus::begin_group`]) so a compound
//!   operation is never split by another program. It is released through a drop guard, so a
//!   panic cannot leave it held; an abandoned mutex and a failed port restore are logged.
//! - Every port selection is recorded in a [`PortAudit`] (previous value, restore result),
//!   which the probe example prints.
//! - Module files are accepted only when their SHA-256 is on [`KNOWN_MODULES`], the builds
//!   whose argument layout was verified.

use std::collections::BTreeSet;
use std::ffi::CStr;
use std::fmt;
use std::sync::{Arc, Mutex};

use orlum_core::hex;
use orlum_core::{Error, Result};
use sha2::{Digest, Sha256};

use super::guard::WritePolicy;
use super::host::HostInfo;
use super::xfer::{self, BlockLayout, XFER_IN, XFER_OUT, Xfer};
use crate::i2c::{I2cBus, check_addr};

/// A PawnIO module build whose `ioctl_smbus_xfer` / `ioctl_identity` /
/// `ioctl_piix4_port_sel` argument layout was checked against its source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    not(windows),
    expect(
        unreachable_pub,
        reason = "public through the Windows-only PawnIO backend"
    )
)]
pub struct KnownModule {
    /// File name inside the release zip.
    pub file: &'static str,
    /// SHA-256 of the file, lowercase hex.
    pub sha256: &'static str,
    /// PawnIO.Modules release tag.
    pub release: &'static str,
    pub layout: BlockLayout,
}

/// Module builds Orlum loads. Any other file is refused with a hint.
///
/// Source of every hash: the official release asset
/// `https://github.com/namazso/PawnIO.Modules/releases/download/0.2.12/release_0_2_12.zip`
/// (zip SHA-256 `09698897ce19b92f1043a2e322cfcf0b1fe823e0b576971b178a65244fb0af9d`, as
/// listed by GitHub for the asset), hashed as extracted. The layout of that release was
/// checked against its sources (`SmbusPIIX4.p` blob `2e0e794`, `SmbusI801.p` blob `500ad7e`,
/// `include/util.inc` blob `e97c31b`).
///
/// To add a build: download the official release zip, check its digest against the release
/// page, re-check `ioctl_smbus_xfer`, `ioctl_identity`, `ioctl_piix4_port_sel` and the block
/// read packing in that release's sources, then add one entry per file here with the
/// release tag and its source blob ids in a comment.
pub(crate) const KNOWN_MODULES: &[KnownModule] = &[
    KnownModule {
        file: "SmbusPIIX4.bin",
        sha256: "91f9b4b1c39e3d399ce48477a89d8f6bd3e58a2241064a4daec3a1513dff56e5",
        release: "0.2.12",
        layout: BlockLayout::Piix4,
    },
    KnownModule {
        file: "SmbusI801.bin",
        sha256: "a0f7d066e7efda28c0e754c1f52dbd8dc280d388ba8575b514a80cb67490530c",
        release: "0.2.12",
        layout: BlockLayout::I801,
    },
];

/// SHA-256 of `bytes`, lowercase hex.
pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(&Sha256::digest(bytes))
}

/// The allow-list entry for a module file name and hash.
pub(crate) fn known_module(file: &str, sha256: &str) -> Option<&'static KnownModule> {
    KNOWN_MODULES
        .iter()
        .find(|m| m.file.eq_ignore_ascii_case(file) && m.sha256 == sha256)
}

/// Accept `blob` as module `file` only when its hash is on [`KNOWN_MODULES`]. The hash is
/// logged either way.
pub(crate) fn verify_module(file: &str, blob: &[u8]) -> Result<&'static KnownModule> {
    let hash = sha256_hex(blob);
    match known_module(file, &hash) {
        Some(m) => {
            tracing::info!(bus = super::BUS, driver = "pawnio", module = file, sha256 = %hash, release = m.release, "PawnIO module verified");
            Ok(m)
        }
        None => {
            tracing::warn!(bus = super::BUS, driver = "pawnio", module = file, sha256 = %hash, "PawnIO module refused: unknown build");
            let known: Vec<String> = KNOWN_MODULES
                .iter()
                .filter(|m| m.file.eq_ignore_ascii_case(file))
                .map(|m| format!("{} {}", m.release, m.sha256))
                .collect();
            Err(Error::unsupported(format!(
                "the PawnIO module {file} (SHA-256 {hash}) is not a build Orlum has verified; it was not loaded"
            ))
            .with_reason(orlum_core::reason::PAWNIO_MODULE_UNVERIFIED)
            .with_hint(format!(
                "Use {file} from the official PawnIO.Modules release (https://github.com/namazso/PawnIO.Modules/releases), one of: {}. A newer build is accepted once its argument layout has been checked and its hash added to KNOWN_MODULES in crates/orlum-drivers/src/smbus/backend.rs.",
                if known.is_empty() {
                    "(none for this file name)".to_owned()
                } else {
                    known.join("; ")
                }
            )))
        }
    }
}

/// A loaded PawnIO module instance.
pub(crate) trait ModuleExec: Send {
    /// Run module function `name`. Returns the number of output cells written.
    fn execute(&mut self, name: &CStr, input: &[u64], out: &mut [u64]) -> Result<usize>;
}

/// How the system-wide SMBus lock was obtained.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LockOutcome {
    Acquired,
    /// The previous owner ended without releasing it (bus state unknown, but ours now).
    Abandoned,
}

/// The system-wide SMBus lock (`Global\Access_SMBUS.HTP.Method` on Windows). Acquire and
/// release happen on the same thread.
pub(crate) trait SystemLock: Send {
    /// Take the lock, or fail (busy) without sending anything.
    fn acquire(&self) -> Result<LockOutcome>;
    fn release(&self) -> Result<()>;
}

/// What happened to the AMD PIIX4 port-select register, for the probe report.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PortAuditData {
    /// Port selections sent.
    pub selects: u64,
    /// Port selections that failed (the transfer was not sent).
    pub select_failures: u64,
    /// Distinct port values found selected before our selection.
    pub previous: BTreeSet<i64>,
    /// Restores of a previous port value that succeeded.
    pub restores: u64,
    /// Restores that failed, with the error.
    pub restore_failures: Vec<String>,
}

/// Shared record of port selections on one host.
#[derive(Debug, Default)]
pub struct PortAudit(Mutex<PortAuditData>);

impl PortAudit {
    pub fn snapshot(&self) -> PortAuditData {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    fn update(&self, f: impl FnOnce(&mut PortAuditData)) {
        f(&mut self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner));
    }
}

/// An SMBus host bound through a module, over executor `E` and system lock `L`.
pub(crate) struct ModuleBus<E: ModuleExec, L: SystemLock> {
    exec: E,
    lock: L,
    info: HostInfo,
    layout: BlockLayout,
    /// `Some(port)` for PIIX4 hosts: the port is selected (and the primary port restored)
    /// while the lock is held.
    piix4_port: Option<u8>,
    policy: Arc<WritePolicy>,
    audit: Arc<PortAudit>,
    /// Open group nesting depth; the lock is held while it is above zero.
    depth: usize,
    /// Port value to restore when the lock is released.
    restore: Option<i64>,
}

impl<E: ModuleExec, L: SystemLock> fmt::Debug for ModuleBus<E, L> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ModuleBus")
            .field("info", &self.info)
            .field("layout", &self.layout)
            .finish()
    }
}

impl<E: ModuleExec, L: SystemLock> ModuleBus<E, L> {
    pub(crate) fn new(
        exec: E,
        lock: L,
        info: HostInfo,
        layout: BlockLayout,
        piix4_port: Option<u8>,
        policy: Arc<WritePolicy>,
        audit: Arc<PortAudit>,
    ) -> Self {
        Self {
            exec,
            lock,
            info,
            layout,
            piix4_port,
            policy,
            audit,
            depth: 0,
            restore: None,
        }
    }

    pub(crate) fn info(&self) -> &HostInfo {
        &self.info
    }

    fn port_sel(&mut self, port: i64) -> Result<i64> {
        let mut out = [0u64; 1];
        self.exec
            .execute(c"ioctl_piix4_port_sel", &[port as u64], &mut out)?;
        Ok(out[0] as i64)
    }

    /// Take the system lock and select the PIIX4 port. On failure nothing is held.
    fn enter(&mut self) -> Result<()> {
        if self.lock.acquire()? == LockOutcome::Abandoned {
            tracing::warn!(bus = super::BUS, driver = "pawnio", host = %self.info.label(), "the SMBus mutex was abandoned by its previous owner; continuing");
        }
        if let Some(port) = self.piix4_port {
            match self.port_sel(i64::from(port)) {
                Ok(old) => {
                    self.audit.update(|a| {
                        a.selects += 1;
                        a.previous.insert(old);
                    });
                    // Port 1 only switches this module instance to the auxiliary base; only
                    // the primary port index is shared hardware state to put back.
                    self.restore = (port == 0 && old != 0).then_some(old);
                }
                Err(e) => {
                    self.audit.update(|a| a.select_failures += 1);
                    self.release_lock();
                    return Err(e);
                }
            }
        }
        Ok(())
    }

    /// Restore the previous port and release the system lock.
    fn leave(&mut self) {
        if let Some(old) = self.restore.take() {
            match self.port_sel(old) {
                Ok(_) => self.audit.update(|a| a.restores += 1),
                Err(e) => {
                    tracing::warn!(bus = super::BUS, driver = "pawnio", host = %self.info.label(), port = old, error = %e, "restoring the previous PIIX4 port failed");
                    let msg = e.to_string();
                    self.audit.update(|a| a.restore_failures.push(msg));
                }
            }
        }
        self.release_lock();
    }

    fn release_lock(&mut self) {
        if let Err(e) = self.lock.release() {
            tracing::warn!(bus = super::BUS, driver = "pawnio", host = %self.info.label(), error = %e, "releasing the SMBus mutex failed");
        }
    }

    fn xfer_raw(&mut self, input: &[u64; XFER_IN]) -> Result<[u64; XFER_OUT]> {
        let mut out = [0u64; XFER_OUT];
        self.exec.execute(c"ioctl_smbus_xfer", input, &mut out)?;
        Ok(out)
    }

    /// One transaction. Writes are checked against the policy before the lock is taken.
    fn transfer(&mut self, addr: u8, x: &Xfer<'_>) -> Result<[u64; XFER_OUT]> {
        check_addr(addr)?;
        self.policy.check_access(addr)?;
        if x.is_write() {
            self.policy.check_write(addr)?;
        }
        let input = xfer::pack(addr, x)?;
        if self.depth > 0 {
            return self.xfer_raw(&input);
        }
        self.enter()?;
        let held = Held(self);
        held.0.xfer_raw(&input)
    }
}

/// Leaves the held state when dropped, also while unwinding.
struct Held<'a, E: ModuleExec, L: SystemLock>(&'a mut ModuleBus<E, L>);

impl<E: ModuleExec, L: SystemLock> Drop for Held<'_, E, L> {
    fn drop(&mut self) {
        self.0.leave();
    }
}

impl<E: ModuleExec, L: SystemLock> Drop for ModuleBus<E, L> {
    fn drop(&mut self) {
        if self.depth > 0 {
            self.depth = 0;
            self.leave();
        }
    }
}

impl<E: ModuleExec, L: SystemLock> I2cBus for ModuleBus<E, L> {
    fn label(&self) -> String {
        format!("PawnIO {}", self.info.label())
    }
    fn read_byte(&mut self, addr: u8) -> Result<u8> {
        Ok(self.transfer(addr, &Xfer::ReadByte)?[0] as u8)
    }
    fn read_byte_data(&mut self, addr: u8, command: u8) -> Result<u8> {
        Ok(self.transfer(addr, &Xfer::ReadByteData(command))?[0] as u8)
    }
    fn read_word_data(&mut self, addr: u8, command: u8) -> Result<u16> {
        Ok(self.transfer(addr, &Xfer::ReadWordData(command))?[0] as u16)
    }
    fn read_block_data(&mut self, addr: u8, command: u8) -> Result<Vec<u8>> {
        let out = self.transfer(addr, &Xfer::ReadBlockData(command))?;
        xfer::unpack_block(self.layout, &out)
    }
    fn write_byte(&mut self, addr: u8, value: u8) -> Result<()> {
        self.transfer(addr, &Xfer::WriteByte(value)).map(drop)
    }
    fn write_byte_data(&mut self, addr: u8, command: u8, value: u8) -> Result<()> {
        self.transfer(addr, &Xfer::WriteByteData(command, value))
            .map(drop)
    }
    fn write_word_data(&mut self, addr: u8, command: u8, value: u16) -> Result<()> {
        self.transfer(addr, &Xfer::WriteWordData(command, value))
            .map(drop)
    }
    fn write_block_data(&mut self, addr: u8, command: u8, data: &[u8]) -> Result<()> {
        self.transfer(addr, &Xfer::WriteBlockData(command, data))
            .map(drop)
    }
    fn begin_group(&mut self) -> Result<()> {
        if self.depth == 0 {
            self.enter()?;
        }
        self.depth += 1;
        Ok(())
    }
    fn end_group(&mut self) {
        match self.depth {
            0 => {}
            1 => {
                self.depth = 0;
                self.leave();
            }
            _ => self.depth -= 1,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i2c::grouped;
    use crate::smbus::guard::MemoryGeneration;

    /// Everything the fakes saw, in order.
    #[derive(Debug, Clone, PartialEq, Eq)]
    enum Ev {
        Acquire,
        Release,
        PortSel(i64),
        Xfer { addr: u64, write: bool },
    }

    #[derive(Clone, Default)]
    struct Log(Arc<Mutex<Vec<Ev>>>);

    impl Log {
        fn push(&self, e: Ev) {
            self.0.lock().unwrap().push(e);
        }
        fn take(&self) -> Vec<Ev> {
            std::mem::take(&mut self.0.lock().unwrap())
        }
    }

    struct FakeExec {
        log: Log,
        /// Port the module reports as previously selected.
        port: i64,
        block_reply: [u64; XFER_OUT],
    }

    impl ModuleExec for FakeExec {
        fn execute(&mut self, name: &CStr, input: &[u64], out: &mut [u64]) -> Result<usize> {
            match name.to_bytes() {
                b"ioctl_piix4_port_sel" => {
                    self.log.push(Ev::PortSel(input[0] as i64));
                    out[0] = self.port as u64;
                    self.port = input[0] as i64;
                    Ok(1)
                }
                b"ioctl_smbus_xfer" => {
                    self.log.push(Ev::Xfer {
                        addr: input[0],
                        write: input[1] == xfer::WRITE,
                    });
                    if input[3] == xfer::PROTO_BLOCK_DATA && input[1] == xfer::READ {
                        out.copy_from_slice(&self.block_reply);
                    }
                    Ok(out.len())
                }
                _ => Err(Error::unsupported("unknown ioctl")),
            }
        }
    }

    struct FakeLock(Log);

    impl SystemLock for FakeLock {
        fn acquire(&self) -> Result<LockOutcome> {
            self.0.push(Ev::Acquire);
            Ok(LockOutcome::Acquired)
        }
        fn release(&self) -> Result<()> {
            self.0.push(Ev::Release);
            Ok(())
        }
    }

    fn info() -> HostInfo {
        HostInfo {
            driver: "PIIX4".into(),
            port: 0,
            pci_vendor: 0x1022,
            pci_device: 0x790B,
            pci_subsys_vendor: 0x1043,
            pci_subsys_device: 0,
            write_protection: None,
        }
    }

    fn bus(
        port: Option<u8>,
        previous_port: i64,
        layout: BlockLayout,
    ) -> (
        ModuleBus<FakeExec, FakeLock>,
        Log,
        Arc<WritePolicy>,
        Arc<PortAudit>,
    ) {
        let log = Log::default();
        let policy = Arc::new(WritePolicy::new());
        let audit = Arc::new(PortAudit::default());
        let b = ModuleBus::new(
            FakeExec {
                log: log.clone(),
                port: previous_port,
                block_reply: [0; XFER_OUT],
            },
            FakeLock(log.clone()),
            info(),
            layout,
            port,
            Arc::clone(&policy),
            Arc::clone(&audit),
        );
        (b, log, policy, audit)
    }

    #[test]
    fn backend_refuses_protected_writes_without_any_guard() {
        let (mut b, log, policy, _) = bus(Some(0), 0, BlockLayout::Piix4);
        // SPD, page select and (generation not yet fixed) the DDR5 sideband ranges.
        for addr in [0x50, 0x57, 0x36, 0x37, 0x30, 0x10, 0x48, 0x4F, 0x58, 0x5F] {
            for e in [
                b.write_byte(addr, 0).unwrap_err(),
                b.write_byte_data(addr, 0, 0).unwrap_err(),
                b.write_word_data(addr, 0, 0).unwrap_err(),
                b.write_block_data(addr, 0, &[0]).unwrap_err(),
            ] {
                assert_eq!(
                    e.reason(),
                    Some(orlum_core::reason::PROTECTED_ADDRESS),
                    "0x{addr:02x}"
                );
            }
        }
        // Refused before the mutex: the lock was never taken, no port was selected.
        assert!(log.take().is_empty());
        // Reads of those addresses pass.
        b.read_byte_data(0x50, 0).unwrap();
        b.read_byte_data(0x4F, 0).unwrap();
        // Each read: acquire, port select, transfer, release (port 0 already selected).
        assert_eq!(log.take().len(), 2 * 4);

        // Fixed as DDR5 the ban stays; a write elsewhere goes out.
        policy.fix(MemoryGeneration::Ddr5).unwrap();
        assert!(b.write_byte_data(0x4E, 0, 0).is_err());
        assert!(b.write_byte_data(0x5A, 0, 0).is_err());
        assert!(log.take().is_empty());
        b.write_byte_data(0x77, 1, 2).unwrap();
        assert_eq!(
            log.take(),
            [
                Ev::Acquire,
                Ev::PortSel(0),
                Ev::Xfer {
                    addr: 0x77,
                    write: true
                },
                Ev::Release
            ]
        );
    }

    #[test]
    fn ddr4_machine_unlocks_only_the_ddr5_ranges() {
        let (mut b, log, policy, _) = bus(None, 0, BlockLayout::I801);
        policy.fix(MemoryGeneration::Ddr4).unwrap();
        b.write_byte_data(0x58, 0x08, 0x53).unwrap();
        assert!(b.write_byte_data(0x50, 0, 0).is_err());
        assert_eq!(
            log.take(),
            [
                Ev::Acquire,
                Ev::Xfer {
                    addr: 0x58,
                    write: true
                },
                Ev::Release
            ]
        );
    }

    #[test]
    fn a_group_holds_the_mutex_and_the_port_once() {
        // Another program left port 2 selected: we select 0 once for the whole group and
        // restore 2 once at the end.
        let (mut b, log, _, audit) = bus(Some(0), 2, BlockLayout::Piix4);
        grouped(&mut b, |b| {
            b.write_word_data(0x77, 0x00, 0xA080)?;
            b.write_byte_data(0x77, 0x01, 0x01)?;
            grouped(b, |b| b.read_byte_data(0x77, 0x81))?;
            b.write_word_data(0x77, 0x00, 0x0080)
        })
        .unwrap();
        let x = |write| Ev::Xfer { addr: 0x77, write };
        assert_eq!(
            log.take(),
            [
                Ev::Acquire,
                Ev::PortSel(0),
                x(true),
                x(true),
                x(false),
                x(true),
                Ev::PortSel(2),
                Ev::Release
            ]
        );
        let a = audit.snapshot();
        assert_eq!(a.selects, 1);
        assert_eq!(a.previous.iter().copied().collect::<Vec<_>>(), [2]);
        assert_eq!(a.restores, 1);
        assert!(a.restore_failures.is_empty());

        // Without a group every transfer takes and releases the mutex.
        b.read_byte_data(0x77, 0xA0).unwrap();
        b.read_byte_data(0x77, 0xA1).unwrap();
        let evs = log.take();
        assert_eq!(evs.iter().filter(|e| **e == Ev::Acquire).count(), 2);
        assert_eq!(evs.iter().filter(|e| **e == Ev::Release).count(), 2);
    }

    #[test]
    fn a_group_is_released_after_an_error_and_after_a_panic() {
        let (mut b, log, _, _) = bus(None, 0, BlockLayout::Piix4);
        let r: Result<()> = grouped(&mut b, |b| {
            b.write_byte_data(0x77, 1, 1)?;
            b.write_byte_data(0x50, 1, 1)
        });
        assert!(r.is_err());
        let evs = log.take();
        assert_eq!(evs.first(), Some(&Ev::Acquire));
        assert_eq!(evs.last(), Some(&Ev::Release));

        let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _ = grouped(&mut b, |b| -> Result<()> {
                b.read_byte_data(0x77, 0)?;
                panic!("driver bug");
            });
        }));
        assert!(caught.is_err());
        let evs = log.take();
        assert_eq!(evs.last(), Some(&Ev::Release), "{evs:?}");
    }

    #[test]
    fn block_reads_are_decoded_per_module() {
        let (mut b, _, _, _) = bus(None, 0, BlockLayout::I801);
        b.exec.block_reply[0] = 2;
        b.exec.block_reply[1] = u64::from_le_bytes([0x11, 0x22, 0, 0, 0, 0, 0, 0]);
        assert_eq!(b.read_block_data(0x77, 0).unwrap(), [0x11, 0x22]);
        let (mut b, _, _, _) = bus(None, 0, BlockLayout::Piix4);
        b.exec.block_reply[0] = u64::from_le_bytes([2, 0x11, 0x22, 0, 0, 0, 0, 0]);
        assert_eq!(b.read_block_data(0x77, 0).unwrap(), [0x11, 0x22]);
    }

    #[test]
    fn only_verified_module_builds_are_accepted() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let e = verify_module("SmbusPIIX4.bin", b"not the module").unwrap_err();
        assert_eq!(
            e.reason(),
            Some(orlum_core::reason::PAWNIO_MODULE_UNVERIFIED)
        );
        assert!(e.hint().unwrap().contains("0.2.12"));
        let m = known_module("smbuspiix4.bin", KNOWN_MODULES[0].sha256).unwrap();
        assert_eq!(m.layout, BlockLayout::Piix4);
        // A known hash under another file name is not accepted.
        assert!(known_module("SmbusI801.bin", KNOWN_MODULES[0].sha256).is_none());
        for m in KNOWN_MODULES {
            assert_eq!(m.sha256.len(), 64);
            assert!(
                m.sha256
                    .bytes()
                    .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
            );
        }
    }
}
