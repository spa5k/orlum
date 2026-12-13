// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
// Ported from OpenRGB: Controllers/GigabyteRGBFusion2BlackwellGPUController/GigabyteRGBFusion2BlackwellGPUController.cpp @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Ported from OpenRGB: Controllers/GigabyteRGBFusion2BlackwellGPUController/GigabyteRGBFusion2BlackwellGPUController.h @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Ported from OpenRGB: Controllers/GigabyteRGBFusion2BlackwellGPUController/RGBController_GigabyteRGBFusion2BlackwellGPU.cpp @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Ported from OpenRGB: Controllers/GigabyteRGBFusion2BlackwellGPUController/GigabyteRGBFusion2BlackwellGPUControllerDetect.cpp @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Upstream: part of the OpenRGB project (no individual author line in these files).
//! Gigabyte RGB Fusion 2 "Blackwell" graphics-card lighting (RTX 50 / RX 9000), experimental
//! driver `gigabyte_gpu`. Protocol notes: docs/protocols/gigabyte.md §1. **Unverified on
//! hardware.**
//!
//! The controller sits at 7-bit I2C address `0x75` behind the GPU (NVIDIA: GPU port 1). Every
//! packet is one plain 64-byte I2C write whose first byte is the register. Lightsmith sends
//! only these packets, all documented in the note:
//!
//! - handshake `10 01 00…` followed by a 4-byte read, once when the device is opened;
//! - zone packets on register `0x16` (direct colour, mode `0x00`) for frames;
//! - zone packets on register `0x12` (hardware modes) from `set_mode`, at most one every
//!   [`MODE_REGISTER_GAP`] (the firmware accepts about 9 writes a second there).
//!
//! The save-to-flash packet (`13 01 00…`) is never built or sent. Detection
//! ([`detect`]) is one plain 4-byte read through [`ReadOnly`]: no write of any kind.
//!
//! Upstream OpenRGB matches cards by (PCI device, PCI subsystem) and maps each to a zone
//! layout ([`CARDS`]). Cards of the same generation that are not in the table get
//! [`Layout::AllZones`]: one Lightsmith zone
//! whose colour goes to all six hardware zones, as the vendor software writes six zone packets
//! even to cards with fewer zones. `[gigabyte_gpu.layout]` in config.toml overrides the
//! layout of any card by subsystem id ([`LayoutOverrides`]).

use std::collections::BTreeMap;
use std::thread;
use std::time::{Duration, Instant};

use lightsmith_core::{
    Caps, Error, ModeInfo, ModeParams, ModeSettings, OutputFormat, Result, Rgb, Zone,
};

use super::PciIdentity;
use crate::i2c::{I2cBus, ReadOnly};

/// Driver name used with the `[drivers]` gate.
pub const DRIVER: &str = "gigabyte_gpu";
/// 7-bit I2C address of the lighting controller.
pub const ADDRESS: u8 = 0x75;
/// PCI subsystem vendor id of Gigabyte boards.
pub const GIGABYTE_VENDOR: u16 = 0x1458;
/// Every write is one block of this size.
pub const PACKET_LEN: usize = 64;
/// Length of the handshake reply (and of the detection read).
pub const REPLY_LEN: usize = 4;

/// Handshake register.
pub const REG_HANDSHAKE: u8 = 0x10;
/// Hardware-mode register; the firmware limits writes here to about 9 a second.
pub const REG_MODE: u8 = 0x12;
/// Direct ("intelligent") colour register, for fast updates.
pub const REG_COLOR: u8 = 0x16;

/// Minimum spacing between two writes to [`REG_MODE`]: a little above 1/9 s.
pub const MODE_REGISTER_GAP: Duration = Duration::from_millis(120);
/// Frame interval for layouts whose frames go to [`REG_COLOR`].
pub const DIRECT_FRAME_INTERVAL: Duration = Duration::from_millis(100);

const BRIGHTNESS_MAX: u8 = 0x0A;
const SPEED_SLOWEST: u8 = 0x01;
const SPEED_NORMAL: u8 = 0x03;
const SPEED_FASTEST: u8 = 0x06;
/// Most colours one zone packet carries.
const MAX_PACKET_COLORS: usize = 8;

/// One Lightsmith zone of a layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ZoneDef {
    name: &'static str,
    leds: usize,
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

/// How a card's hardware zones (0-5) appear in Lightsmith.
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
    pub const ALL: [Layout; 7] = [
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

    fn zones(self) -> &'static [ZoneDef] {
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

    /// The packets of one update, in order: `(hardware zone, Lightsmith zone index)`. The
    /// counts replicate the vendor software, which writes more packets than some cards have
    /// zones; extra packets repeat the last zone's colour.
    fn packets(self) -> &'static [(u8, usize)] {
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
    const fn colour_offset(self) -> usize {
        match self {
            Self::AorusMaster5080 | Self::AorusMaster5090DV2Ice => 11,
            _ => 12,
        }
    }

    /// Frames go to the mode register as static colour (no direct register on this card).
    const fn frames_on_mode_register(self) -> bool {
        matches!(self, Self::AorusMaster5090DV2Ice)
    }

    /// The wave effect is offered (not on single-zone cards, nor on unknown cards).
    const fn has_wave(self) -> bool {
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
const GENERATION: &[(u16, u16)] = &[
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

/// Whether `gigabyte_gpu` claims the card, from its PCI identity alone (no bus access). Order:
/// a Gigabyte subsystem vendor is required; a config entry wins (`none` drops the card); then
/// the card table; then any other board of this GPU generation gets [`Layout::AllZones`].
/// Gigabyte cards known to have no RGB lighting at all (`(device, subsystem)`): never claimed,
/// never hinted. Overrides in `[gigabyte_gpu.layout]` still win.
const NO_LIGHTING: &[(u16, u16)] = &[
    // GeForce RTX 5070 Ti WINDFORCE SFF OC 16G (owner's card, confirmed 2026-12-13).
    (0x2c05, 0x4183),
];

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

/// Detection: one plain 4-byte read at [`ADDRESS`] through [`ReadOnly`], to see that something
/// acknowledges. Never writes. Returns the bytes read (their content is not interpreted).
pub fn detect(bus: &mut dyn I2cBus) -> Result<[u8; REPLY_LEN]> {
    let mut ro = ReadOnly(bus);
    let mut buf = [0u8; REPLY_LEN];
    ro.i2c_read(ADDRESS, &mut buf)?;
    Ok(buf)
}

/// The handshake packet: `10 01` followed by 62 zero bytes.
pub fn handshake_packet() -> [u8; PACKET_LEN] {
    let mut p = [0u8; PACKET_LEN];
    p[0] = REG_HANDSHAKE;
    p[1] = 0x01;
    p
}

/// Whether a handshake reply is one the protocol documents: `01 01 01 xx` (NVIDIA) or
/// `01 02 01 xx` (AMD).
pub fn reply_ok(reply: &[u8; REPLY_LEN]) -> bool {
    reply[0] == 0x01 && matches!(reply[1], 0x01 | 0x02) && reply[2] == 0x01
}

/// Hex bytes separated by spaces.
pub fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Error reason of a handshake reply that does not match.
pub const REASON_HANDSHAKE_REJECTED: &str = "handshake_rejected";

/// The handshake: one 64-byte write of [`handshake_packet`], then a 4-byte read, checked with
/// [`reply_ok`]. Sent only when the device is opened with the driver enabled. Changes no
/// lighting.
pub fn handshake(bus: &mut dyn I2cBus) -> Result<[u8; REPLY_LEN]> {
    bus.i2c_write(ADDRESS, &handshake_packet())?;
    let mut reply = [0u8; REPLY_LEN];
    bus.i2c_read(ADDRESS, &mut reply)?;
    if !reply_ok(&reply) {
        return Err(Error::device_io(format!(
            "the lighting controller at 0x{ADDRESS:02x} gave an unexpected handshake reply ({}); expected 01 01 01 xx or 01 02 01 xx",
            hex(&reply)
        ))
        .with_reason(REASON_HANDSHAKE_REJECTED));
    }
    Ok(reply)
}

/// One zone packet: `[register, 01, mode, speed, brightness, R, G, B, 00, zone, count,
/// RGB × count…]`, zero padded to 64 bytes. `leds` are the zone's colours: when they are all
/// equal (or there is one) the count is 0 and only bytes 5-7 carry the colour; otherwise the
/// count is the number of LEDs (at most 8) and the triples start at `colour_offset`.
fn zone_packet(
    register: u8,
    mode: u8,
    speed: u8,
    brightness: u8,
    zone: u8,
    leds: &[Rgb],
    colour_offset: usize,
) -> Result<[u8; PACKET_LEN]> {
    let first = leds.first().copied().unwrap_or(Rgb::BLACK);
    let mut p = [0u8; PACKET_LEN];
    p[0] = register;
    p[1] = 0x01;
    p[2] = mode;
    p[3] = speed;
    p[4] = brightness;
    p[5] = first.r;
    p[6] = first.g;
    p[7] = first.b;
    p[9] = zone;
    if leds.iter().any(|&c| c != first) {
        if leds.len() > MAX_PACKET_COLORS {
            return Err(Error::internal(format!(
                "a zone packet carries at most {MAX_PACKET_COLORS} colours, got {}",
                leds.len()
            )));
        }
        p[10] = leds.len() as u8;
        for (i, c) in leds.iter().enumerate() {
            let at = colour_offset + 3 * i;
            p[at..at + 3].copy_from_slice(&[c.r, c.g, c.b]);
        }
    }
    Ok(p)
}

/// Hardware effects Lightsmith offers, with their wire mode values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Effect {
    Direct,
    Static,
    Breathing,
    Flashing,
    DoubleFlashing,
    SpectrumCycle,
    Wave,
}

impl Effect {
    const fn wire(self) -> u8 {
        match self {
            Self::Direct => 0x00,
            Self::Static => 0x01,
            Self::Breathing => 0x02,
            Self::Flashing => 0x03,
            Self::DoubleFlashing => 0x04,
            Self::SpectrumCycle => 0x05,
            Self::Wave => 0x06,
        }
    }

    const fn name(self) -> &'static str {
        match self {
            Self::Direct => "Direct",
            Self::Static => "Static",
            Self::Breathing => "Breathing",
            Self::Flashing => "Flashing",
            Self::DoubleFlashing => "Double flashing",
            Self::SpectrumCycle => "Spectrum cycle",
            Self::Wave => "Wave",
        }
    }

    fn params(self) -> ModeParams {
        let speed = Some(u32::from(SPEED_SLOWEST)..=u32::from(SPEED_FASTEST));
        let brightness = Some(1..=u32::from(BRIGHTNESS_MAX));
        let (speed, brightness, colors) = match self {
            Self::Direct => (None, None, 0..=0),
            Self::Static => (None, brightness, 1..=1),
            // The firmware runs breathing at full brightness (upstream forces 0x0A).
            Self::Breathing => (speed, None, 1..=1),
            Self::Flashing | Self::DoubleFlashing => (speed, brightness, 1..=1),
            Self::SpectrumCycle | Self::Wave => (speed, brightness, 0..=0),
        };
        ModeParams {
            speed,
            brightness,
            colors,
            directions: Vec::new(),
        }
    }
}

/// Zones, modes and caps a layout publishes.
#[derive(Debug, Clone)]
pub struct Description {
    pub zones: Vec<Zone>,
    pub modes: Vec<ModeInfo>,
    pub caps: Caps,
    pub min_frame_interval: Duration,
}

fn effects(layout: Layout) -> Vec<Effect> {
    let mut e = vec![
        Effect::Direct,
        Effect::Static,
        Effect::Breathing,
        Effect::Flashing,
        Effect::DoubleFlashing,
        Effect::SpectrumCycle,
    ];
    if layout.has_wave() {
        e.push(Effect::Wave);
    }
    e
}

/// Describe a layout (no bus access).
pub fn describe(layout: Layout) -> Result<Description> {
    let zones = layout
        .zones()
        .iter()
        .map(|d| {
            if d.leds == 1 {
                Zone::single(d.name)
            } else {
                Zone::linear(d.name, d.leds, None)
            }
        })
        .collect::<Result<Vec<_>>>()?;
    let modes = effects(layout)
        .into_iter()
        .map(|e| ModeInfo::new(e.name(), e.params()))
        .collect();
    let mut caps = Caps::default();
    caps.direct = true;
    caps.per_led = true;
    caps.hardware_modes = true;
    caps.output_format = OutputFormat::Rgb;
    let min_frame_interval = if layout.frames_on_mode_register() {
        // Every frame is paced on the mode register.
        MODE_REGISTER_GAP * layout.packets().len() as u32
    } else {
        DIRECT_FRAME_INTERVAL
    };
    Ok(Description {
        zones,
        modes,
        caps,
        min_frame_interval,
    })
}

/// An opened controller: handshake done, nothing else sent yet.
pub struct Controller {
    bus: Box<dyn I2cBus>,
    card: CardMatch,
    description: Description,
    effects: Vec<Effect>,
    /// First LED index of each Lightsmith zone in a frame.
    offsets: Vec<usize>,
    reply: [u8; REPLY_LEN],
    last_mode_write: Option<Instant>,
    mode_gap: Duration,
}

impl Controller {
    /// Open the controller on `bus` for `card`: runs [`handshake`]. Callers run [`detect`]
    /// first. A wrong reply is an error and nothing further is sent.
    pub fn open(mut bus: Box<dyn I2cBus>, card: CardMatch) -> Result<Self> {
        let description = describe(card.layout)?;
        let reply = handshake(bus.as_mut())?;
        let mut offsets = Vec::new();
        let mut next = 0;
        for d in card.layout.zones() {
            offsets.push(next);
            next += d.leds;
        }
        Ok(Self {
            bus,
            card,
            description,
            effects: effects(card.layout),
            offsets,
            reply,
            last_mode_write: None,
            mode_gap: MODE_REGISTER_GAP,
        })
    }

    pub fn card(&self) -> &CardMatch {
        &self.card
    }

    pub fn description(&self) -> &Description {
        &self.description
    }

    /// The handshake reply received at open.
    pub fn handshake_reply(&self) -> [u8; REPLY_LEN] {
        self.reply
    }

    /// Label of the underlying bus.
    pub fn bus_label(&self) -> String {
        self.bus.label()
    }

    fn led_count(&self) -> usize {
        self.card.layout.zones().iter().map(|d| d.leds).sum()
    }

    /// Write one packet; packets for the mode register are spaced by the firmware limit.
    fn send(&mut self, packet: &[u8; PACKET_LEN]) -> Result<()> {
        if packet[0] == REG_MODE {
            if let Some(last) = self.last_mode_write {
                let due = last + self.mode_gap;
                let now = Instant::now();
                if due > now {
                    thread::sleep(due - now);
                }
            }
            self.last_mode_write = Some(Instant::now());
        }
        self.bus.i2c_write(ADDRESS, packet)
    }

    /// Switch to mode `index`. "Direct" sends nothing (the next frame does); every other mode
    /// writes one mode-register packet per hardware zone of the layout, paced.
    pub fn set_mode(&mut self, index: usize, settings: &ModeSettings) -> Result<()> {
        let (Some(info), Some(&effect)) =
            (self.description.modes.get(index), self.effects.get(index))
        else {
            return Err(Error::not_found(format!("mode index {index} not found")));
        };
        info.params.validate(settings)?;
        if effect == Effect::Direct {
            return Ok(());
        }
        let speed = match effect {
            Effect::Static => 0x00,
            _ => settings.speed.map_or(SPEED_NORMAL, |s| s as u8),
        };
        let brightness = match effect {
            Effect::Breathing => BRIGHTNESS_MAX,
            _ => settings.brightness.map_or(BRIGHTNESS_MAX, |b| b as u8),
        };
        let colour = settings.colors.first().copied().unwrap_or(Rgb::BLACK);
        let offset = self.card.layout.colour_offset();
        for &(hw, _) in self.card.layout.packets() {
            let p = zone_packet(
                REG_MODE,
                effect.wire(),
                speed,
                brightness,
                hw,
                &[colour],
                offset,
            )?;
            self.send(&p)?;
        }
        Ok(())
    }

    /// Write one frame (one colour per LED, zones in order): one direct-colour packet per
    /// hardware zone of the layout, at full device brightness (Lightsmith applies brightness
    /// to the colours). Black is "off".
    pub fn write_frame(&mut self, colors: &[Rgb]) -> Result<()> {
        if colors.len() != self.led_count() {
            return Err(Error::invalid_params(format!(
                "expected {} colours, got {}",
                self.led_count(),
                colors.len()
            )));
        }
        let layout = self.card.layout;
        let (register, mode) = if layout.frames_on_mode_register() {
            (REG_MODE, Effect::Static.wire())
        } else {
            (REG_COLOR, Effect::Direct.wire())
        };
        for &(hw, ui) in layout.packets() {
            let start = self.offsets[ui];
            let leds = &colors[start..start + layout.zones()[ui].leds];
            let p = zone_packet(
                register,
                mode,
                0x00,
                BRIGHTNESS_MAX,
                hw,
                leds,
                layout.colour_offset(),
            )?;
            self.send(&p)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i2c::{FakeI2c, I2cOp, REASON_READ_ONLY_BUS};

    fn fake(reply: [u8; 4]) -> FakeI2c {
        FakeI2c::new().with_device(
            ADDRESS,
            Box::new(move |op| match op {
                I2cOp::I2cRead { len, .. } => Some(reply[..*len].to_vec()),
                I2cOp::I2cWrite { .. } => Some(Vec::new()),
                _ => None,
            }),
        )
    }

    /// A bus shared with the test, so the controller can own a boxed handle.
    #[derive(Clone)]
    struct Shared(std::sync::Arc<std::sync::Mutex<FakeI2c>>);

    impl I2cBus for Shared {
        fn label(&self) -> String {
            "shared fake".to_owned()
        }
        fn i2c_write(&mut self, addr: u8, data: &[u8]) -> Result<()> {
            self.0.lock().unwrap().i2c_write(addr, data)
        }
        fn i2c_read(&mut self, addr: u8, buf: &mut [u8]) -> Result<()> {
            self.0.lock().unwrap().i2c_read(addr, buf)
        }
    }

    impl Shared {
        fn new(reply: [u8; 4]) -> Self {
            Self(std::sync::Arc::new(std::sync::Mutex::new(fake(reply))))
        }
        fn take(&self) -> Vec<I2cOp> {
            self.0.lock().unwrap().take_ops()
        }
    }

    fn writes(ops: &[I2cOp]) -> Vec<Vec<u8>> {
        ops.iter()
            .filter_map(|o| match o {
                I2cOp::I2cWrite { addr, data } => {
                    assert_eq!(*addr, ADDRESS);
                    Some(data.clone())
                }
                _ => None,
            })
            .collect()
    }

    /// A 64-byte packet from its leading bytes.
    fn pkt(head: &[u8]) -> Vec<u8> {
        let mut p = head.to_vec();
        p.resize(PACKET_LEN, 0);
        p
    }

    fn pci(vendor: u16, device: u16, svid: u16, ssid: u16) -> PciIdentity {
        PciIdentity {
            vendor,
            device,
            subsystem_vendor: svid,
            subsystem_device: ssid,
        }
    }

    const OWNER: PciIdentity = PciIdentity::from_words(0x2c05_10de, 0x41fe_1458);

    fn card_with(layout: Layout) -> CardMatch {
        CardMatch {
            pci: OWNER,
            name: None,
            layout,
            source: LayoutSource::Config,
        }
    }

    fn open(layout: Layout) -> (Controller, Shared) {
        let bus = Shared::new([0x01, 0x01, 0x01, 0x00]);
        let mut c = Controller::open(Box::new(bus.clone()), card_with(layout)).expect("open");
        c.mode_gap = Duration::ZERO;
        bus.take();
        (c, bus)
    }

    const RED: Rgb = Rgb {
        r: 0xff,
        g: 0,
        b: 0,
    };
    const C1: Rgb = Rgb {
        r: 0x11,
        g: 0x22,
        b: 0x33,
    };
    const C2: Rgb = Rgb {
        r: 0x44,
        g: 0x55,
        b: 0x66,
    };

    #[test]
    fn detection_sends_zero_writes() {
        let mut bus = fake([0x01, 0x01, 0x01, 0x00]);
        assert_eq!(detect(&mut bus).unwrap(), [1, 1, 1, 0]);
        assert_eq!(
            bus.ops(),
            &[I2cOp::I2cRead {
                addr: ADDRESS,
                len: 4
            }]
        );
        assert!(bus.writes().is_empty());
        // Nothing at 0x75: a no-acknowledge error, still nothing written.
        let mut empty = FakeI2c::new();
        assert!(detect(&mut empty).is_err());
        assert!(empty.writes().is_empty());
        // The read-only view refuses a write before it reaches the bus.
        let mut bus = fake([1, 1, 1, 0]);
        let err = ReadOnly(&mut bus).i2c_write(ADDRESS, &[0x10]).unwrap_err();
        assert_eq!(err.reason(), Some(REASON_READ_ONLY_BUS));
        assert!(bus.ops().is_empty());
    }

    #[test]
    fn handshake_golden_bytes() {
        let bus = Shared::new([0x01, 0x01, 0x01, 0x00]);
        let c = Controller::open(Box::new(bus.clone()), card_with(Layout::Single)).unwrap();
        assert_eq!(c.handshake_reply(), [1, 1, 1, 0]);
        let ops = bus.take();
        assert_eq!(
            ops,
            vec![
                I2cOp::I2cWrite {
                    addr: 0x75,
                    data: pkt(&[0x10, 0x01]),
                },
                I2cOp::I2cRead { addr: 0x75, len: 4 },
            ]
        );
    }

    #[test]
    fn handshake_replies() {
        assert!(reply_ok(&[1, 1, 1, 0])); // RTX 5070 Ti Eagle / Gaming OC
        assert!(reply_ok(&[1, 1, 1, 0x10])); // RTX 5080 AORUS MASTER
        assert!(reply_ok(&[1, 2, 1, 0])); // RX 9070 XT GAMING OC
        for bad in [[0, 1, 1, 0], [1, 3, 1, 0], [1, 1, 0, 0], [0xff; 4], [0; 4]] {
            assert!(!reply_ok(&bad), "{bad:?}");
            let bus = Shared::new(bad);
            let err = Controller::open(Box::new(bus.clone()), card_with(Layout::Gaming))
                .err()
                .expect("rejected");
            assert_eq!(err.reason(), Some(REASON_HANDSHAKE_REJECTED));
            // Only the handshake went out: one write, one read, no zone packet.
            assert_eq!(writes(&bus.take()), vec![pkt(&[0x10, 0x01])]);
        }
    }

    #[test]
    fn direct_frame_per_layout() {
        let d = |zone: u8, c: Rgb| pkt(&[0x16, 0x01, 0x00, 0x00, 0x0a, c.r, c.g, c.b, 0x00, zone]);

        let (mut c, bus) = open(Layout::Single);
        c.write_frame(&[C1]).unwrap();
        assert_eq!(writes(&bus.take()), vec![d(0, C1)]);

        // Unknown card: one zone, mirrored to hardware zones 0-5.
        let (mut c, bus) = open(Layout::AllZones);
        c.write_frame(&[C1]).unwrap();
        assert_eq!(
            writes(&bus.take()),
            (0..6).map(|z| d(z, C1)).collect::<Vec<_>>()
        );

        // Gaming: fans 0-2, side 3; hardware zones 4 and 5 repeat the side.
        let side = Rgb { r: 7, g: 8, b: 9 };
        let (mut c, bus) = open(Layout::Gaming);
        c.write_frame(&[C1, C2, RED, side]).unwrap();
        assert_eq!(
            writes(&bus.take()),
            vec![
                d(0, C1),
                d(1, C2),
                d(2, RED),
                d(3, side),
                d(4, side),
                d(5, side)
            ]
        );

        let (mut c, bus) = open(Layout::Waterforce);
        c.write_frame(&[C1, C2]).unwrap();
        assert_eq!(writes(&bus.take()), vec![d(0, C1), d(1, C2), d(2, C2)]);

        // AORUS Waterforce: hardware zone 0 is skipped.
        let (mut c, bus) = open(Layout::AorusWaterforce);
        c.write_frame(&[C1, C2, RED, side]).unwrap();
        assert_eq!(
            writes(&bus.take()),
            vec![d(1, C1), d(2, C2), d(3, RED), d(4, side)]
        );
    }

    #[test]
    fn aorus_master_5080_per_led_fans() {
        let (mut c, bus) = open(Layout::AorusMaster5080);
        assert_eq!(c.led_count(), 26);
        let mut frame = vec![C1; 8]; // right fan: uniform
        frame.extend([C1, C2, C1, C2, C1, C2, C1, C2]); // left fan: per LED
        frame.extend([RED; 8]); // middle fan
        frame.push(C2); // side logo
        frame.push(RED); // top logo
        c.write_frame(&frame).unwrap();
        let w = writes(&bus.take());
        assert_eq!(w.len(), 6);
        assert_eq!(w[0], pkt(&[0x16, 1, 0, 0, 0x0a, 0x11, 0x22, 0x33, 0, 0, 0]));
        // Eight triples from offset 11 on this layout.
        let mut left = vec![0x16, 1, 0, 0, 0x0a, 0x11, 0x22, 0x33, 0, 1, 8];
        for i in 0..8 {
            let c = if i % 2 == 0 { C1 } else { C2 };
            left.extend([c.r, c.g, c.b]);
        }
        assert_eq!(w[1], pkt(&left));
        assert_eq!(w[2], pkt(&[0x16, 1, 0, 0, 0x0a, 0xff, 0, 0, 0, 2, 0]));
        assert_eq!(w[3], pkt(&[0x16, 1, 0, 0, 0x0a, 0x44, 0x55, 0x66, 0, 3, 0]));
        assert_eq!(w[4], pkt(&[0x16, 1, 0, 0, 0x0a, 0xff, 0, 0, 0, 4, 0]));
        assert_eq!(w[5], pkt(&[0x16, 1, 0, 0, 0x0a, 0xff, 0, 0, 0, 5, 0]));
    }

    #[test]
    fn colour_offset_twelve_on_other_layouts() {
        let p = zone_packet(REG_COLOR, 0, 0, 0x0a, 0, &[C1, C2], 12).unwrap();
        assert_eq!(
            p.to_vec(),
            pkt(&[
                0x16, 1, 0, 0, 0x0a, 0x11, 0x22, 0x33, 0, 0, 2, 0, 0x11, 0x22, 0x33, 0x44, 0x55,
                0x66
            ])
        );
        assert!(
            zone_packet(
                REG_COLOR,
                0,
                0,
                0x0a,
                0,
                &[C1, C2, C1, C2, C1, C2, C1, C2, C1],
                12
            )
            .is_err()
        );
    }

    #[test]
    fn aorus_5090d_frames_go_to_the_mode_register_as_static() {
        let (mut c, bus) = open(Layout::AorusMaster5090DV2Ice);
        c.write_frame(&[C1, C2, RED, C1, C2]).unwrap();
        let w = writes(&bus.take());
        let s = |zone: u8, c: Rgb| pkt(&[0x12, 1, 0x01, 0, 0x0a, c.r, c.g, c.b, 0, zone]);
        assert_eq!(
            w,
            vec![s(0, C1), s(1, C2), s(2, RED), s(3, C1), s(4, C2), s(5, C2)]
        );
        let d = describe(Layout::AorusMaster5090DV2Ice).unwrap();
        assert_eq!(d.min_frame_interval, MODE_REGISTER_GAP * 6);
        assert!(d.min_frame_interval >= Duration::from_millis(6000 / 9));
    }

    #[test]
    fn off_is_a_black_direct_frame() {
        let (mut c, bus) = open(Layout::Gaming);
        c.write_frame(&[Rgb::BLACK; 4]).unwrap();
        let w = writes(&bus.take());
        assert_eq!(w.len(), 6);
        for (zone, p) in w.iter().enumerate() {
            assert_eq!(
                p,
                &pkt(&[0x16, 0x01, 0x00, 0x00, 0x0a, 0, 0, 0, 0, zone as u8])
            );
        }
    }

    #[test]
    fn hardware_modes() {
        let (mut c, bus) = open(Layout::Gaming);
        let names: Vec<&str> = c
            .description()
            .modes
            .iter()
            .map(|m| m.name.as_str())
            .collect();
        assert_eq!(
            names,
            [
                "Direct",
                "Static",
                "Breathing",
                "Flashing",
                "Double flashing",
                "Spectrum cycle",
                "Wave"
            ]
        );
        // Direct sends nothing.
        c.set_mode(0, &ModeSettings::default()).unwrap();
        assert!(bus.take().is_empty());
        // Static: register 0x12, mode 1, speed 0, brightness, colour, one packet per zone.
        let st = ModeSettings {
            brightness: Some(5),
            colors: vec![RED],
            ..ModeSettings::default()
        };
        c.set_mode(1, &st).unwrap();
        let w = writes(&bus.take());
        assert_eq!(w.len(), 6);
        for (zone, p) in w.iter().enumerate() {
            assert_eq!(
                p,
                &pkt(&[0x12, 0x01, 0x01, 0x00, 0x05, 0xff, 0, 0, 0, zone as u8])
            );
        }
        // Breathing: speed from the settings, brightness forced to the maximum.
        let br = ModeSettings {
            speed: Some(6),
            colors: vec![C1],
            ..ModeSettings::default()
        };
        c.set_mode(2, &br).unwrap();
        assert_eq!(
            writes(&bus.take())[0],
            pkt(&[0x12, 0x01, 0x02, 0x06, 0x0a, 0x11, 0x22, 0x33, 0, 0])
        );
        // Spectrum cycle with defaults: normal speed, full brightness, no colour.
        c.set_mode(5, &ModeSettings::default()).unwrap();
        assert_eq!(
            writes(&bus.take())[3],
            pkt(&[0x12, 0x01, 0x05, 0x03, 0x0a, 0, 0, 0, 0, 3])
        );
        // Out-of-range settings are refused before anything is sent.
        let bad = ModeSettings {
            brightness: Some(11),
            colors: vec![RED],
            ..ModeSettings::default()
        };
        assert!(c.set_mode(1, &bad).is_err());
        assert!(c.set_mode(1, &ModeSettings::default()).is_err()); // needs one colour
        assert!(c.set_mode(99, &ModeSettings::default()).is_err());
        assert!(bus.take().is_empty());
        // No wave on single-zone or unknown cards.
        for l in [Layout::Single, Layout::AllZones] {
            assert!(!describe(l).unwrap().modes.iter().any(|m| m.name == "Wave"));
        }
    }

    #[test]
    fn mode_register_writes_are_paced() {
        let bus = Shared::new([0x01, 0x01, 0x01, 0x00]);
        let mut c = Controller::open(Box::new(bus.clone()), card_with(Layout::Waterforce)).unwrap();
        let st = ModeSettings {
            colors: vec![RED],
            ..ModeSettings::default()
        };
        let t0 = Instant::now();
        c.set_mode(1, &st).unwrap(); // three packets on 0x12
        assert!(t0.elapsed() >= MODE_REGISTER_GAP * 2);
        // Direct frames on 0x16 are not paced.
        let t1 = Instant::now();
        c.write_frame(&[C1, C2]).unwrap();
        assert!(t1.elapsed() < MODE_REGISTER_GAP);
        // Never more than 9 writes a second on the mode register.
        assert!(MODE_REGISTER_GAP >= Duration::from_millis(1000 / 9 + 1));
    }

    #[test]
    fn description_per_layout() {
        let leds = |l: Layout| -> Vec<(String, usize)> {
            describe(l)
                .unwrap()
                .zones
                .iter()
                .map(|z| (z.name().to_owned(), z.leds().len()))
                .collect()
        };
        assert_eq!(leds(Layout::AllZones), [("All zones".to_owned(), 1)]);
        assert_eq!(leds(Layout::Single), [("Side".to_owned(), 1)]);
        assert_eq!(leds(Layout::Gaming).len(), 4);
        assert_eq!(
            leds(Layout::AorusMaster5080)[0],
            ("Right fan".to_owned(), 8)
        );
        let d = describe(Layout::Gaming).unwrap();
        assert!(d.caps.direct && d.caps.hardware_modes && !d.caps.save_to_flash);
        assert_eq!(d.min_frame_interval, DIRECT_FRAME_INTERVAL);
        for l in Layout::ALL {
            assert_eq!(Layout::from_name(l.name()), Some(l));
            // Every packet points at an existing zone and a hardware zone 0-5.
            for &(hw, ui) in l.packets() {
                assert!(hw <= 5 && ui < l.zones().len());
            }
        }
        assert_eq!(
            LayoutChoice::from_name("none"),
            Some(LayoutChoice::Disabled)
        );
        assert_eq!(LayoutChoice::from_name("bogus"), None);
    }

    #[test]
    fn card_matching() {
        let none = LayoutOverrides::new();
        // The owner's card is in no table: same-generation default.
        let m = match_card(OWNER, &none).unwrap();
        assert_eq!(
            (m.layout, m.source, m.name),
            (Layout::AllZones, LayoutSource::UnknownCard, None)
        );
        // Table rows.
        let gaming = match_card(pci(0x10de, 0x2c05, 0x1458, 0x4181), &none).unwrap();
        assert_eq!(
            (gaming.layout, gaming.source),
            (Layout::Gaming, LayoutSource::Table)
        );
        assert_eq!(gaming.name, Some("GeForce RTX 5070 Ti Gaming OC 16G"));
        let eagle = match_card(pci(0x10de, 0x2c05, 0x1458, 0x4180), &none).unwrap();
        assert_eq!(eagle.layout, Layout::Single);
        // Not Gigabyte, or another generation (legacy protocol): not claimed.
        assert!(match_card(pci(0x10de, 0x2c05, 0x1043, 0x4183), &none).is_none());
        // A Gigabyte card known to have no lighting (WINDFORCE SFF): not claimed, no hint.
        assert!(match_card(pci(0x10de, 0x2c05, 0x1458, 0x4183), &none).is_none());
        assert!(match_card(pci(0x10de, 0x2782, 0x1458, 0x40df), &none).is_none());
        assert!(match_card(pci(0x10de, 0x2b87, 0x1458, 0x4188), &none).is_none());
        // Config wins over the table and the default, `none` drops the card, and it can
        // claim a card outside the generation list.
        let mut o = LayoutOverrides::new();
        o.insert((0x1458, 0x41fe), LayoutChoice::Layout(Layout::Gaming));
        o.insert((0x1458, 0x4181), LayoutChoice::Disabled);
        o.insert((0x1458, 0x4188), LayoutChoice::Layout(Layout::Single));
        let m = match_card(OWNER, &o).unwrap();
        assert_eq!((m.layout, m.source), (Layout::Gaming, LayoutSource::Config));
        assert!(match_card(pci(0x10de, 0x2c05, 0x1458, 0x4181), &o).is_none());
        assert_eq!(
            match_card(pci(0x10de, 0x2b87, 0x1458, 0x4188), &o)
                .unwrap()
                .layout,
            Layout::Single
        );
        // Table rows are unique.
        for (i, a) in CARDS.iter().enumerate() {
            assert!(CARDS[i + 1..].iter().all(|b| (a.vendor, a.device, a.subsystem) != (b.vendor, b.device, b.subsystem)));
            assert!(GENERATION.contains(&(a.vendor, a.device)));
        }
    }

    #[test]
    fn no_flash_packet_is_ever_built() {
        // Every packet the controller can send starts with 0x10, 0x12 or 0x16; the
        // save-to-flash register 0x13 never appears.
        let (mut c, bus) = open(Layout::Gaming);
        c.write_frame(&[RED; 4]).unwrap();
        for i in 1..c.description().modes.len() {
            let mut s = ModeSettings::default();
            if *c.description().modes[i].params.colors.start() == 1 {
                s.colors = vec![RED];
            }
            c.set_mode(i, &s).unwrap();
        }
        for p in writes(&bus.take()) {
            assert!(matches!(p[0], REG_MODE | REG_COLOR), "{:02x}", p[0]);
        }
        assert_ne!(handshake_packet()[0], 0x13);
    }
}
