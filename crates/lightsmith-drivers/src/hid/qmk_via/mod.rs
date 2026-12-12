// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! VIA keyboards (QMK raw HID, usage page `0xFF60` usage `0x61`), openspec change
//! add-broad-device-support, design D5. Experimental.
//!
//! The keyboard is one zone "Keyboard" with one LED. A frame sets the firmware's own
//! lighting to "solid colour" with the frame's colour through the volatile VIA lighting
//! value commands; `close` puts back the effect, colour and brightness found at open. The
//! VIA save, keymap, macro, EEPROM reset and bootloader commands are never sent.
//!
//! Protocol notes: docs/protocols/qmk-via.md

pub mod session;

use std::time::Duration;

use lightsmith_core::{
    Caps, DeviceId, DeviceInfo, DeviceKind, Error, ModeInfo, ModeParams, ModeSettings,
    OutputFormat, Result, Zone,
};

use super::{HidCandidate, HidInterface};
use crate::transport::Transport;
use crate::{Candidate, Detector, Device, Frame, Stability, check_frame_len};
pub use session::{Session, Target};

/// Driver name.
pub const DRIVER: &str = "qmk_via";
/// At most 20 colour updates per second.
pub const MIN_FRAME_INTERVAL: Duration = Duration::from_millis(50);

/// The VIA detector.
pub static DETECTOR: QmkViaDetector = QmkViaDetector;

/// Claims candidates exposing the VIA raw HID collection.
pub struct QmkViaDetector;

fn hid(c: &Candidate) -> Option<&HidCandidate> {
    #[allow(unreachable_patterns)]
    match c {
        Candidate::Hid(h) => Some(h),
        _ => None,
    }
}

/// The VIA raw HID collection of `h`, if any.
pub fn via_interface(h: &HidCandidate) -> Option<&HidInterface> {
    h.interfaces
        .iter()
        .find(|i| i.usage_page == session::USAGE_PAGE && i.usage == session::USAGE)
}

impl Detector for QmkViaDetector {
    fn name(&self) -> &'static str {
        DRIVER
    }

    fn stability(&self) -> Stability {
        Stability::Experimental
    }

    fn matches(&self, c: &Candidate) -> bool {
        hid(c).is_some_and(|h| via_interface(h).is_some())
    }

    fn identify(&self, c: &Candidate) -> Option<DeviceId> {
        hid(c).map(|h| h.id.clone())
    }

    fn open(&self, c: &Candidate) -> Result<Box<dyn Device>> {
        let h = hid(c).ok_or_else(|| Error::internal("qmk_via: not a HID candidate"))?;
        open_hid(h)
    }
}

#[cfg(windows)]
fn open_hid(h: &HidCandidate) -> Result<Box<dyn Device>> {
    let iface = via_interface(h).ok_or_else(|| {
        Error::unsupported(format!("{} has no VIA raw HID collection", h.id))
            .with_reason("unsupported")
    })?;
    let what = format!("VIA interface of {}", h.id);
    let transport = super::transport::open_interface(&iface.path, &what)?;
    let device = QmkViaDevice::open(Box::new(transport), h)?;
    Ok(Box::new(device))
}

#[cfg(not(windows))]
fn open_hid(h: &HidCandidate) -> Result<Box<dyn Device>> {
    Err(Error::unsupported(format!(
        "HID devices are not supported on this OS ({})",
        h.id
    ))
    .with_reason("unsupported"))
}

/// An opened VIA keyboard.
pub struct QmkViaDevice {
    info: DeviceInfo,
    transport: Box<dyn Transport>,
    session: Session,
    closed: bool,
}

impl QmkViaDevice {
    /// Run the open sequence (read-only requests) and build the device.
    pub fn open(mut transport: Box<dyn Transport>, h: &HidCandidate) -> Result<Self> {
        let session = Session::open(transport.as_mut()).map_err(|e| {
            let message = format!("{}: {}", h.id, e.message());
            let mut out = Error::new(e.code(), message);
            if let Some(reason) = e.reason() {
                out = out.with_reason(reason);
            }
            if let Some(hint) = e.hint() {
                out = out.with_hint(hint);
            }
            out
        })?;
        let mut caps = Caps::default();
        caps.direct = true;
        caps.per_led = false;
        caps.hardware_brightness = false;
        caps.resizable_zones = false;
        caps.save_to_flash = false;
        caps.hardware_modes = false;
        caps.output_format = OutputFormat::Rgb;
        let info = DeviceInfo {
            id: h.id.clone(),
            kind: DeviceKind::Keyboard,
            vendor: h
                .manufacturer
                .clone()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "Unknown".into()),
            name: h
                .product
                .clone()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| format!("VIA keyboard {:04x}:{:04x}", h.vid, h.pid)),
            location: format!("HID: {}", h.location),
            serial: h.serial.clone(),
            zones: vec![Zone::single("Keyboard")?],
            modes: vec![ModeInfo::new("Direct", ModeParams::default())],
            caps,
            min_frame_interval: MIN_FRAME_INTERVAL,
            keepalive_interval: None,
            model: None,
            firmware_version: None,
            properties: Vec::new(),
        };
        info.validate()?;
        tracing::info!(
            device_id = %h.id,
            bus = "hid",
            driver = DRIVER,
            version = session.version,
            target = session.target.name(),
            "VIA keyboard opened"
        );
        Ok(Self {
            info,
            transport,
            session,
            closed: false,
        })
    }

    fn check_open(&self) -> Result<()> {
        if self.closed {
            return Err(Error::device_io(format!(
                "device '{}' is closed",
                self.info.id
            )));
        }
        Ok(())
    }
}

impl Device for QmkViaDevice {
    fn info(&self) -> &DeviceInfo {
        &self.info
    }

    fn set_mode(&mut self, index: usize, settings: &ModeSettings) -> Result<()> {
        self.check_open()?;
        let mode = self.info.modes.get(index).ok_or_else(|| {
            Error::not_found(format!(
                "mode index {index} not found on device '{}'",
                self.info.id
            ))
        })?;
        mode.params.validate(settings)
    }

    fn write_frame(&mut self, frame: Frame<'_>) -> Result<()> {
        self.check_open()?;
        check_frame_len(&self.info, &frame)?;
        let Frame::Rgb([color]) = frame else {
            return Err(Error::invalid_params("VIA keyboards take one RGB colour"));
        };
        self.session.apply(self.transport.as_mut(), *color)
    }

    fn save_to_flash(&mut self) -> Result<()> {
        Err(Error::unsupported(format!(
            "device '{}' never saves to flash: Lightsmith does not send the VIA save command",
            self.info.id
        )))
    }

    fn close(&mut self) -> Result<()> {
        if self.closed {
            return Ok(());
        }
        self.closed = true;
        let restored = self.session.restore(self.transport.as_mut());
        if let Err(error) = &restored {
            tracing::warn!(
                device_id = %self.info.id,
                bus = "hid",
                driver = DRIVER,
                %error,
                "could not restore the keyboard lighting"
            );
        }
        tracing::info!(
            device_id = %self.info.id,
            bus = "hid",
            driver = DRIVER,
            "VIA keyboard released"
        );
        restored
    }
}
