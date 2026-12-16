// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
// Ported from OpenRGB: Controllers/GigabyteRGBFusion2BlackwellGPUController/GigabyteRGBFusion2BlackwellGPUController.cpp @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Ported from OpenRGB: Controllers/GigabyteRGBFusion2BlackwellGPUController/GigabyteRGBFusion2BlackwellGPUController.h @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Ported from OpenRGB: Controllers/GigabyteRGBFusion2BlackwellGPUController/RGBController_GigabyteRGBFusion2BlackwellGPU.cpp @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Ported from OpenRGB: Controllers/GigabyteRGBFusion2BlackwellGPUController/GigabyteRGBFusion2BlackwellGPUControllerDetect.cpp @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Upstream: part of the OpenRGB project (no individual author line in these files).
//! Zone layouts: how a card's six hardware zones appear in Orlum.

use std::collections::BTreeMap;

/// One Orlum zone of a layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct ZoneDef {
    pub(super) name: &'static str,
    pub(super) leds: usize,
}

/// A [`ZoneDef`] literal (a macro so the layout tables are promoted to statics).
macro_rules! z {
    ($name:expr, $leds:expr) => {
        ZoneDef {
            name: $name,
            leds: $leds,
        }
    };
}

/// How a card's hardware zones (0-5) appear in Orlum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Layout {
    /// Unknown card of this generation: one zone, mirrored to hardware zones 0-5.
    AllZones,
    /// Eagle / Aero cards: one "Side" zone (hardware zone 0).
    Single,
    /// Gaming OC cards: three fans and the side (hardware zones 0-3; 4 and 5 repeat the side).
    Gaming,
    /// XTREME WATERFORCE: waterblock and backplate (hardware zone 2 repeats the backplate).
    Waterforce,
    /// AORUS XTREME WATERFORCE: hardware zones 1-4 (zone 0 does not exist).
    AorusWaterforce,
    /// AORUS RTX 5080 MASTER: three 8-LED fans, side logo, top logo (zone 5 repeats the top).
    AorusMaster5080,
    /// AORUS RTX 5090 D V2 MASTER ICE: three fans, backplate, side logo. Has no direct
    /// register: frames are written as static colour on the rate-limited mode register.
    AorusMaster5090DV2Ice,
}

impl Layout {
    /// Every layout, in config-name order.
    pub const ALL: [Self; 7] = [
        Self::AllZones,
        Self::Single,
        Self::Gaming,
        Self::Waterforce,
        Self::AorusWaterforce,
        Self::AorusMaster5080,
        Self::AorusMaster5090DV2Ice,
    ];

    /// Name used in `[gigabyte_gpu.layout]`.
    pub const fn name(self) -> &'static str {
        match self {
            Self::AllZones => "all_zones",
            Self::Single => "single",
            Self::Gaming => "gaming",
            Self::Waterforce => "waterforce",
            Self::AorusWaterforce => "aorus_waterforce",
            Self::AorusMaster5080 => "aorus_master_5080",
            Self::AorusMaster5090DV2Ice => "aorus_master_5090d_v2_ice",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|l| l.name() == name)
    }

    pub(super) fn zones(self) -> &'static [ZoneDef] {
        match self {
            Self::AllZones => &[z!("All zones", 1)],
            Self::Single => &[z!("Side", 1)],
            Self::Gaming => &[
                z!("Right fan", 1),
                z!("Left fan", 1),
                z!("Center fan", 1),
                z!("Side", 1),
            ],
            Self::Waterforce => &[z!("Waterblock", 1), z!("Backplate", 1)],
            Self::AorusWaterforce => &[
                z!("Bottom logo", 1),
                z!("Radiator fans", 1),
                z!("Top logo", 1),
                z!("Side logo", 1),
            ],
            Self::AorusMaster5080 => &[
                z!("Right fan", 8),
                z!("Left fan", 8),
                z!("Middle fan", 8),
                z!("Side logo", 1),
                z!("Top logo", 1),
            ],
            Self::AorusMaster5090DV2Ice => &[
                z!("Right fan", 1),
                z!("Left fan", 1),
                z!("Middle fan", 1),
                z!("Backplate", 1),
                z!("Side logo", 1),
            ],
        }
    }

    /// The packets of one update, in order: `(hardware zone, Orlum zone index)`. The
    /// counts replicate the vendor software, which writes more packets than some cards have
    /// zones; extra packets repeat the last zone's colour.
    pub(super) fn packets(self) -> &'static [(u8, usize)] {
        match self {
            Self::AllZones => &[(0, 0), (1, 0), (2, 0), (3, 0), (4, 0), (5, 0)],
            Self::Single => &[(0, 0)],
            Self::Gaming => &[(0, 0), (1, 1), (2, 2), (3, 3), (4, 3), (5, 3)],
            Self::Waterforce => &[(0, 0), (1, 1), (2, 1)],
            Self::AorusWaterforce => &[(1, 0), (2, 1), (3, 2), (4, 3)],
            Self::AorusMaster5080 | Self::AorusMaster5090DV2Ice => {
                &[(0, 0), (1, 1), (2, 2), (3, 3), (4, 4), (5, 4)]
            }
        }
    }

    /// Offset of the first per-LED colour triple in a zone packet.
    pub(super) const fn colour_offset(self) -> usize {
        match self {
            Self::AorusMaster5080 | Self::AorusMaster5090DV2Ice => 11,
            _ => 12,
        }
    }

    /// Frames go to the mode register as static colour (no direct register on this card).
    pub(super) const fn frames_on_mode_register(self) -> bool {
        matches!(self, Self::AorusMaster5090DV2Ice)
    }

    /// The wave effect is offered (not on single-zone cards, nor on unknown cards).
    pub(super) const fn has_wave(self) -> bool {
        !matches!(self, Self::AllZones | Self::Single)
    }
}

/// A layout chosen in config.toml, or `none` to keep the driver off for that card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayoutChoice {
    Layout(Layout),
    Disabled,
}

impl LayoutChoice {
    /// Parse a `[gigabyte_gpu.layout]` value: a [`Layout::name`] or `none`.
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "none" => Some(Self::Disabled),
            other => Layout::from_name(other).map(Self::Layout),
        }
    }

    /// Every accepted value, for hints.
    pub fn names() -> String {
        let mut names: Vec<&str> = Layout::ALL.iter().map(|l| l.name()).collect();
        names.push("none");
        names.join(", ")
    }
}

/// `[gigabyte_gpu.layout]`: PCI subsystem `(vendor, device)` to layout.
pub type LayoutOverrides = BTreeMap<(u16, u16), LayoutChoice>;
