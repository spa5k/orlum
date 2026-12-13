// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
// Ported from OpenRGB: Controllers/CorsairVengeanceController/CorsairVengeanceController.cpp @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Ported from OpenRGB: Controllers/CorsairVengeanceController/CorsairVengeanceController.h @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Ported from OpenRGB: Controllers/CorsairVengeanceController/CorsairVengeanceControllerDetect.cpp @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Upstream copyright: Adam Honse (CalcProgrammer1)
//! Corsair Vengeance RGB (original DDR4, one LED per module; docs/protocols/corsair.md §10).
//!
//! Identified by plain reads: registers `0xA0`-`0xAF` all read `0xBA`. A colour is five byte
//! writes: fade time `0xA4` = 0, red `0xB0`, green `0xB1`, blue `0xB2`, mode `0xA6` = 0
//! (single colour). No save path exists in this protocol.

use std::sync::Arc;
use std::time::Duration;

use lightsmith_core::{
    DeviceId, DeviceInfo, DeviceKind, Error, ModeInfo, ModeParams, ModeSettings, Result, Rgb, Zone,
};

use super::guard::Guard;
use super::host::Host;
use super::probe::corsair_signature;
use super::{REASON_SIGNATURE_MISMATCH, closed_error, mode_at};
use crate::i2c::I2cBus;
use crate::{Device, Frame, check_frame_len};

/// Driver name.
pub const DRIVER: &str = "corsair_vengeance_dram";

pub const REG_FADE_TIME: u8 = 0xA4;
pub const REG_MODE: u8 = 0xA6;
pub const REG_RED: u8 = 0xB0;
pub const REG_GREEN: u8 = 0xB1;
pub const REG_BLUE: u8 = 0xB2;
/// Single-colour mode.
pub const MODE_SINGLE: u8 = 0x00;

/// One colour is five transactions; 1 ms between them on a slow bus.
const WRITE_DELAY: Duration = Duration::from_millis(1);
pub const MIN_FRAME_INTERVAL: Duration = Duration::from_millis(50);

/// Central write check: only the colour registers, fade time 0 and single-colour mode.
pub fn check_write(reg: u8, val: u8) -> Result<()> {
    let ok = match reg {
        REG_FADE_TIME | REG_MODE => val == 0,
        REG_RED | REG_GREEN | REG_BLUE => true,
        _ => false,
    };
    if ok {
        Ok(())
    } else {
        Err(Error::internal(format!(
            "refused a Corsair Vengeance write of 0x{val:02x} to register 0x{reg:02x}"
        )))
    }
}

/// A live Corsair Vengeance RGB module.
pub struct CorsairDevice {
    info: DeviceInfo,
    host: Arc<Host>,
    addr: u8,
    last: Option<Rgb>,
    closed: bool,
}

impl CorsairDevice {
    fn set_color(&mut self, c: Rgb) -> Result<()> {
        if self.last == Some(c) {
            return Ok(());
        }
        self.last = None;
        let regs = [
            (REG_FADE_TIME, 0),
            (REG_RED, c.r),
            (REG_GREEN, c.g),
            (REG_BLUE, c.b),
            (REG_MODE, MODE_SINGLE),
        ];
        let mut bus = self.host.lock();
        let addrs = [self.addr];
        let mut g = Guard::new(&mut **bus, &addrs, DRIVER);
        for (r, v) in regs {
            check_write(r, v)?;
            g.write_byte_data(self.addr, r, v)?;
            self.host.pause(WRITE_DELAY);
        }
        self.last = Some(c);
        Ok(())
    }
}

impl Device for CorsairDevice {
    fn info(&self) -> &DeviceInfo {
        &self.info
    }

    fn set_mode(&mut self, index: usize, settings: &ModeSettings) -> Result<()> {
        if self.closed {
            return Err(closed_error(&self.info.id));
        }
        match mode_at(&self.info, index, settings)?.as_str() {
            "Direct" => Ok(()),
            "Static" => self.set_color(settings.colors.first().copied().unwrap_or(Rgb::WHITE)),
            "Off" => self.set_color(Rgb::BLACK),
            _ => Err(Error::internal("unknown Corsair Vengeance mode")),
        }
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
        self.set_color(colors[0])
    }

    fn close(&mut self) -> Result<()> {
        self.closed = true;
        Ok(())
    }
}

/// Open the module at `addr` after re-reading its signature.
pub fn open(host: Arc<Host>, id: DeviceId, addr: u8, location: String) -> Result<CorsairDevice> {
    {
        let mut bus = host.lock();
        let addrs = [addr];
        let mut g = Guard::new(&mut **bus, &addrs, DRIVER);
        if !corsair_signature(&mut g, addr).passed {
            return Err(Error::unsupported(format!(
                "no Corsair Vengeance RGB controller at 0x{addr:02x} any more"
            ))
            .with_reason(REASON_SIGNATURE_MISMATCH));
        }
    }
    let info = DeviceInfo {
        id,
        kind: DeviceKind::Dram,
        vendor: "Corsair".into(),
        name: "Corsair Vengeance RGB".into(),
        location,
        serial: None,
        zones: vec![Zone::single("DRAM")?],
        modes: vec![
            ModeInfo::new("Direct", ModeParams::default()),
            ModeInfo::new("Off", ModeParams::default()),
            ModeInfo::new(
                "Static",
                ModeParams {
                    colors: 0..=1,
                    ..ModeParams::default()
                },
            ),
        ],
        caps: super::caps(false, false),
        min_frame_interval: MIN_FRAME_INTERVAL,
        keepalive_interval: None,
        model: None,
        firmware_version: None,
        properties: Vec::new(),
    };
    info.validate()?;
    Ok(CorsairDevice {
        info,
        host,
        addr,
        last: None,
        closed: false,
    })
}
