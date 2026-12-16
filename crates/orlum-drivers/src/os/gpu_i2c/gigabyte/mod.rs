// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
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
//! packet is one plain 64-byte I2C write whose first byte is the register. Orlum sends
//! only these packets, all documented in the note:
//!
//! - handshake `10 01 00…` followed by a 4-byte read, once when the device is opened;
//! - zone packets on register `0x16` (direct colour, mode `0x00`) for frames;
//! - zone packets on register `0x12` (hardware modes) from `set_mode`, at most one every
//!   [`MODE_REGISTER_GAP`] (the firmware accepts about 9 writes a second there).
//!
//! The save-to-flash packet (`13 01 00…`) is never built or sent. Detection
//! ([`detect`]) is one plain 4-byte read through [`ReadOnly`](crate::i2c::ReadOnly): no write of any kind.
//!
//! Upstream OpenRGB matches cards by (PCI device, PCI subsystem) and maps each to a zone
//! layout ([`CARDS`]). Cards of the same generation that are not in the table get
//! [`Layout::AllZones`]: one Orlum zone
//! whose colour goes to all six hardware zones, as the vendor software writes six zone packets
//! even to cards with fewer zones. `[gigabyte_gpu.layout]` in config.toml overrides the
//! layout of any card by subsystem id ([`LayoutOverrides`]).

use std::thread;
use std::time::{Duration, Instant};

use orlum_core::{
    Caps, Error, ModeInfo, ModeParams, ModeSettings, OutputFormat, Result, Rgb, Zone,
};

use super::PciIdentity;
use crate::i2c::I2cBus;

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

mod cards;
mod layout;
mod probe;
#[cfg(test)]
mod tests;

pub use self::cards::*;
pub use self::layout::*;
pub use self::probe::*;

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

/// Hardware effects Orlum offers, with their wire mode values.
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
    /// First LED index of each Orlum zone in a frame.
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
    /// hardware zone of the layout, at full device brightness (Orlum applies brightness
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
