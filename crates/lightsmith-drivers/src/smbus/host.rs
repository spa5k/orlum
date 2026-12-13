// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! SMBus host controllers: identity, the PCI allow-list, and the shared, serialised handle
//! that the scan and every open device use.

use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use crate::i2c::I2cBus;

/// PCI vendor id of AMD.
pub const PCI_VENDOR_AMD: u16 = 0x1022;
/// PCI vendor id of Intel.
pub const PCI_VENDOR_INTEL: u16 = 0x8086;
/// PCI subsystem vendor id of ASUS (Aura motherboard controllers are probed only on
/// ASUS boards, or when the subsystem id is blank).
pub const PCI_SUBSYS_ASUS: u16 = 0x1043;

/// SMBus host controllers that carry DIMM and motherboard lighting controllers. Any other
/// host is never bound, so nothing is ever sent on an unknown bus.
/// Source: OpenRGB `pci_ids/pci_ids.h`, macros `IF_DRAM_SMBUS` and `IF_MOBO_SMBUS` (the
/// motherboard list adds only "unknown" vendor 0 / 0xFFFF entries, which are not bound here).
pub const HOST_ALLOW_LIST: &[(u16, u16, &str)] = &[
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
pub fn host_allowed(vendor: u16, device: u16) -> Option<&'static str> {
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
pub type Pacer = Arc<dyn Fn(Duration) + Send + Sync>;

/// A bound host controller shared by the scan and the devices on it. Every bus access takes
/// the host lock, so a multi-transaction register operation (pointer write + data) is never
/// interleaved with another device's or the scan's traffic.
pub struct Host {
    info: HostInfo,
    bus: Mutex<Box<dyn I2cBus>>,
    pacer: Pacer,
}

impl fmt::Debug for Host {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Host").field("info", &self.info).finish()
    }
}

impl Host {
    pub fn new(info: HostInfo, bus: Box<dyn I2cBus>) -> Self {
        Self {
            info,
            bus: Mutex::new(bus),
            pacer: Arc::new(std::thread::sleep),
        }
    }

    /// Replace the sleep used for bus pacing (tests).
    pub fn with_pacer(mut self, pacer: Pacer) -> Self {
        self.pacer = pacer;
        self
    }

    pub fn info(&self) -> &HostInfo {
        &self.info
    }

    /// Exclusive access to the bus for one register operation or one frame.
    pub fn lock(&self) -> MutexGuard<'_, Box<dyn I2cBus>> {
        self.bus.lock().unwrap_or_else(|e| e.into_inner())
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
