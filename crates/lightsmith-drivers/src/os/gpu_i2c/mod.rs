// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! Lighting controllers that sit behind a graphics card's I2C master (AMD ADLX today; NVAPI
//! I2C later). Every protocol here is written purely against [`I2cBus`], so this module and
//! its tests are portable; only the bus backends (`os/adlx.rs`) are Windows-only.
//!
//! A protocol driver is one [`GpuI2cDriver`] entry in [`DRIVERS`]. Matching a card is a pure
//! lookup on its PCI ids ([`claim`]); the driver's read-only identification and its writes
//! happen only after the `[drivers]` gate allows it (the backend checks the gate before it
//! even asks the display driver for an I2C interface). Adding a driver for another board
//! partner (for example `gigabyte_gpu` on AMD cards with subsystem vendor `1458`) is one
//! module plus one entry in [`DRIVERS`].

pub mod gigabyte;
pub mod gigabyte_amd;
pub mod sapphire;

use std::time::Duration;

use lightsmith_core::{Caps, ModeInfo, ModeSettings, Result, Rgb, Zone};

use crate::Stability;
use crate::i2c::{I2cBus, I2cOp, ReadOnly};

/// PCI identity of a graphics card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PciIds {
    pub vendor: u16,
    pub device: u16,
    pub subsystem_vendor: u16,
    pub subsystem_device: u16,
}

/// PCI vendor id of AMD graphics cards.
pub const PCI_VENDOR_AMD: u16 = 0x1002;

/// A card a protocol driver claims by its PCI ids.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CardMatch {
    /// Documented 7-bit I2C address of the lighting controller on this card.
    pub address: u8,
    /// Board name from the driver's table.
    pub board: &'static str,
    /// Driver-specific protocol variant (for example the controller generation).
    pub variant: u8,
}

/// Zones, modes and caps a lighting controller adds to its GPU device.
#[derive(Debug, Clone)]
pub struct LightingLayout {
    pub zones: Vec<Zone>,
    pub modes: Vec<ModeInfo>,
    pub caps: Caps,
    pub min_frame_interval: Duration,
}

/// An opened lighting controller. The GPU device delegates its lighting calls here.
pub trait GpuLighting: Send {
    /// Zones, modes and caps (fixed for the life of the controller).
    fn layout(&self) -> LightingLayout;
    /// Switch to mode `index` of [`GpuLighting::layout`] with validated `settings`.
    fn set_mode(&mut self, index: usize, settings: &ModeSettings) -> Result<()>;
    /// One colour per LED across all zones, in zone order (length already checked).
    fn write_colors(&mut self, colors: &[Rgb]) -> Result<()>;
}

/// [`GpuI2cDriver::open`]: take the bus for a matched card.
pub type OpenFn = fn(Box<dyn I2cBus>, &CardMatch) -> Result<Box<dyn GpuLighting>>;

/// A lighting protocol behind a GPU I2C bus.
pub struct GpuI2cDriver {
    /// Driver name used with the `[drivers]` gate.
    pub name: &'static str,
    pub stability: Stability,
    /// Every I2C address the driver ever talks to (for probes and reviews).
    pub addresses: &'static [u8],
    /// Pure lookup: is this one of the driver's documented cards? No bus access.
    pub lookup: fn(&PciIds) -> Option<CardMatch>,
    /// Documented read-only identification. Gets the bus only through [`ReadOnly`].
    pub identify: fn(&mut ReadOnly<'_>, &CardMatch) -> Result<()>,
    /// Take the bus. Nothing is written until the first mode change or frame.
    pub open: OpenFn,
}

impl std::fmt::Debug for GpuI2cDriver {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GpuI2cDriver")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

/// Every GPU I2C lighting driver, in match order.
pub static DRIVERS: &[&GpuI2cDriver] = &[&sapphire::DRIVER, &gigabyte_amd::DRIVER];

/// The first driver whose table lists this card. Pure: touches no bus.
pub fn claim(pci: &PciIds) -> Option<(&'static GpuI2cDriver, CardMatch)> {
    DRIVERS
        .iter()
        .find_map(|d| (d.lookup)(pci).map(|m| (*d, m)))
}

/// Bus wrapper that records every transaction it forwards (probe output: "what was sent").
pub struct Recorder<'a> {
    inner: &'a mut dyn I2cBus,
    ops: Vec<I2cOp>,
}

impl<'a> Recorder<'a> {
    pub fn new(inner: &'a mut dyn I2cBus) -> Self {
        Self {
            inner,
            ops: Vec::new(),
        }
    }

    /// Transactions forwarded so far, in order.
    pub fn ops(&self) -> &[I2cOp] {
        &self.ops
    }
}

impl I2cBus for Recorder<'_> {
    fn label(&self) -> String {
        self.inner.label()
    }
    fn read_byte(&mut self, addr: u8) -> Result<u8> {
        self.ops.push(I2cOp::ReadByte { addr });
        self.inner.read_byte(addr)
    }
    fn read_byte_data(&mut self, addr: u8, command: u8) -> Result<u8> {
        self.ops.push(I2cOp::ReadByteData { addr, command });
        self.inner.read_byte_data(addr, command)
    }
    fn read_word_data(&mut self, addr: u8, command: u8) -> Result<u16> {
        self.ops.push(I2cOp::ReadWordData { addr, command });
        self.inner.read_word_data(addr, command)
    }
    fn read_block_data(&mut self, addr: u8, command: u8) -> Result<Vec<u8>> {
        self.ops.push(I2cOp::ReadBlockData { addr, command });
        self.inner.read_block_data(addr, command)
    }
    fn write_byte(&mut self, addr: u8, value: u8) -> Result<()> {
        self.ops.push(I2cOp::WriteByte { addr, value });
        self.inner.write_byte(addr, value)
    }
    fn write_byte_data(&mut self, addr: u8, command: u8, value: u8) -> Result<()> {
        self.ops.push(I2cOp::WriteByteData {
            addr,
            command,
            value,
        });
        self.inner.write_byte_data(addr, command, value)
    }
    fn write_word_data(&mut self, addr: u8, command: u8, value: u16) -> Result<()> {
        self.ops.push(I2cOp::WriteWordData {
            addr,
            command,
            value,
        });
        self.inner.write_word_data(addr, command, value)
    }
    fn write_block_data(&mut self, addr: u8, command: u8, data: &[u8]) -> Result<()> {
        self.ops.push(I2cOp::WriteBlockData {
            addr,
            command,
            data: data.to_vec(),
        });
        self.inner.write_block_data(addr, command, data)
    }
    fn i2c_write(&mut self, addr: u8, data: &[u8]) -> Result<()> {
        self.ops.push(I2cOp::I2cWrite {
            addr,
            data: data.to_vec(),
        });
        self.inner.i2c_write(addr, data)
    }
    fn i2c_read(&mut self, addr: u8, buf: &mut [u8]) -> Result<()> {
        self.ops.push(I2cOp::I2cRead {
            addr,
            len: buf.len(),
        });
        self.inner.i2c_read(addr, buf)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i2c::FakeI2c;

    #[test]
    fn claim_is_a_pure_table_lookup() {
        let nitro = PciIds {
            vendor: 0x1002,
            device: 0x7550,
            subsystem_vendor: 0x1da2,
            subsystem_device: 0xe489,
        };
        let (d, m) = claim(&nitro).expect("RX 9070 XT Nitro+ is in the Sapphire table");
        assert_eq!(d.name, "sapphire_nitro_glow");
        assert_eq!(m.address, 0x28);
        // Another board partner's card with no documented controller.
        let other = PciIds {
            subsystem_vendor: 0x1043,
            ..nitro
        };
        assert!(claim(&other).is_none());
        // Gigabyte Radeon cards of this generation go to `gigabyte_gpu`.
        let gigabyte = PciIds {
            subsystem_vendor: 0x1458,
            ..nitro
        };
        assert_eq!(claim(&gigabyte).unwrap().0.name, "gigabyte_gpu");
    }

    #[test]
    fn every_driver_is_experimental_and_names_its_addresses() {
        for d in DRIVERS {
            assert_eq!(d.stability, Stability::Experimental, "{}", d.name);
            assert!(!d.addresses.is_empty());
            for a in d.addresses {
                crate::i2c::check_addr(*a).unwrap();
            }
        }
    }

    /// The whole detection path a backend runs (claim, read-only identification, open) sends
    /// one read and no write.
    #[test]
    fn detection_sends_zero_writes() {
        let pci = PciIds {
            vendor: 0x1002,
            device: 0x73bf,
            subsystem_vendor: 0x1da2,
            subsystem_device: 0xe438,
        };
        let (driver, card) = claim(&pci).unwrap();
        let mut bus = FakeI2c::new().with_registers(card.address, [(0x10, 0x00)]);
        (driver.identify)(&mut ReadOnly(&mut bus), &card).unwrap();
        let lighting = (driver.open)(Box::new(bus), &card).unwrap();
        assert_eq!(lighting.layout().zones.len(), 1);
        let mut bus = FakeI2c::new().with_registers(card.address, []);
        (driver.identify)(&mut ReadOnly(&mut bus), &card).unwrap();
        assert_eq!(bus.ops().len(), 1);
        assert!(bus.writes().is_empty());
    }

    #[test]
    fn recorder_forwards_and_records() {
        let mut bus = FakeI2c::new().with_registers(0x28, [(0x10, 0x06)]);
        let mut rec = Recorder::new(&mut bus);
        assert_eq!(rec.read_byte_data(0x28, 0x10).unwrap(), 0x06);
        assert_eq!(
            rec.ops(),
            &[I2cOp::ReadByteData {
                addr: 0x28,
                command: 0x10
            }]
        );
    }
}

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
pub fn parse_subsystem(text: &str) -> lightsmith_core::Result<(u16, u16)> {
    let bad = || {
        lightsmith_core::Error::invalid_params(format!("'{text}' is not a PCI subsystem id"))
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
mod pci_tests {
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
