// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
// Ported from OpenRGB: Controllers/KingstonFuryDRAMController/KingstonFuryDRAMController.cpp @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Ported from OpenRGB: Controllers/KingstonFuryDRAMController/KingstonFuryDRAMController.h @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Ported from OpenRGB: Controllers/KingstonFuryDRAMController/KingstonFuryDRAMControllerDetect.cpp @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Ported from OpenRGB: Controllers/KingstonFuryDRAMController/RGBController_KingstonFuryDRAM.cpp @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Upstream copyright: Geofrey Mon (geofbot)
// Upstream copyright: Milan Cermak (krysmanta)
//! Kingston FURY Beast / Renegade RGB DDR4 and DDR5 (docs/protocols/kingston-fury.md §1).
//!
//! One controller per DIMM at `0x58` + slot (DDR4, 10 LEDs) or `0x60` + slot (DDR5, 12
//! LEDs). Two SMBus primitives only: write-byte-data and read-word-data (the high byte of
//! the word is the register value). Every change is wrapped in a transaction: register
//! `0x08` = `0x53` begins, `0x08` = `0x44` ends/applies. 10 ms between transactions,
//! failed transfers are retried at most 5 times on the same address with growing back-off.
//! The controller has no save command; nothing is persistent.
//!
//! The signature (`FURY` in the high bytes of registers 1-4) and the model code (register 6)
//! are read inside a transaction, so they are verified in `open()`; the scan only records
//! the read-only evidence.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use lightsmith_core::{
    DeviceId, DeviceInfo, DeviceKind, Error, ModeInfo, ModeParams, ModeSettings, Result, Rgb, Zone,
};

use super::guard::Guard;
use super::host::Host;
use super::probe::{FURY_DELAY, fury_signature};
use super::{REASON_SIGNATURE_MISMATCH, REASON_UNKNOWN_CONTROLLER, closed_error, mode_at};
use crate::i2c::I2cBus;
use crate::{Device, Frame, check_frame_len};

/// Driver name.
pub const DRIVER: &str = "kingston_fury_dram";

pub const REG_MODEL: u8 = 0x06;
pub const REG_APPLY: u8 = 0x08;
pub const REG_MODE: u8 = 0x09;
pub const REG_INDEX: u8 = 0x0B;
pub const REG_DIRECTION: u8 = 0x0C;
pub const REG_DELAY: u8 = 0x0D;
pub const REG_SPEED: u8 = 0x0E;
pub const REG_BRIGHTNESS: u8 = 0x20;
pub const REG_NUM_SLOTS: u8 = 0x27;
pub const REG_NUM_COLORS: u8 = 0x30;
pub const REG_MODE_RED: u8 = 0x31;
pub const REG_MODE_GREEN: u8 = 0x32;
pub const REG_MODE_BLUE: u8 = 0x33;
pub const REG_DIRECT_RED: u8 = 0x50;

/// Begin-transaction value of the apply register.
pub const BEGIN: u8 = 0x53;
/// End-transaction / apply value.
pub const END: u8 = 0x44;

pub const MODE_STATIC: u8 = 0x00;
pub const MODE_DIRECT: u8 = 0x10;
const DIR_BOTTOM_TO_TOP: u8 = 0x01;

pub const LEDS_DDR4: usize = 10;
pub const LEDS_DDR5: usize = 12;

/// DDR4 model codes (Beast White, Beast).
pub const MODELS_DDR4: &[u8] = &[0x21, 0x23];
/// DDR5 model codes (Beast, Renegade, Beast RGB White, Beast 2).
pub const MODELS_DDR5: &[u8] = &[0x10, 0x11, 0x12, 0x15];

/// Retries after a failed transfer (upstream: 5 attempts, back-off 3 × attempt × 10 ms).
const ATTEMPTS: u32 = 5;
/// Each register write is followed by [`FURY_DELAY`], so a frame takes ~10 ms per changed
/// register; the floor keeps the bus usable for other devices.
pub const MIN_FRAME_INTERVAL: Duration = Duration::from_millis(100);

/// Central write check: only lighting registers, and only the documented values for the
/// apply and mode registers.
pub fn check_write(reg: u8, val: u8) -> Result<()> {
    let ok = match reg {
        REG_APPLY => val == BEGIN || val == END,
        REG_MODE => val == MODE_STATIC || val == MODE_DIRECT,
        REG_INDEX => val < 4,
        REG_DIRECTION => val == 1 || val == 2,
        REG_DELAY | REG_SPEED => true,
        REG_BRIGHTNESS => val <= 100,
        REG_NUM_SLOTS => (1..=4).contains(&val),
        REG_NUM_COLORS => (1..=10).contains(&val),
        0x31..=0x4E => true, // 10 mode colours × RGB
        r if (REG_DIRECT_RED..REG_DIRECT_RED + 36).contains(&r) => true, // 12 LEDs × RGB
        _ => false,
    };
    if ok {
        Ok(())
    } else {
        Err(Error::internal(format!(
            "refused a FURY write of 0x{val:02x} to register 0x{reg:02x}"
        )))
    }
}

/// Bus access to one FURY controller, with retries and pacing.
struct Fury<'a> {
    bus: Guard<'a>,
    addr: u8,
    pause: &'a dyn Fn(Duration),
}

impl Fury<'_> {
    fn write(&mut self, reg: u8, val: u8) -> Result<()> {
        check_write(reg, val)?;
        let mut last = None;
        for attempt in 1..=ATTEMPTS {
            match self.bus.write_byte_data(self.addr, reg, val) {
                Ok(()) => {
                    (self.pause)(FURY_DELAY);
                    return Ok(());
                }
                Err(e) => {
                    (self.pause)(FURY_DELAY * 3 * attempt);
                    last = Some(e);
                }
            }
        }
        Err(last.unwrap_or_else(|| Error::device_io("FURY write failed")))
    }

    fn read(&mut self, reg: u8) -> Result<u16> {
        let mut last = None;
        for attempt in 1..=3 {
            match self.bus.read_word_data(self.addr, reg) {
                Ok(w) if w != 0xFFFF => {
                    (self.pause)(FURY_DELAY);
                    return Ok(w);
                }
                Ok(_) => {
                    last = Some(Error::device_io(format!(
                        "FURY register 0x{reg:02x} read 0xFFFF"
                    )));
                }
                Err(e) => last = Some(e),
            }
            (self.pause)(FURY_DELAY * attempt);
        }
        Err(last.unwrap_or_else(|| Error::device_io("FURY read failed")))
    }
}

/// Re-verify the controller in a begin/end transaction: signature and model code. Returns
/// the model code. The transaction is always closed, also on a mismatch.
pub fn verify(bus: &mut dyn I2cBus, addr: u8, ddr5: bool, pause: &dyn Fn(Duration)) -> Result<u8> {
    let addrs = [addr];
    let mut f = Fury {
        bus: Guard::new(bus, &addrs, DRIVER),
        addr,
        pause,
    };
    f.write(REG_APPLY, BEGIN)?;
    let checked = (|| {
        let mut words = Vec::with_capacity(4);
        for reg in 1..=4u8 {
            words.push(f.read(reg)?);
        }
        if !fury_signature(&words) {
            return Err(Error::unsupported(format!(
                "the controller at 0x{addr:02x} does not carry the FURY signature"
            ))
            .with_reason(REASON_SIGNATURE_MISMATCH));
        }
        let model = (f.read(REG_MODEL)? >> 8) as u8;
        let known = if ddr5 { MODELS_DDR5 } else { MODELS_DDR4 };
        if !known.contains(&model) {
            return Err(Error::unsupported(format!(
                "unknown Kingston FURY model code 0x{model:02x} at 0x{addr:02x}; it is left alone"
            ))
            .with_reason(REASON_UNKNOWN_CONTROLLER));
        }
        Ok(model)
    })();
    let ended = f.write(REG_APPLY, END);
    let model = checked?;
    ended?;
    Ok(model)
}

fn model_name(ddr5: bool, model: u8) -> &'static str {
    match (ddr5, model) {
        (false, 0x21) => "Kingston FURY Beast White RGB DDR4",
        (false, _) => "Kingston FURY Beast RGB DDR4",
        (true, 0x11) => "Kingston FURY Renegade RGB DDR5",
        (true, 0x12) => "Kingston FURY Beast White RGB DDR5",
        (true, 0x15) => "Kingston FURY Beast RGB DDR5 (rev. 2)",
        (true, _) => "Kingston FURY Beast RGB DDR5",
    }
}

/// A live FURY DIMM.
pub struct FuryDevice {
    info: DeviceInfo,
    host: Arc<Host>,
    addr: u8,
    leds: usize,
    /// Number of FURY modules of this generation on the bus (hardware effects use ≤ 4).
    slots: u8,
    /// Register values this driver has written and that the controller acknowledged.
    cache: BTreeMap<u8, u8>,
    closed: bool,
}

impl FuryDevice {
    /// Send `regs` in one begin/end transaction, skipping registers that already hold the
    /// value. A mode change is preceded by the upstream preamble (slot index 0).
    fn commit(&mut self, regs: &[(u8, u8)]) -> Result<()> {
        let changed: Vec<(u8, u8)> = regs
            .iter()
            .copied()
            .filter(|(r, v)| self.cache.get(r) != Some(v))
            .collect();
        if changed.is_empty() {
            return Ok(());
        }
        for &(r, v) in &changed {
            check_write(r, v)?;
        }
        let mode_change = changed.iter().any(|(r, _)| *r == REG_MODE);
        let host = Arc::clone(&self.host);
        let mut bus = host.lock();
        let addrs = [self.addr];
        let pacer = Arc::clone(host.pacer());
        let pause = move |d: Duration| pacer(d);
        let mut f = Fury {
            bus: Guard::new(&mut **bus, &addrs, DRIVER),
            addr: self.addr,
            pause: &pause,
        };
        if mode_change {
            f.write(REG_APPLY, BEGIN)?;
            let r = f.write(REG_INDEX, 0);
            f.write(REG_APPLY, END)?;
            r?;
        }
        f.write(REG_APPLY, BEGIN)?;
        let mut result = Ok(());
        for (r, v) in changed {
            self.cache.remove(&r);
            if let Err(e) = f.write(r, v) {
                result = Err(e);
                break;
            }
            self.cache.insert(r, v);
        }
        let ended = f.write(REG_APPLY, END);
        result.and(ended)
    }

    fn static_regs(&self, color: Rgb, brightness: u8) -> Vec<(u8, u8)> {
        vec![
            (REG_MODE, MODE_STATIC),
            (REG_DIRECTION, DIR_BOTTOM_TO_TOP),
            (REG_DELAY, 0),
            (REG_SPEED, 0),
            (REG_NUM_COLORS, 1),
            (REG_MODE_RED, color.r),
            (REG_MODE_GREEN, color.g),
            (REG_MODE_BLUE, color.b),
            (REG_BRIGHTNESS, brightness),
            (REG_NUM_SLOTS, self.slots),
        ]
    }
}

impl Device for FuryDevice {
    fn info(&self) -> &DeviceInfo {
        &self.info
    }

    fn set_mode(&mut self, index: usize, settings: &ModeSettings) -> Result<()> {
        if self.closed {
            return Err(closed_error(&self.info.id));
        }
        let mode = mode_at(&self.info, index, settings)?;
        let brightness = settings.brightness.unwrap_or(100).min(100) as u8;
        let regs = match mode.as_str() {
            "Direct" => vec![
                (REG_MODE, MODE_DIRECT),
                (REG_BRIGHTNESS, brightness),
                (REG_NUM_SLOTS, self.slots),
            ],
            "Static" => self.static_regs(
                settings.colors.first().copied().unwrap_or(Rgb::WHITE),
                brightness,
            ),
            "Off" => self.static_regs(Rgb::BLACK, 0),
            _ => return Err(Error::internal("unknown FURY mode")),
        };
        let r = self.commit(&regs);
        if let Err(e) = &r {
            tracing::warn!(device_id = %self.info.id, bus = "smbus", driver = DRIVER, mode = %mode, error = %e, "mode change failed");
        }
        r
    }

    fn write_frame(&mut self, frame: Frame<'_>) -> Result<()> {
        if self.closed {
            return Err(closed_error(&self.info.id));
        }
        check_frame_len(&self.info, &frame)?;
        let Frame::Rgb(colors) = frame else {
            return Err(Error::invalid_params(
                "SMBus lighting devices take RGB frames",
            ));
        };
        let mut regs = Vec::with_capacity(3 + self.leds * 3);
        regs.push((REG_MODE, MODE_DIRECT));
        for (i, c) in colors.iter().enumerate().take(self.leds) {
            let base = REG_DIRECT_RED + (i * 3) as u8;
            // Upstream order per LED: red, blue, green.
            regs.push((base, c.r));
            regs.push((base + 2, c.b));
            regs.push((base + 1, c.g));
        }
        if !self.cache.contains_key(&REG_BRIGHTNESS) {
            regs.push((REG_BRIGHTNESS, 100));
        }
        regs.push((REG_NUM_SLOTS, self.slots));
        self.commit(&regs)
    }

    fn close(&mut self) -> Result<()> {
        self.closed = true;
        Ok(())
    }
}

/// Open the FURY controller at `addr` after verifying signature and model in a transaction.
pub fn open(
    host: Arc<Host>,
    id: DeviceId,
    addr: u8,
    ddr5: bool,
    slots: u8,
    location: String,
) -> Result<FuryDevice> {
    let model = {
        let mut bus = host.lock();
        let pacer = Arc::clone(host.pacer());
        verify(&mut **bus, addr, ddr5, &move |d| pacer(d))?
    };
    let leds = if ddr5 { LEDS_DDR5 } else { LEDS_DDR4 };
    let brightness = Some(0..=100);
    let info = DeviceInfo {
        id,
        kind: DeviceKind::Dram,
        vendor: "Kingston".into(),
        name: model_name(ddr5, model).into(),
        location,
        serial: None,
        zones: vec![Zone::linear("DRAM", leds, None)?],
        modes: vec![
            ModeInfo::new(
                "Direct",
                ModeParams {
                    brightness: brightness.clone(),
                    ..ModeParams::default()
                },
            ),
            ModeInfo::new("Off", ModeParams::default()),
            ModeInfo::new(
                "Static",
                ModeParams {
                    brightness,
                    colors: 0..=1,
                    ..ModeParams::default()
                },
            ),
        ],
        caps: super::caps(true, true),
        min_frame_interval: MIN_FRAME_INTERVAL,
        keepalive_interval: None,
        model: None,
        firmware_version: None,
        properties: Vec::new(),
    };
    info.validate()?;
    Ok(FuryDevice {
        info,
        host,
        addr,
        leds,
        slots: slots.clamp(1, 4),
        cache: BTreeMap::new(),
        closed: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_check() {
        assert!(check_write(REG_APPLY, BEGIN).is_ok());
        assert!(check_write(REG_APPLY, END).is_ok());
        assert!(check_write(REG_APPLY, 0xAA).is_err());
        assert!(check_write(REG_MODE, 0x05).is_err());
        assert!(check_write(REG_MODEL, 0x10).is_err());
        assert!(check_write(0x01, 0x46).is_err());
        assert!(check_write(0x73, 0).is_ok());
        assert!(check_write(0x74, 0).is_err());
        assert!(check_write(REG_BRIGHTNESS, 101).is_err());
    }
}
