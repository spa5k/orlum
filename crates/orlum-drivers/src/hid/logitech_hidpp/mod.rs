// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Logitech HID++ 2.0 devices (VID `0x046D`, long-report collection), openspec change
//! add-broad-device-support, design D6. Experimental.
//!
//! The device index is found with a Root ping (`0xFF`, then `0x01` for the first device of
//! a Lightspeed receiver, up to `0x06` for a Unifying or Bolt one); feature indices are looked
//! up once at open. Colour zones come from 0x8070 (or 0x8071) and are set with volatile "fixed
//! colour" effects after software takes over the lights; closing gives them back. The battery
//! is read-only; everything else a device can change is in [`settings`].
//!
//! Protocol notes: docs/protocols/logitech.md

#[cfg(test)]
pub(crate) mod fake;
pub(crate) mod session;
pub(crate) mod settings;

use std::time::Duration;

use orlum_core::property::ids;
use orlum_core::{
    Caps, DeviceId, DeviceInfo, DeviceKind, Error, ModeInfo, ModeParams, ModeSettings,
    OutputFormat, ParamValue, PropertyGroup, PropertySpec, PropertyUnit, Result, Rgb, Zone,
};

use super::{HidCandidate, HidInterface};
use crate::hid::open_device;
use crate::transport::Transport;
use crate::{Candidate, Detector, Device, Frame, Stability, check_frame_len, ensure_open};
use session::{Battery, Features, Lighting};
use settings::{Link, Settings};

/// Driver name.
pub(crate) const DRIVER: &str = "logitech_hidpp";
/// Logitech USB vendor id.
pub(crate) const VID: u16 = 0x046D;
/// Each zone write waits for its reply; wireless round trips take several milliseconds.
pub(crate) const MIN_FRAME_INTERVAL: Duration = Duration::from_millis(100);
/// Battery poll interval while a client watches properties.
pub(crate) const POLL_INTERVAL: Duration = Duration::from_secs(30);

/// HID++ long-report collections: (usage page, usage).
const LONG_COLLECTIONS: [(u16, u16); 2] = [(0xFF00, 0x0002), (0xFF43, 0x0202)];

/// The Logitech HID++ detector.
pub(crate) static DETECTOR: LogitechHidppDetector = LogitechHidppDetector;

/// Claims Logitech candidates with a HID++ long-report collection.
pub(crate) struct LogitechHidppDetector;

/// The HID++ long-report collection of `h`, if any.
pub(crate) fn long_interface(h: &HidCandidate) -> Option<&HidInterface> {
    LONG_COLLECTIONS.iter().find_map(|&(page, usage)| {
        h.interfaces
            .iter()
            .find(|i| i.usage_page == page && i.usage == usage)
    })
}

/// Device kind from the candidate's HID collections: mouse if it has a generic-desktop
/// mouse collection, else keyboard if it has a keyboard collection, else other.
pub(crate) fn kind_from_usages(h: &HidCandidate) -> DeviceKind {
    let has = |usage: u16| {
        h.interfaces
            .iter()
            .any(|i| i.usage_page == 0x0001 && i.usage == usage)
    };
    if has(0x02) {
        DeviceKind::Mouse
    } else if has(0x06) {
        DeviceKind::Keyboard
    } else {
        DeviceKind::Other
    }
}

/// Device kind from feature 0x0005 getDeviceType.
fn kind_from_type(device_type: u8) -> Option<DeviceKind> {
    match device_type {
        0 => Some(DeviceKind::Keyboard),
        3..=5 => Some(DeviceKind::Mouse),
        8 => Some(DeviceKind::Headset),
        _ => None,
    }
}

impl Detector for LogitechHidppDetector {
    fn name(&self) -> &'static str {
        DRIVER
    }

    fn stability(&self) -> Stability {
        Stability::Experimental
    }

    fn matches(&self, c: &Candidate) -> bool {
        c.as_hid()
            .is_some_and(|h| h.vid == VID && long_interface(h).is_some())
    }

    fn identify(&self, c: &Candidate) -> Option<DeviceId> {
        c.as_hid().map(|h| h.id.clone())
    }

    fn open(&self, c: &Candidate) -> Result<Box<dyn Device>> {
        let h = c
            .as_hid()
            .ok_or_else(|| Error::internal("logitech_hidpp: not a HID candidate"))?;
        let iface = long_interface(h).ok_or_else(|| {
            Error::unsupported(format!("{} has no HID++ long-report collection", h.id))
                .with_reason(orlum_core::reason::UNSUPPORTED)
        })?;
        let transport = open_device(h, iface, "HID++")?;
        let device = HidppDevice::open(Box::new(transport), &Meta::from_candidate(h))?;
        Ok(Box::new(device))
    }
}

/// Enumeration data the device is built from.
#[derive(Debug, Clone)]
pub(crate) struct Meta {
    pub id: DeviceId,
    pub vid: u16,
    pub pid: u16,
    pub product: Option<String>,
    pub location: String,
    pub serial: Option<String>,
    pub kind: DeviceKind,
}

impl Meta {
    pub(crate) fn from_candidate(h: &HidCandidate) -> Self {
        Self {
            id: h.id.clone(),
            vid: h.vid,
            pid: h.pid,
            product: h.product.clone().filter(|s| !s.trim().is_empty()),
            location: h.location.clone(),
            serial: h.serial.clone(),
            kind: kind_from_usages(h),
        }
    }
}

/// An opened HID++ 2.0 device.
pub(crate) struct HidppDevice {
    info: DeviceInfo,
    transport: Box<dyn Transport>,
    index: u8,
    lighting: Option<Lighting>,
    battery: Option<Battery>,
    settings: Settings,
    /// Software controls the lights now.
    claimed: bool,
    /// Last colour set per zone (skip unchanged zones).
    last: Vec<Option<Rgb>>,
    closed: bool,
}

fn zone_names(lighting: &Lighting) -> Vec<String> {
    let mut names: Vec<String> = Vec::with_capacity(lighting.zones.len());
    for (i, z) in lighting.zones.iter().enumerate() {
        let n = i + 1;
        let base = session::location_name(z.location).unwrap_or_else(|| format!("Zone {n}"));
        let name = if names.contains(&base) {
            format!("{base} {n}")
        } else {
            base
        };
        names.push(name);
    }
    names
}

impl HidppDevice {
    /// Run the open sequence (Root ping, feature lookup, zones, battery, settings; reads only) and build the device.
    pub(crate) fn open(mut transport: Box<dyn Transport>, meta: &Meta) -> Result<Self> {
        let t = transport.as_mut();
        let index = session::find_device_index(t, session::device_indices(meta.pid))?;
        let features = Features::lookup(t, index)?;
        let lighting = Lighting::discover(t, index, features)?.filter(|l| !l.zones.is_empty());
        let battery = Battery::detect(t, index, features)?;
        let settings = Settings::discover(&mut Link { t, device: index })?;
        if lighting.is_none() && battery.is_none() && settings.is_empty() {
            return Err(Error::unsupported(format!(
                "{}: HID++ device has no lights, battery or settings Orlum knows",
                meta.id
            )));
        }

        let mut kind = meta.kind;
        let name = if features.device_name == 0 {
            None
        } else {
            if let Some(k) = session::read_device_type(t, index, features.device_name)
                .ok()
                .and_then(kind_from_type)
            {
                kind = k;
            }
            session::read_name(t, index, features.device_name)
                .ok()
                .filter(|n| !n.is_empty())
        };
        let name = name
            .or_else(|| meta.product.clone())
            .unwrap_or_else(|| format!("Logitech device {:04x}:{:04x}", meta.vid, meta.pid));

        let mut properties = Vec::new();
        if let Some(b) = &battery {
            if b.has_level() {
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
            }
            properties.push(
                PropertySpec::boolean(ids::BATTERY_CHARGING, PropertyGroup::Battery, "Charging")
                    .volatile(),
            );
        }
        properties.extend(settings.specs().cloned());

        let zones = lighting
            .as_ref()
            .map_or_default(zone_names)
            .into_iter()
            .map(Zone::single)
            .collect::<Result<Vec<_>>>()?;
        let mut caps = Caps::default();
        caps.direct = !zones.is_empty();
        caps.per_led = zones.len() > 1;
        caps.hardware_brightness = false;
        caps.resizable_zones = false;
        caps.save_to_flash = false;
        caps.hardware_modes = false;
        caps.output_format = OutputFormat::Rgb;
        let modes = if zones.is_empty() {
            Vec::new()
        } else {
            vec![ModeInfo::new("Direct", ModeParams::default())]
        };
        let receiver = index != session::INDEX_DIRECT;
        let location = if receiver {
            format!("HID: {} (receiver slot {index})", meta.location)
        } else {
            format!("HID: {}", meta.location)
        };
        // Behind a receiver the VID/PID name the receiver, not the device.
        let model = receiver.then(|| name.clone());
        let info = DeviceInfo::new(meta.id.clone(), kind, "Logitech", name, location)
            .with_model(model)
            .with_serial(meta.serial.clone())
            .with_zones(zones)
            .with_modes(modes)
            .with_caps(caps)
            .with_min_frame_interval(MIN_FRAME_INTERVAL)
            .with_properties(properties);
        info.validate()?;
        tracing::info!(
            device_id = %meta.id,
            bus = "hid",
            driver = DRIVER,
            index,
            zones = info.zones.len(),
            battery = battery.is_some(),
            properties = info.properties.len(),
            "HID++ device opened"
        );
        let last = vec![None; info.zones.len()];
        Ok(Self {
            info,
            transport,
            index,
            lighting,
            battery,
            settings,
            claimed: false,
            last,
            closed: false,
        })
    }
}

impl HidppDevice {
    /// Take over the lights before the first colour. A device that refuses gets the colour
    /// anyway: some show it without.
    fn claim_lights(&mut self) {
        let Some(lighting) = self.lighting.as_ref().filter(|l| l.needs_claim) else {
            return;
        };
        if self.claimed {
            return;
        }
        self.claimed = true;
        if let Err(error) = lighting.claim(self.transport.as_mut(), self.index, true) {
            tracing::warn!(
                device_id = %self.info.id,
                bus = "hid",
                driver = DRIVER,
                %error,
                "the device did not hand over its lights"
            );
        }
    }
}

impl Device for HidppDevice {
    fn info(&self) -> &DeviceInfo {
        &self.info
    }

    fn set_mode(&mut self, index: usize, settings: &ModeSettings) -> Result<()> {
        ensure_open(self.closed, &self.info.id)?;
        let mode = self.info.modes.get(index).ok_or_else(|| {
            Error::not_found(format!(
                "mode index {index} not found on device '{}'",
                self.info.id
            ))
        })?;
        mode.params.validate(settings)
    }

    fn write_frame(&mut self, frame: Frame<'_>) -> Result<()> {
        ensure_open(self.closed, &self.info.id)?;
        check_frame_len(&self.info, &frame)?;
        let Frame::Rgb(colors) = frame else {
            return Err(Error::invalid_params("HID++ devices take RGB frames"));
        };
        self.claim_lights();
        let Some(lighting) = &self.lighting else {
            return Ok(());
        };
        for (zone, &color) in colors.iter().enumerate() {
            if self.last[zone] == Some(color) {
                continue;
            }
            lighting
                .set_color(self.transport.as_mut(), self.index, zone, color)
                .map_err(|e| {
                    let msg = format!("{}: {}", self.info.id, e.message());
                    Error::new(e.code(), msg)
                })?;
            self.last[zone] = Some(color);
        }
        Ok(())
    }

    fn save_to_flash(&mut self) -> Result<()> {
        Err(Error::unsupported(format!(
            "device '{}' never saves to flash: Orlum only sends volatile HID++ lighting calls",
            self.info.id
        )))
    }

    fn read_properties(&mut self, wanted: &[&str]) -> Result<Vec<(String, ParamValue)>> {
        ensure_open(self.closed, &self.info.id)?;
        let mut out = Vec::new();
        let t = self.transport.as_mut();
        let wants = |id: &str| wanted.contains(&id);
        if let Some(b) = &self.battery
            && (wants(ids::BATTERY_LEVEL) || wants(ids::BATTERY_CHARGING))
            && let Some(r) = b.read(t, self.index)?
        {
            if let Some(level) = r.level.filter(|_| wants(ids::BATTERY_LEVEL)) {
                out.push((
                    ids::BATTERY_LEVEL.to_owned(),
                    ParamValue::Number(f64::from(level)),
                ));
            }
            if wants(ids::BATTERY_CHARGING) {
                out.push((
                    ids::BATTERY_CHARGING.to_owned(),
                    ParamValue::Bool(r.charging),
                ));
            }
        }
        let device = self.index;
        out.extend(self.settings.read(&mut Link { t, device }, wanted));
        Ok(out)
    }

    fn write_properties(&mut self, values: &[(String, ParamValue)]) -> Result<()> {
        ensure_open(self.closed, &self.info.id)?;
        let mut link = Link {
            t: self.transport.as_mut(),
            device: self.index,
        };
        self.settings.write(&mut link, values)
    }

    fn property_poll_interval(&self) -> Option<Duration> {
        self.battery.is_some().then_some(POLL_INTERVAL)
    }

    fn close(&mut self) -> Result<()> {
        if !self.closed {
            self.closed = true;
            if self.claimed
                && let Some(lighting) = &self.lighting
                && let Err(error) = lighting.claim(self.transport.as_mut(), self.index, false)
            {
                tracing::debug!(
                    device_id = %self.info.id,
                    bus = "hid",
                    driver = DRIVER,
                    %error,
                    "the device did not take its lights back"
                );
            }
            tracing::info!(
                device_id = %self.info.id,
                bus = "hid",
                driver = DRIVER,
                "HID++ device released"
            );
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
