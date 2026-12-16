// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! SMBus host controllers: identity, the PCI allow-list, and the shared, serialised handle
//! that the scan and every open device use.
//!
//! Drivers reach the bus only through [`Host::lock`] (crate-internal), which applies the
//! host's [`WritePolicy`] to every write. Tools outside the crate get [`Host::read_only`],
//! which refuses every write before the bus.

use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use orlum_core::Result;

use super::backend::PortAudit;
use super::conflicts::{self, ConflictCheck};
use super::guard::WritePolicy;
use crate::i2c::{I2cBus, ReadOnly};

/// PCI vendor id of AMD.
pub(crate) const PCI_VENDOR_AMD: u16 = 0x1022;
/// PCI vendor id of Intel.
pub(crate) const PCI_VENDOR_INTEL: u16 = 0x8086;
/// PCI subsystem vendor id of ASUS (Aura motherboard controllers are probed only on
/// ASUS boards, or when the subsystem id is blank).
pub(crate) const PCI_SUBSYS_ASUS: u16 = 0x1043;

/// SMBus host controllers that carry DIMM and motherboard lighting controllers. Any other
/// host is never bound, so nothing is ever sent on an unknown bus.
/// Source: OpenRGB `pci_ids/pci_ids.h`, macros `IF_DRAM_SMBUS` and `IF_MOBO_SMBUS` (the
/// motherboard list adds only "unknown" vendor 0 / 0xFFFF entries, which are not bound here).
pub(crate) const HOST_ALLOW_LIST: &[(u16, u16, &str)] = &[
    (PCI_VENDOR_AMD, 0x790B, "AMD FCH SMBus"),
    (PCI_VENDOR_INTEL, 0x3A30, "Intel ICH10 SMBus"),
    (PCI_VENDOR_INTEL, 0xA123, "Intel Sunrise Point-H SMBus"),
    (PCI_VENDOR_INTEL, 0x2085, "Intel Skylake-X PCU SMBus"),
    (PCI_VENDOR_INTEL, 0xA2A3, "Intel Kaby Lake-H SMBus"),
    (PCI_VENDOR_INTEL, 0xA323, "Intel Cannon Lake-H SMBus"),
    (PCI_VENDOR_INTEL, 0x06A3, "Intel Comet Lake-H SMBus"),
    (PCI_VENDOR_INTEL, 0xA3A3, "Intel Comet Lake-V SMBus"),
    (PCI_VENDOR_INTEL, 0x43A3, "Intel Tiger Lake SMBus"),
    (PCI_VENDOR_INTEL, 0x7AA3, "Intel Alder Lake SMBus"),
    (PCI_VENDOR_INTEL, 0x7A23, "Intel Raptor Lake SMBus"),
    (PCI_VENDOR_INTEL, 0x7F23, "Intel Arrow Lake SMBus"),
];

/// The allow-list entry for a host's PCI vendor/device id, if any.
pub(crate) fn host_allowed(vendor: u16, device: u16) -> Option<&'static str> {
    HOST_ALLOW_LIST
        .iter()
        .find(|(v, d, _)| *v == vendor && *d == device)
        .map(|(_, _, name)| *name)
}

/// Identity of a bound SMBus host controller (from the PawnIO module's `ioctl_identity`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostInfo {
    /// Controller type reported by the module, e.g. `PIIX4` or `i801`.
    pub driver: String,
    /// PIIX4 port (0 or 1); 0 for single-port hosts.
    pub port: u8,
    pub pci_vendor: u16,
    pub pci_device: u16,
    pub pci_subsys_vendor: u16,
    pub pci_subsys_device: u16,
    /// Intel only: the host's SPD write protection bit (`SMBHSTCFG.SPD_WD`), as reported
    /// read-only by the module (`ioctl_write_protection`). `None` when not available.
    pub write_protection: Option<bool>,
}

impl HostInfo {
    /// Short description, e.g. `PIIX4 port 0 (1022:790b)`.
    pub fn label(&self) -> String {
        format!(
            "{} port {} ({:04x}:{:04x})",
            self.driver, self.port, self.pci_vendor, self.pci_device
        )
    }

    /// Whether Aura motherboard controllers may be probed on this host (OpenRGB rule:
    /// ASUS subsystem vendor, or a blank subsystem id).
    pub fn may_have_aura_motherboard(&self) -> bool {
        matches!(self.pci_subsys_vendor, PCI_SUBSYS_ASUS | 0x0000 | 0xFFFF)
    }
}

/// Sleep hook for inter-transaction delays. Tests replace it so they run instantly.
pub(crate) type Pacer = Arc<dyn Fn(Duration) + Send + Sync>;

/// A bound host controller shared by the scan and the devices on it. Every bus access takes
/// the host lock, so a multi-transaction register operation (pointer write + data) is never
/// interleaved with another device's or the scan's traffic. Compound operations also use
/// [`crate::i2c::grouped`] so the backend keeps other programs off the bus for their length.
pub struct Host {
    info: HostInfo,
    bus: Mutex<PolicyBus>,
    /// The same policy the bus applies (readable without taking the bus lock).
    policy: Arc<WritePolicy>,
    pacer: Pacer,
    conflicts: ConflictCheck,
    port_audit: Option<Arc<PortAudit>>,
}

impl fmt::Debug for Host {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Host").field("info", &self.info).finish()
    }
}

impl Host {
    /// A host with a fresh [`WritePolicy`] (strictest until the generation is fixed) and the
    /// platform's running-program check ([`conflicts::running_tool`]).
    pub fn new(info: HostInfo, bus: Box<dyn I2cBus>) -> Self {
        let policy = Arc::new(WritePolicy::new());
        Self {
            info,
            bus: Mutex::new(PolicyBus {
                inner: bus,
                policy: Arc::clone(&policy),
            }),
            policy,
            pacer: Arc::new(std::thread::sleep),
            conflicts: Arc::new(conflicts::running_tool),
            port_audit: None,
        }
    }

    /// Replace the sleep used for bus pacing (tests).
    pub fn with_pacer(mut self, pacer: Pacer) -> Self {
        self.pacer = pacer;
        self
    }

    /// Share `policy` with the backend that enforces it too.
    pub fn with_policy(mut self, policy: Arc<WritePolicy>) -> Self {
        self.bus.get_mut().unwrap_or_else(|e| e.into_inner()).policy = Arc::clone(&policy);
        self.policy = policy;
        self
    }

    /// Replace the check for other lighting / SMBus programs (tests).
    pub fn with_conflict_check(mut self, check: ConflictCheck) -> Self {
        self.conflicts = check;
        self
    }

    /// Attach the backend's record of PIIX4 port selections.
    pub fn with_port_audit(mut self, audit: Arc<PortAudit>) -> Self {
        self.port_audit = Some(audit);
        self
    }

    pub fn info(&self) -> &HostInfo {
        &self.info
    }

    /// The host's write policy (fixed once with the machine's memory generation).
    pub fn policy(&self) -> &Arc<WritePolicy> {
        &self.policy
    }

    /// The record of PIIX4 port selections, when the backend keeps one.
    pub fn port_audit(&self) -> Option<&Arc<PortAudit>> {
        self.port_audit.as_ref()
    }

    /// Refuse with `ownership_conflict` while a known lighting or SMBus program runs.
    pub fn check_conflicts(&self) -> Result<()> {
        match (self.conflicts)() {
            Some(name) => Err(conflicts::conflict_error(&name)),
            None => Ok(()),
        }
    }

    /// Exclusive access to the bus for one register operation or one frame. Every write is
    /// checked against the host's [`WritePolicy`] before it reaches the backend.
    pub(crate) fn lock(&self) -> MutexGuard<'_, PolicyBus> {
        self.bus
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Exclusive, read-only access for tools: every write is refused before the bus.
    pub fn read_only(&self) -> ReadGuard<'_> {
        ReadGuard(self.lock())
    }

    /// Wait `d` (bus pacing).
    pub fn pause(&self, d: Duration) {
        if !d.is_zero() {
            (self.pacer)(d);
        }
    }

    pub(crate) fn pacer(&self) -> &Pacer {
        &self.pacer
    }
}

/// The bus of a [`Host`] with the host's write policy applied to every write.
pub(crate) struct PolicyBus {
    inner: Box<dyn I2cBus>,
    policy: Arc<WritePolicy>,
}

impl I2cBus for PolicyBus {
    fn label(&self) -> String {
        self.inner.label()
    }
    fn read_byte(&mut self, addr: u8) -> Result<u8> {
        self.policy.check_access(addr)?;
        self.inner.read_byte(addr)
    }
    fn read_byte_data(&mut self, addr: u8, command: u8) -> Result<u8> {
        self.policy.check_access(addr)?;
        self.inner.read_byte_data(addr, command)
    }
    fn read_word_data(&mut self, addr: u8, command: u8) -> Result<u16> {
        self.policy.check_access(addr)?;
        self.inner.read_word_data(addr, command)
    }
    fn read_block_data(&mut self, addr: u8, command: u8) -> Result<Vec<u8>> {
        self.policy.check_access(addr)?;
        self.inner.read_block_data(addr, command)
    }
    fn write_byte(&mut self, addr: u8, value: u8) -> Result<()> {
        self.policy.check_write(addr)?;
        self.inner.write_byte(addr, value)
    }
    fn write_byte_data(&mut self, addr: u8, command: u8, value: u8) -> Result<()> {
        self.policy.check_write(addr)?;
        self.inner.write_byte_data(addr, command, value)
    }
    fn write_word_data(&mut self, addr: u8, command: u8, value: u16) -> Result<()> {
        self.policy.check_write(addr)?;
        self.inner.write_word_data(addr, command, value)
    }
    fn write_block_data(&mut self, addr: u8, command: u8, data: &[u8]) -> Result<()> {
        self.policy.check_write(addr)?;
        self.inner.write_block_data(addr, command, data)
    }
    fn i2c_write(&mut self, addr: u8, data: &[u8]) -> Result<()> {
        self.policy.check_write(addr)?;
        self.inner.i2c_write(addr, data)
    }
    fn i2c_read(&mut self, addr: u8, buf: &mut [u8]) -> Result<()> {
        self.policy.check_access(addr)?;
        self.inner.i2c_read(addr, buf)
    }
    fn begin_group(&mut self) -> Result<()> {
        self.inner.begin_group()
    }
    fn end_group(&mut self) {
        self.inner.end_group();
    }
}

/// Exclusive, read-only access to a [`Host`] for tools (see [`Host::read_only`]).
pub struct ReadGuard<'a>(MutexGuard<'a, PolicyBus>);

impl ReadGuard<'_> {
    /// The bus as a [`ReadOnly`] view: reads pass, every write is refused before the bus.
    pub fn bus(&mut self) -> ReadOnly<'_> {
        ReadOnly(&mut *self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allow_list_lookup() {
        assert_eq!(host_allowed(0x1022, 0x790B), Some("AMD FCH SMBus"));
        assert!(host_allowed(0x8086, 0x7A23).is_some());
        // An Intel SMBus not on the list (and anything else) is never bound.
        assert!(host_allowed(0x8086, 0x1234).is_none());
        assert!(host_allowed(0x10de, 0x790B).is_none());
    }
}
