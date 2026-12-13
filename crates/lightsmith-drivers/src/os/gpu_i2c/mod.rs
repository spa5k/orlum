// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! Lighting controllers on a graphics card's I2C bus (change `add-smbus-gpu-hue-devices`).
//!
//! The protocol code in this module talks only to [`crate::i2c::I2cBus`], so the same driver
//! runs over any GPU I2C master: NVIDIA's NVAPI today (`os/nvapi/i2c.rs`), an AMD bus later.
//! It holds no vendor-library types and builds and tests on every OS. For that reason the
//! files live under `os/gpu_i2c/` but the module is mounted at the crate root
//! (`crate::gpu_i2c`): the `os` module itself is Windows-only.
//!
//! - [`gigabyte`]: Gigabyte RGB Fusion 2 "Blackwell" cards (RTX 50 / RX 9000), experimental
//!   driver `gigabyte_gpu`.

pub mod gigabyte;

use lightsmith_core::{Error, Result};

/// PCI identity of a graphics card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PciIdentity {
    pub vendor: u16,
    pub device: u16,
    pub subsystem_vendor: u16,
    pub subsystem_device: u16,
}

impl PciIdentity {
    /// From the two 32-bit words NVML (`pciDeviceId`, `pciSubSystemId`) and NVAPI
    /// (`NvAPI_GPU_GetPCIIdentifiers`) report: the device id in the high 16 bits and the
    /// vendor id in the low 16 bits of each.
    pub const fn from_words(device_word: u32, subsystem_word: u32) -> Self {
        Self {
            vendor: (device_word & 0xFFFF) as u16,
            device: (device_word >> 16) as u16,
            subsystem_vendor: (subsystem_word & 0xFFFF) as u16,
            subsystem_device: (subsystem_word >> 16) as u16,
        }
    }

    /// `"<svid>:<ssid>"` in lower-case hex, e.g. `1458:4183` (the form config keys use).
    pub fn subsystem(&self) -> String {
        format!(
            "{:04x}:{:04x}",
            self.subsystem_vendor, self.subsystem_device
        )
    }
}

/// Parse a PCI subsystem id written as `"<svid>:<ssid>"` (four hex digits each, any case).
pub fn parse_subsystem(text: &str) -> Result<(u16, u16)> {
    let bad = || {
        Error::invalid_params(format!("'{text}' is not a PCI subsystem id"))
            .with_hint("Write it as \"<vendor>:<device>\" in hex, e.g. \"1458:4183\".")
    };
    let (v, d) = text.trim().split_once(':').ok_or_else(bad)?;
    let hex = |s: &str| {
        if s.len() == 4 && s.bytes().all(|b| b.is_ascii_hexdigit()) {
            u16::from_str_radix(s, 16).map_err(|_| bad())
        } else {
            Err(bad())
        }
    };
    Ok((hex(v)?, hex(d)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pci_words_split_like_nvml_and_nvapi() {
        let p = PciIdentity::from_words(0x2c05_10de, 0x4183_1458);
        assert_eq!(
            p,
            PciIdentity {
                vendor: 0x10de,
                device: 0x2c05,
                subsystem_vendor: 0x1458,
                subsystem_device: 0x4183,
            }
        );
        assert_eq!(p.subsystem(), "1458:4183");
    }

    #[test]
    fn subsystem_text() {
        assert_eq!(parse_subsystem("1458:4183").unwrap(), (0x1458, 0x4183));
        assert_eq!(parse_subsystem(" 1458:41CA ").unwrap(), (0x1458, 0x41ca));
        for bad in ["14584183", "1458:418", "1458:41830", "x458:4183", ":", ""] {
            assert!(parse_subsystem(bad).is_err(), "{bad}");
        }
    }
}
