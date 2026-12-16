// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
// Ported from OpenRGB: Controllers/GigabyteRGBFusion2BlackwellGPUController/GigabyteRGBFusion2BlackwellGPUController.cpp @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Ported from OpenRGB: Controllers/GigabyteRGBFusion2BlackwellGPUController/GigabyteRGBFusion2BlackwellGPUController.h @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Ported from OpenRGB: Controllers/GigabyteRGBFusion2BlackwellGPUController/RGBController_GigabyteRGBFusion2BlackwellGPU.cpp @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Ported from OpenRGB: Controllers/GigabyteRGBFusion2BlackwellGPUController/GigabyteRGBFusion2BlackwellGPUControllerDetect.cpp @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Upstream: part of the OpenRGB project (no individual author line in these files).
//! The card table and PCI matching (no bus access).

use super::PciIdentity;
use super::*;

/// One row of the card table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KnownCard {
    pub vendor: u16,
    pub device: u16,
    /// Subsystem device id (the subsystem vendor is always [`GIGABYTE_VENDOR`]).
    pub subsystem: u16,
    pub name: &'static str,
    pub layout: Layout,
}

const fn card(
    vendor: u16,
    device: u16,
    subsystem: u16,
    name: &'static str,
    layout: Layout,
) -> KnownCard {
    KnownCard {
        vendor,
        device,
        subsystem,
        name,
        layout,
    }
}

const NVIDIA: u16 = 0x10de;
const AMD: u16 = 0x1002;

/// Cards with a published layout (OpenRGB Blackwell detector; ids from its `pci_ids.h`).
pub static CARDS: &[KnownCard] = &[
    card(
        NVIDIA,
        0x2d04,
        0x4191,
        "GeForce RTX 5060 Ti Gaming OC 16G",
        Layout::Single,
    ),
    card(
        NVIDIA,
        0x2d04,
        0x4192,
        "GeForce RTX 5060 Ti Aero OC 16G",
        Layout::Single,
    ),
    card(
        NVIDIA,
        0x2f04,
        0x4184,
        "GeForce RTX 5070 Aero OC 12G",
        Layout::Single,
    ),
    card(
        NVIDIA,
        0x2f04,
        0x417d,
        "GeForce RTX 5070 Eagle OC 12G",
        Layout::Single,
    ),
    card(
        NVIDIA,
        0x2f04,
        0x4185,
        "GeForce RTX 5070 Eagle OC ICE 12G",
        Layout::Single,
    ),
    card(
        NVIDIA,
        0x2f04,
        0x4174,
        "GeForce RTX 5070 Gaming OC 12G",
        Layout::Gaming,
    ),
    card(
        NVIDIA,
        0x2c05,
        0x4180,
        "GeForce RTX 5070 Ti Eagle OC 16G",
        Layout::Single,
    ),
    card(
        NVIDIA,
        0x2c05,
        0x4182,
        "GeForce RTX 5070 Ti Eagle OC ICE 16G",
        Layout::Single,
    ),
    card(
        NVIDIA,
        0x2c05,
        0x417f,
        "GeForce RTX 5070 Ti Aero OC 16G",
        Layout::Single,
    ),
    card(
        NVIDIA,
        0x2c05,
        0x4181,
        "GeForce RTX 5070 Ti Gaming OC 16G",
        Layout::Gaming,
    ),
    card(
        NVIDIA,
        0x2c02,
        0x4179,
        "GeForce RTX 5080 Aero OC 16G",
        Layout::Single,
    ),
    card(
        NVIDIA,
        0x2c02,
        0x4176,
        "GeForce RTX 5080 Gaming OC 16G",
        Layout::Gaming,
    ),
    card(
        NVIDIA,
        0x2c02,
        0x4178,
        "AORUS GeForce RTX 5080 MASTER 16G",
        Layout::AorusMaster5080,
    ),
    card(
        NVIDIA,
        0x2c02,
        0x418c,
        "AORUS GeForce RTX 5080 MASTER ICE 16G",
        Layout::AorusMaster5080,
    ),
    card(
        NVIDIA,
        0x2c02,
        0x418a,
        "AORUS GeForce RTX 5080 XTREME WATERFORCE 16G",
        Layout::AorusWaterforce,
    ),
    card(
        NVIDIA,
        0x2c02,
        0x418b,
        "GeForce RTX 5080 XTREME WATERFORCE 16G",
        Layout::Waterforce,
    ),
    card(
        NVIDIA,
        0x2b85,
        0x416f,
        "GeForce RTX 5090 Gaming OC 32G",
        Layout::Gaming,
    ),
    card(
        NVIDIA,
        0x2b85,
        0x4171,
        "GeForce RTX 5090 XTREME WATERFORCE 32G",
        Layout::Gaming,
    ),
    card(
        NVIDIA,
        0x2b85,
        0x4172,
        "GeForce RTX 5090 XTREME WATERFORCE WB 32G",
        Layout::Waterforce,
    ),
    card(
        NVIDIA,
        0x2b85,
        0x416e,
        "AORUS GeForce RTX 5090 MASTER 32G",
        Layout::Gaming,
    ),
    card(
        NVIDIA,
        0x2b85,
        0x4199,
        "AORUS GeForce RTX 5090 MASTER ICE 32G",
        Layout::Gaming,
    ),
    card(
        NVIDIA,
        0x2b8c,
        0x41ca,
        "AORUS GeForce RTX 5090 D V2 MASTER ICE 24G",
        Layout::AorusMaster5090DV2Ice,
    ),
    card(
        AMD,
        0x7590,
        0x2430,
        "Radeon RX 9060 GAMING OC 8G",
        Layout::Gaming,
    ),
    card(
        AMD,
        0x7590,
        0x2434,
        "Radeon RX 9060 XT GAMING 16G",
        Layout::Gaming,
    ),
    card(
        AMD,
        0x7590,
        0x2429,
        "Radeon RX 9060 XT GAMING OC 16G",
        Layout::Gaming,
    ),
    card(
        AMD,
        0x7590,
        0x2438,
        "Radeon RX 9060 XT GAMING OC ICE 16G",
        Layout::Gaming,
    ),
    card(
        AMD,
        0x7550,
        0x242e,
        "Radeon RX 9070 GRE GAMING OC 12G",
        Layout::Gaming,
    ),
    card(
        AMD,
        0x7550,
        0x2426,
        "AORUS Radeon RX 9070 XT Elite 16G",
        Layout::Gaming,
    ),
    card(
        AMD,
        0x7550,
        0x2424,
        "Radeon RX 9070 XT GAMING OC 16G",
        Layout::Gaming,
    ),
    card(
        AMD,
        0x7550,
        0x2437,
        "Radeon RX 9070 XT GAMING OC ICE 16G",
        Layout::Gaming,
    ),
    card(
        AMD,
        0x7550,
        0x2431,
        "Radeon RX 9070 XT GAMING 16G",
        Layout::Gaming,
    ),
    card(
        AMD,
        0x7550,
        0x2425,
        "Radeon RX 9070 GAMING OC 16G",
        Layout::Gaming,
    ),
];

/// GPUs of the generation this protocol belongs to (RTX 5060 to 5090 D V2; Navi 44 and 48).
/// A Gigabyte board with one of these ids but no table row gets [`Layout::AllZones`].
pub(super) const GENERATION: &[(u16, u16)] = &[
    (NVIDIA, 0x2b85),
    (NVIDIA, 0x2b87),
    (NVIDIA, 0x2b8c),
    (NVIDIA, 0x2c02),
    (NVIDIA, 0x2c05),
    (NVIDIA, 0x2d04),
    (NVIDIA, 0x2d05),
    (NVIDIA, 0x2f04),
    (AMD, 0x7550),
    (AMD, 0x7590),
];

/// Boards of that generation listed only by the legacy RGB Fusion 2 GPU detector (other I2C
/// address, other protocol): never claimed without an explicit layout in config.toml.
const LEGACY_ONLY: &[(u16, u16, u16)] = &[(NVIDIA, 0x2b87, 0x4188)];

/// Where a card's layout came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayoutSource {
    /// The published card table.
    Table,
    /// `[gigabyte_gpu.layout]` in config.toml.
    Config,
    /// Not in the table: the conservative default.
    UnknownCard,
}

/// A card this driver claims.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CardMatch {
    pub pci: PciIdentity,
    /// Model name from the table.
    pub name: Option<&'static str>,
    pub layout: Layout,
    pub source: LayoutSource,
}

/// Gigabyte cards known to have no RGB lighting at all (`(device, subsystem)`): never claimed,
/// never hinted. Overrides in `[gigabyte_gpu.layout]` still win.
const NO_LIGHTING: &[(u16, u16)] = &[
    // GeForce RTX 5070 Ti WINDFORCE SFF OC 16G (owner's card, confirmed 2026-12-13).
    (0x2c05, 0x4183),
];

/// Whether `gigabyte_gpu` claims the card, from its PCI identity alone (no bus access). Order:
/// a Gigabyte subsystem vendor is required; a config entry wins (`none` drops the card); then
/// the card table; then any other board of this GPU generation gets [`Layout::AllZones`].
pub fn match_card(pci: PciIdentity, overrides: &LayoutOverrides) -> Option<CardMatch> {
    if pci.subsystem_vendor != GIGABYTE_VENDOR {
        return None;
    }
    let no_lighting = pci.vendor == 0x10de
        && NO_LIGHTING.contains(&(pci.device, pci.subsystem_device))
        && !overrides.contains_key(&(pci.subsystem_vendor, pci.subsystem_device));
    if no_lighting {
        return None;
    }
    let row = CARDS.iter().find(|c| {
        c.vendor == pci.vendor && c.device == pci.device && c.subsystem == pci.subsystem_device
    });
    let name = row.map(|c| c.name);
    match overrides.get(&(pci.subsystem_vendor, pci.subsystem_device)) {
        Some(LayoutChoice::Disabled) => return None,
        Some(&LayoutChoice::Layout(layout)) => {
            return Some(CardMatch {
                pci,
                name,
                layout,
                source: LayoutSource::Config,
            });
        }
        None => {}
    }
    if let Some(c) = row {
        return Some(CardMatch {
            pci,
            name,
            layout: c.layout,
            source: LayoutSource::Table,
        });
    }
    let generation = GENERATION.contains(&(pci.vendor, pci.device));
    let legacy = LEGACY_ONLY.contains(&(pci.vendor, pci.device, pci.subsystem_device));
    (generation && !legacy).then_some(CardMatch {
        pci,
        name: None,
        layout: Layout::AllZones,
        source: LayoutSource::UnknownCard,
    })
}
