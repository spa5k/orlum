// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! Experimental HID driver `rongyuan_keyboard` for the Rongyuan / YZW 64-byte feature-report
//! keyboard protocol family shared by Akko, MonsGeek, and Attack Shark.
//!
//! - Passive detection: matches documented VID:PID rows exposing the vendor collection
//!   (`usage_page = 0xFFFF`, `usage = 0x0002`); sends and reads nothing during detection.
//! - Open gate: verifies the report descriptor exposes a 64-byte feature report (id 0) when
//!   available, then issues the `0x8F` identify query and requires an echoed reply with a valid
//!   model id (`model 0x%08x`). Any failure stops immediately with `unsupported`
//!   (`reason: "identify_failed"`).
//! - Lighting: hardware modes through LEDPARAM (`0x07`, Bit8 checksum) only. No Direct /
//!   per-key USERPIC writes, no profile switching, no keymap/macro/debounce/sleep/report-rate
//!   writes.
//! - Properties: read-only `battery.level` and `battery.charging` through `0x82` on gen2
//!   wireless-capable rows only, strictly validated.
//!
//! Protocol notes: `docs/protocols/rongyuan.md`.

pub mod protocol;

#[cfg(test)]
mod tests;

use std::collections::BTreeSet;
use std::time::Duration;

use lightsmith_core::property::ids;
use lightsmith_core::{
    Caps, DeviceId, DeviceInfo, DeviceKind, Error, ModeSettings, OutputFormat, ParamValue,
    PropertyGroup, PropertySpec, PropertyUnit, Result, Zone,
};

use super::{HidCandidate, HidInterface};
use crate::transport::Transport;
use crate::{Candidate, Detector, Device, Frame, Stability};
use protocol::{LedConfig, MAX_SPEED_GEN2, MAX_SPEED_YC500, MODES, REPLY_DELAY, USAGE, USAGE_PAGE};

/// Stable driver name (used in `[drivers] enable` and logs).
pub const DRIVER: &str = "rongyuan_keyboard";
/// Rongyuan / YZW USB vendor id.
pub const VID: u16 = 0x3151;
/// Generic display name shown before per-model branding is known.
pub const DISPLAY_NAME: &str = "Rongyuan keyboard (Akko / MonsGeek / Attack Shark)";
/// Vendor name published on [`DeviceInfo`].
pub const VENDOR: &str = "Rongyuan";
/// Minimum spacing between lighting updates (feature reports).
pub const MIN_FRAME_INTERVAL: Duration = Duration::from_millis(100);
/// Battery poll interval while a client watches `property.changed`.
pub const BATTERY_POLL_INTERVAL: Duration = Duration::from_secs(30);

/// One supported VID:PID entry on the vendor `0xFFFF:0x0002` collection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeviceEntry {
    pub vid: u16,
    pub pid: u16,
    /// Wire speed inversion base (`5` for yc500/yc3121, `4` for gen2).
    pub max_speed: u8,
    /// Whether this PID hosts gen2 wireless-capable keyboards with the `0x82` battery command.
    pub has_gen2_battery: bool,
    /// Short family note from `docs/protocols/oem-keyboards-mchose-akko-attackshark.md`.
    pub note: &'static str,
}

/// Supported vendor-collection (`0xFFFF:0x0002`) keyboard VID:PIDs.
///
/// Boot-keyboard (`01:06`) rows (such as `3151:4002`, `3151:4003`, `25a7:2301`), Apple's
/// `05ac:024f`, Sonix/VIA revisions, and bootloader identities are intentionally excluded.
pub const DEVICES: &[DeviceEntry] = &[
    DeviceEntry {
        vid: VID,
        pid: 0x4010,
        max_speed: MAX_SPEED_YC500,
        has_gen2_battery: false,
        note: "yc500 wired (MonsGeek MG108 newer build)",
    },
    DeviceEntry {
        vid: VID,
        pid: 0x4011,
        max_speed: MAX_SPEED_YC500,
        has_gen2_battery: false,
        note: "yc500/yc3121 (Akko MOD007B HE, MonsGeek M1W/MG108B, Attack Shark K86/X65/X85PRO)",
    },
    DeviceEntry {
        vid: VID,
        pid: 0x4015,
        max_speed: MAX_SPEED_YC500,
        has_gen2_battery: false,
        note: "yc500/yc3121 (Akko MOD007B HE, MonsGeek M1W/MG108B, Attack Shark K86/X65/X85PRO)",
    },
    DeviceEntry {
        vid: VID,
        pid: 0x4035,
        max_speed: MAX_SPEED_YC500,
        has_gen2_battery: false,
        note: "yc3121 8K HE (Akko MOD007B HE, MonsGeek M1W HE)",
    },
    DeviceEntry {
        vid: VID,
        pid: 0x5026,
        max_speed: MAX_SPEED_GEN2,
        has_gen2_battery: true,
        note: "gen2 ry5088/pan1086 (MonsGeek FUN60 PRO/Ultra/MAX, Attack Shark X65PRO/X85PRO)",
    },
    DeviceEntry {
        vid: VID,
        pid: 0x502D,
        max_speed: MAX_SPEED_GEN2,
        has_gen2_battery: true,
        note: "gen2 ry5088 (MonsGeek FUN60 PRO/Ultra/MAX, Attack Shark X65HE/X85)",
    },
    DeviceEntry {
        vid: VID,
        pid: 0x502F,
        max_speed: MAX_SPEED_GEN2,
        has_gen2_battery: true,
        note: "gen2 ry5088 (MonsGeek FUN60 PRO/Ultra/MAX, Attack Shark X65PRO)",
    },
    DeviceEntry {
        vid: VID,
        pid: 0x5030,
        max_speed: MAX_SPEED_GEN2,
        has_gen2_battery: true,
        note: "gen2 ry5088 (MonsGeek FUN60 PRO/Ultra/MAX, MonsGeek M1 V5 HE wired)",
    },
];

/// Look up a supported VID:PID in [`DEVICES`].
pub fn lookup_device(vid: u16, pid: u16) -> Option<&'static DeviceEntry> {
    DEVICES.iter().find(|d| d.vid == vid && d.pid == pid)
}

/// `[rongyuan]` section of `config.toml`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RongyuanConfig {
    /// VID:PIDs whose firmware swaps the LEDPARAM colour-source nibble (`0x08` fixed, `0x07` rainbow).
    pub swap_color_flag: BTreeSet<(u16, u16)>,
}

impl RongyuanConfig {
    /// Whether `(vid, pid)` should swap the fixed/rainbow colour-source nibble.
    pub fn swaps_color_flag(&self, vid: u16, pid: u16) -> bool {
        self.swap_color_flag.contains(&(vid, pid))
    }
}

/// Parse a USB `"<vid>:<pid>"` string (four hex digits each, any case, whitespace trimmed).
pub fn parse_vid_pid(text: &str) -> Result<(u16, u16)> {
    let bad = || {
        Error::invalid_params(format!("'{text}' is not a USB VID:PID"))
            .with_hint("Write it as \"<vid>:<pid>\" in hex, e.g. \"3151:4015\".")
    };
    let (v, p) = text.trim().split_once(':').ok_or_else(bad)?;
    let hex = |s: &str| {
        if s.len() == 4 && s.bytes().all(|b| b.is_ascii_hexdigit()) {
            u16::from_str_radix(s, 16).map_err(|_| bad())
        } else {
            Err(bad())
        }
    };
    Ok((hex(v)?, hex(p)?))
}

/// Default static detector registered in [`super::CODE_DETECTORS`].
pub static DETECTOR: RongyuanDetector = RongyuanDetector::new();

/// Passive detector for Rongyuan / YZW vendor-collection keyboards.
pub struct RongyuanDetector {
    config: RongyuanConfig,
}

impl RongyuanDetector {
    /// Construct a detector with default (empty) configuration.
    pub const fn new() -> Self {
        Self {
            config: RongyuanConfig {
                swap_color_flag: BTreeSet::new(),
            },
        }
    }

    /// Construct a detector with configured `[rongyuan]` overrides.
    pub fn with_config(config: RongyuanConfig) -> Self {
        Self { config }
    }

    /// Active driver configuration.
    pub fn config(&self) -> &RongyuanConfig {
        &self.config
    }
}

impl Default for RongyuanDetector {
    fn default() -> Self {
        Self::new()
    }
}

fn hid(c: &Candidate) -> Option<&HidCandidate> {
    #[allow(unreachable_patterns)]
    match c {
        Candidate::Hid(h) => Some(h),
        _ => None,
    }
}

/// The Rongyuan vendor configuration collection (`usage_page = 0xFFFF`, `usage = 0x0002`), if any.
pub fn vendor_interface(h: &HidCandidate) -> Option<&HidInterface> {
    h.interfaces
        .iter()
        .find(|i| i.usage_page == USAGE_PAGE && i.usage == USAGE)
}

impl Detector for RongyuanDetector {
    fn name(&self) -> &'static str {
        DRIVER
    }

    fn stability(&self) -> Stability {
        Stability::Experimental
    }

    fn matches(&self, c: &Candidate) -> bool {
        hid(c)
            .is_some_and(|h| lookup_device(h.vid, h.pid).is_some() && vendor_interface(h).is_some())
    }

    fn identify(&self, c: &Candidate) -> Option<DeviceId> {
        hid(c).map(|h| h.id.clone())
    }

    fn open(&self, c: &Candidate) -> Result<Box<dyn Device>> {
        let h = hid(c).ok_or_else(|| Error::internal("rongyuan_keyboard: not a HID candidate"))?;
        open_hid(h, &self.config)
    }
}

#[cfg(windows)]
fn open_hid(h: &HidCandidate, config: &RongyuanConfig) -> Result<Box<dyn Device>> {
    let entry = lookup_device(h.vid, h.pid).ok_or_else(|| {
        Error::unsupported(format!(
            "{}: {:04x}:{:04x} is not in the Rongyuan device table",
            h.id, h.vid, h.pid
        ))
        .with_reason("unsupported")
    })?;
    let iface = vendor_interface(h).ok_or_else(|| {
        Error::unsupported(format!(
            "{} has no Rongyuan vendor collection (0xFFFF:0x0002)",
            h.id
        ))
        .with_reason("unsupported")
    })?;
    let what = format!("Rongyuan interface of {}", h.id);
    let transport = super::transport::open_interface(&iface.path, &what)?;
    match transport.report_descriptor() {
        Ok(bytes) => {
            let desc = super::descriptor::ReportDescriptor::parse(&bytes);
            if !desc.reports.is_empty() && !protocol::has_feature_64(&desc) {
                return Err(Error::unsupported(format!(
                    "{}: vendor collection does not declare a 64-byte feature report (id 0)",
                    h.id
                ))
                .with_reason("unsupported")
                .with_hint(
                    "the 0xFFFF:0x0002 collection lacks a 64-byte feature report; nothing was sent",
                ));
            }
        }
        Err(error) => {
            tracing::debug!(
                device_id = %h.id,
                bus = "hid",
                driver = DRIVER,
                %error,
                "report descriptor unavailable; proceeding to 0x8F identify"
            );
        }
    }
    let dev = RongyuanDevice::open(Box::new(transport), h, entry, config)?;
    Ok(Box::new(dev))
}

#[cfg(not(windows))]
fn open_hid(h: &HidCandidate, _config: &RongyuanConfig) -> Result<Box<dyn Device>> {
    Err(Error::unsupported(format!(
        "HID devices are not supported on this OS ({})",
        h.id
    ))
    .with_reason("unsupported")
    .with_hint("rongyuan_keyboard is only supported on Windows"))
}

/// An opened Rongyuan / YZW keyboard.
pub struct RongyuanDevice {
    info: DeviceInfo,
    transport: Box<dyn Transport>,
    led_config: LedConfig,
    has_gen2_battery: bool,
    reply_delay: Duration,
    closed: bool,
}

impl RongyuanDevice {
    /// Run the `0x8F` identify handshake and build the device.
    pub fn open(
        transport: Box<dyn Transport>,
        h: &HidCandidate,
        entry: &DeviceEntry,
        config: &RongyuanConfig,
    ) -> Result<Self> {
        Self::open_with_delay(transport, h, entry, config, REPLY_DELAY)
    }

    /// Same as [`RongyuanDevice::open`], with a custom reply delay (used by tests).
    pub fn open_with_delay(
        mut transport: Box<dyn Transport>,
        h: &HidCandidate,
        entry: &DeviceEntry,
        config: &RongyuanConfig,
        reply_delay: Duration,
    ) -> Result<Self> {
        let model_id = protocol::identify(transport.as_mut(), reply_delay).map_err(|e| {
            let mut out = Error::new(e.code(), format!("{}: {}", h.id, e.message()));
            if let Some(reason) = e.reason() {
                out = out.with_reason(reason);
            }
            if let Some(hint) = e.hint() {
                out = out.with_hint(hint);
            }
            out
        })?;

        let mut properties = Vec::new();
        if entry.has_gen2_battery {
            properties.push(
                PropertySpec::number(
                    ids::BATTERY_LEVEL,
                    PropertyGroup::Battery,
                    "Battery",
                    0.0,
                    100.0,
                )
                .with_unit(PropertyUnit::Percent)
                .volatile(),
            );
            properties.push(
                PropertySpec::boolean(ids::BATTERY_CHARGING, PropertyGroup::Battery, "Charging")
                    .volatile(),
            );
        }

        let mut caps = Caps::default();
        caps.direct = false;
        caps.per_led = false;
        caps.hardware_modes = true;
        caps.hardware_brightness = false;
        caps.resizable_zones = false;
        caps.save_to_flash = false;
        caps.output_format = OutputFormat::Rgb;

        let model = format!("model 0x{model_id:08x}");
        let info = DeviceInfo {
            id: h.id.clone(),
            kind: DeviceKind::Keyboard,
            vendor: VENDOR.to_owned(),
            name: DISPLAY_NAME.to_owned(),
            location: format!("HID: {}", h.location),
            serial: h.serial.clone(),
            zones: vec![Zone::single("Keyboard")?],
            modes: protocol::mode_infos(),
            caps,
            min_frame_interval: MIN_FRAME_INTERVAL,
            keepalive_interval: None,
            model: Some(model.clone()),
            firmware_version: None,
            properties,
        };
        info.validate()?;

        let led_config = LedConfig {
            max_speed: entry.max_speed,
            swap_color_flag: config.swaps_color_flag(h.vid, h.pid),
        };
        tracing::info!(
            device_id = %h.id,
            bus = "hid",
            driver = DRIVER,
            model = %model,
            swap_color_flag = led_config.swap_color_flag,
            battery = entry.has_gen2_battery,
            "Rongyuan keyboard opened"
        );
        Ok(Self {
            info,
            transport,
            led_config,
            has_gen2_battery: entry.has_gen2_battery,
            reply_delay,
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

impl Device for RongyuanDevice {
    fn info(&self) -> &DeviceInfo {
        &self.info
    }

    fn set_mode(&mut self, index: usize, settings: &ModeSettings) -> Result<()> {
        self.check_open()?;
        let mode_info = self.info.modes.get(index).ok_or_else(|| {
            Error::not_found(format!(
                "mode index {index} not found on device '{}'",
                self.info.id
            ))
        })?;
        mode_info.params.validate(settings)?;
        let mode_def = &MODES[index];
        protocol::send_ledparam(self.transport.as_mut(), mode_def, settings, self.led_config)?;
        tracing::debug!(
            device_id = %self.info.id,
            bus = "hid",
            driver = DRIVER,
            mode = mode_def.name,
            wire_mode = mode_def.wire_id,
            "LEDPARAM mode sent"
        );
        Ok(())
    }

    fn write_frame(&mut self, _frame: Frame<'_>) -> Result<()> {
        self.check_open()?;
        Err(Error::unsupported(format!(
            "device '{}' has no direct mode; use a hardware mode",
            self.info.id
        )))
    }

    fn save_to_flash(&mut self) -> Result<()> {
        Err(Error::unsupported(format!(
            "device '{}' does not expose explicit save_to_flash",
            self.info.id
        )))
    }

    fn read_properties(&mut self, wanted: &[&str]) -> Result<Vec<(String, ParamValue)>> {
        self.check_open()?;
        if !self.has_gen2_battery {
            return Ok(Vec::new());
        }
        let wants_level = wanted.contains(&ids::BATTERY_LEVEL);
        let wants_charging = wanted.contains(&ids::BATTERY_CHARGING);
        if !wants_level && !wants_charging {
            return Ok(Vec::new());
        }
        let Some(reading) = protocol::read_battery(self.transport.as_mut(), self.reply_delay)?
        else {
            tracing::debug!(
                device_id = %self.info.id,
                bus = "hid",
                driver = DRIVER,
                "battery 0x82 reply unavailable or invalid"
            );
            return Ok(Vec::new());
        };
        let mut out = Vec::new();
        if wants_level {
            out.push((
                ids::BATTERY_LEVEL.to_owned(),
                ParamValue::Number(f64::from(reading.percent)),
            ));
        }
        if wants_charging {
            out.push((
                ids::BATTERY_CHARGING.to_owned(),
                ParamValue::Bool(reading.charging),
            ));
        }
        Ok(out)
    }

    fn property_poll_interval(&self) -> Option<Duration> {
        self.has_gen2_battery.then_some(BATTERY_POLL_INTERVAL)
    }

    fn close(&mut self) -> Result<()> {
        if !self.closed {
            self.closed = true;
            tracing::info!(
                device_id = %self.info.id,
                bus = "hid",
                driver = DRIVER,
                "Rongyuan keyboard released"
            );
        }
        Ok(())
    }
}
