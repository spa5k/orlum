// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! Registry entry that attaches the `gigabyte_gpu` protocol ([`super::gigabyte`]) to Gigabyte
//! Radeon cards, whose I2C bus is reached through ADLX. The protocol code is shared with the
//! NVAPI path; only the card lookup differs (AMD rows of the same table).
//!
//! Unlike the other registry drivers, `open` sends the published handshake (`10 01`, then a
//! 4-byte read) before it returns. It runs only when `[drivers]` allows `gigabyte_gpu`, and
//! only after `identify` (one plain read) was acknowledged.

use lightsmith_core::{Error, ModeSettings, Result, Rgb};

use super::gigabyte::{self, Controller, Layout, LayoutOverrides, LayoutSource};
use super::{CardMatch, GpuI2cDriver, GpuLighting, LightingLayout, PciIdentity, PciIds};
use crate::Stability;
use crate::i2c::{I2cBus, ReadOnly};

/// The registry entry.
pub static DRIVER: GpuI2cDriver = GpuI2cDriver {
    name: gigabyte::DRIVER,
    stability: Stability::Experimental,
    addresses: &[gigabyte::ADDRESS],
    lookup,
    identify,
    open,
};

fn lookup(pci: &PciIds) -> Option<CardMatch> {
    if pci.vendor != super::PCI_VENDOR_AMD {
        return None;
    }
    let identity = PciIdentity {
        vendor: pci.vendor,
        device: pci.device,
        subsystem_vendor: pci.subsystem_vendor,
        subsystem_device: pci.subsystem_device,
    };
    // `[gigabyte_gpu.layout]` overrides are not applied on this path yet: table rows and the
    // conservative default for unknown cards of the generation only.
    let card = gigabyte::match_card(identity, &LayoutOverrides::new())?;
    let variant = Layout::ALL.iter().position(|l| *l == card.layout)? as u8;
    Some(CardMatch {
        address: gigabyte::ADDRESS,
        board: card.name.unwrap_or("Gigabyte Radeon (RGB Fusion 2)"),
        variant,
    })
}

fn identify(bus: &mut ReadOnly<'_>, _card: &CardMatch) -> Result<()> {
    gigabyte::detect(bus).map(drop)
}

fn open(bus: Box<dyn I2cBus>, card: &CardMatch) -> Result<Box<dyn GpuLighting>> {
    let layout = *Layout::ALL
        .get(usize::from(card.variant))
        .ok_or_else(|| Error::internal("unknown Gigabyte layout variant"))?;
    let controller = Controller::open(
        bus,
        gigabyte::CardMatch {
            // The protocol does not read the PCI ids after matching.
            pci: PciIdentity {
                vendor: super::PCI_VENDOR_AMD,
                device: 0,
                subsystem_vendor: gigabyte::GIGABYTE_VENDOR,
                subsystem_device: 0,
            },
            name: Some(card.board),
            layout,
            source: LayoutSource::Table,
        },
    )?;
    Ok(Box::new(Lighting(controller)))
}

struct Lighting(Controller);

impl GpuLighting for Lighting {
    fn layout(&self) -> LightingLayout {
        let d = self.0.description();
        LightingLayout {
            zones: d.zones.clone(),
            modes: d.modes.clone(),
            caps: d.caps,
            min_frame_interval: d.min_frame_interval,
        }
    }

    fn set_mode(&mut self, index: usize, settings: &ModeSettings) -> Result<()> {
        self.0.set_mode(index, settings)
    }

    fn write_colors(&mut self, colors: &[Rgb]) -> Result<()> {
        self.0.write_frame(colors)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i2c::{FakeI2c, I2cOp};

    fn radeon(subsystem_vendor: u16) -> PciIds {
        // RX 9070 XT (Navi 48).
        PciIds {
            vendor: 0x1002,
            device: 0x7550,
            subsystem_vendor,
            subsystem_device: 0xffff,
        }
    }

    #[test]
    fn only_gigabyte_radeon_cards_are_claimed() {
        assert!(lookup(&radeon(0x1da2)).is_none());
        let nvidia = PciIds {
            vendor: 0x10de,
            ..radeon(0x1458)
        };
        assert!(lookup(&nvidia).is_none());
        for row in gigabyte::CARDS.iter().filter(|c| c.vendor == 0x1002) {
            let m = lookup(&PciIds {
                vendor: row.vendor,
                device: row.device,
                subsystem_vendor: 0x1458,
                subsystem_device: row.subsystem,
            })
            .expect("table row");
            assert_eq!(m.address, 0x75);
            assert_eq!(Layout::ALL[usize::from(m.variant)], row.layout);
        }
    }

    #[test]
    fn identify_is_one_read_and_open_is_the_handshake() {
        let row = gigabyte::CARDS
            .iter()
            .find(|c| c.vendor == 0x1002)
            .expect("an AMD row");
        let card = lookup(&PciIds {
            vendor: row.vendor,
            device: row.device,
            subsystem_vendor: 0x1458,
            subsystem_device: row.subsystem,
        })
        .unwrap();
        let reply: crate::i2c::FakeHandler = Box::new(|op| match op {
            I2cOp::I2cRead { .. } => Some(vec![0x01, 0x02, 0x01, 0x00]),
            _ => Some(Vec::new()),
        });
        let mut bus = FakeI2c::new().with_device(0x75, reply);
        identify(&mut ReadOnly(&mut bus), &card).unwrap();
        assert_eq!(bus.ops(), &[I2cOp::I2cRead { addr: 0x75, len: 4 }]);
        let lighting = open(Box::new(bus), &card).unwrap();
        assert!(!lighting.layout().zones.is_empty());
    }
}
