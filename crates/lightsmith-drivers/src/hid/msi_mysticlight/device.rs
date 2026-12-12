// SPDX-License-Identifier: GPL-3.0-or-later
// Ported from OpenRGB: Controllers/MSIMotherboardController/MSIMotherboard761Controller/MSIMotherboard761Controller.cpp @ efb0857028a05ed28ad186a5c0ca322935bc89e9 (upstream GPL-2.0-or-later)
// Ported from OpenRGB: Controllers/MSIMotherboardController/MSIMotherboard761Controller/RGBController_MSIMotherboard761.cpp @ efb0857028a05ed28ad186a5c0ca322935bc89e9 (upstream GPL-2.0-or-later)
// Upstream author: rom4ster (11 Jun 2025, direct mode based on the SignalRGB project).
// Part of the OpenRGB project.
//! The live MSI Mystic Light device (761 variant), design D4/D5.
//!
//! Write safety: the `0x50` setup report is only ever sent as a modified copy of the shadow
//! read from the controller (rows of exposed headers: direct-mode bytes and LED count;
//! save byte forced to 0), and only when it differs from the shadow. `0x51` per-LED
//! reports are built from header constants, the LED count and colours. Every buffer is
//! checked for report id and exact length right before it is sent.

use std::time::Duration;

use lightsmith_core::{
    Caps, DeviceId, DeviceInfo, DeviceKind, Error, ModeInfo, ModeParams, ModeSettings,
    OutputFormat, Result, Zone,
};

use super::DRIVER;
use super::protocol::{
    self, Header, MAX_LEDS, PER_LED_LEN, PER_LED_REPORT_ID, SETUP_LEN, SETUP_REPORT_ID,
    SetupReport, ZONE_SET1,
};
use crate::transport::Transport;
use crate::{Device, Frame, check_frame_len};

/// Driver default LED count of each ARGB header (`JAF`, `JARGB 1..3`), used when nothing is
/// configured. The per-LED report has a fixed size, so a count above the real strip costs
/// nothing on the wire (openspec change add-zone-resize-cli, design D4).
pub const DEFAULT_LEDS: usize = 60;

/// Feature reports are slow control transfers; up to four 727-byte reports per frame.
const MIN_FRAME_INTERVAL: Duration = Duration::from_millis(50);

/// Static description handed to [`MysticLightDevice::new`].
pub struct DeviceMeta {
    pub id: DeviceId,
    pub name: String,
    pub location: String,
    pub serial: Option<String>,
    /// Board product string (registry `BaseBoardProduct`), published as the device `model`.
    pub model: Option<String>,
}

/// An opened 761-variant controller.
pub struct MysticLightDevice {
    info: DeviceInfo,
    transport: Box<dyn Transport>,
    headers: Vec<Header>,
    /// Last setup report read from (or successfully written to) the controller.
    shadow: SetupReport,
    /// Last per-LED report sent per header (skip unchanged zones).
    last_sent: Vec<Option<Vec<u8>>>,
    closed: bool,
}

impl MysticLightDevice {
    /// Build the device from a setup report already read and validated by the caller.
    /// Sends nothing.
    pub fn new(
        meta: DeviceMeta,
        transport: Box<dyn Transport>,
        shadow: SetupReport,
    ) -> Result<Self> {
        let headers = ZONE_SET1.to_vec();
        let zones = headers
            .iter()
            .map(|h| {
                // Opened with the count the controller reports; the engine then resolves the
                // configured count, falling back to the driver default (zone-resize D4).
                Zone::linear(
                    h.name,
                    usize::from(shadow.led_count(h.row)).min(MAX_LEDS),
                    Some(0..=MAX_LEDS),
                )?
                .with_default_led_count(DEFAULT_LEDS)
            })
            .collect::<Result<Vec<_>>>()?;
        let mut caps = Caps::default();
        caps.direct = true;
        caps.per_led = true;
        caps.resizable_zones = true;
        caps.hardware_modes = false;
        caps.hardware_brightness = false;
        caps.save_to_flash = false;
        caps.output_format = OutputFormat::Rgb;
        let info = DeviceInfo {
            id: meta.id,
            kind: DeviceKind::Motherboard,
            vendor: "MSI".into(),
            name: meta.name,
            location: meta.location,
            serial: meta.serial,
            zones,
            modes: vec![ModeInfo::new("Direct", ModeParams::default())],
            caps,
            min_frame_interval: MIN_FRAME_INTERVAL,
            keepalive_interval: None,
            model: meta.model,
            firmware_version: None,
            properties: Vec::new(),
        };
        info.validate()?;
        let last_sent = vec![None; headers.len()];
        Ok(Self {
            info,
            transport,
            headers,
            shadow,
            last_sent,
            closed: false,
        })
    }

    fn zone_len(&self, name: &str) -> usize {
        self.info
            .zones
            .iter()
            .find(|z| z.name() == name)
            .map_or(0, |z| z.leds().len())
    }

    /// Setup report the controller needs for direct mode with the current zone sizes,
    /// derived from the shadow.
    fn desired_setup(&self) -> SetupReport {
        let mut want = self.shadow.clone();
        for h in &self.headers {
            want.apply_direct_template(h.row);
            let n = self.zone_len(h.name).min(MAX_LEDS);
            want.set_led_count(h.row, n as u8);
        }
        want
    }

    /// Send the setup report if (and only if) it differs from the shadow.
    fn ensure_setup(&mut self) -> Result<()> {
        let want = self.desired_setup();
        let buf = want.to_write()?;
        if buf == self.shadow.serialize() {
            return Ok(());
        }
        protocol::check_report(&buf, SETUP_REPORT_ID, SETUP_LEN)?;
        self.transport.send_feature_report(&buf)?;
        tracing::debug!(
            device_id = %self.info.id,
            bus = "hid",
            driver = DRIVER,
            "sent setup report 0x50"
        );
        self.shadow = SetupReport::parse(&buf)?;
        // The controller re-reads the header layout; resend every zone next frame.
        self.last_sent.iter_mut().for_each(|s| *s = None);
        Ok(())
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

impl Device for MysticLightDevice {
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
        mode.params.validate(settings)?;
        // Only "Direct" exists: the 761 protocol has no hardware effects upstream.
        self.ensure_setup()
    }

    fn write_frame(&mut self, frame: Frame<'_>) -> Result<()> {
        self.check_open()?;
        check_frame_len(&self.info, &frame)?;
        let Frame::Rgb(colors) = frame else {
            return Err(Error::invalid_params(
                "MSI Mystic Light devices take RGB frames",
            ));
        };
        self.ensure_setup()?;
        let offsets = self.info.zone_offsets();
        for (i, h) in self.headers.clone().into_iter().enumerate() {
            let len = self.zone_len(h.name);
            if len == 0 {
                continue;
            }
            let start = offsets[i];
            let buf = protocol::per_led_report(h, &colors[start..start + len])?;
            if self.last_sent[i].as_ref() == Some(&buf) {
                continue;
            }
            protocol::check_report(&buf, PER_LED_REPORT_ID, PER_LED_LEN)?;
            self.transport.send_feature_report(&buf)?;
            self.last_sent[i] = Some(buf);
        }
        Ok(())
    }

    fn resize_zone(&mut self, zone: &str, len: usize) -> Result<()> {
        self.check_open()?;
        let id = self.info.id.clone();
        let idx = self
            .headers
            .iter()
            .position(|h| h.name == zone)
            .ok_or_else(|| Error::not_found(format!("zone '{zone}' not found on device '{id}'")))?;
        let target = self
            .info
            .zones
            .iter_mut()
            .find(|z| z.name() == zone)
            .ok_or_else(|| Error::not_found(format!("zone '{zone}' not found on device '{id}'")))?;
        target.resize(len)?;
        // The new LED count goes out in the setup report before the next per-LED report.
        self.last_sent[idx] = None;
        tracing::debug!(
            device_id = %id,
            bus = "hid",
            driver = DRIVER,
            zone,
            len,
            "zone resized"
        );
        Ok(())
    }

    fn save_to_flash(&mut self) -> Result<()> {
        Err(Error::unsupported(format!(
            "device '{}' never saves to flash: Lightsmith only changes volatile lighting state on MSI Mystic Light",
            self.info.id
        )))
    }

    fn close(&mut self) -> Result<()> {
        // Nothing is restored or saved; the controller keeps the volatile state until a
        // power cycle (design D5).
        if !self.closed {
            self.closed = true;
            tracing::info!(
                device_id = %self.info.id,
                bus = "hid",
                driver = DRIVER,
                "MSI Mystic Light released"
            );
        }
        Ok(())
    }
}
