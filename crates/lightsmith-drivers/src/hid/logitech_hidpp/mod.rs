// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! Logitech HID++ 2.0 devices (VID `0x046D`, long-report collection), openspec change
//! add-broad-device-support, design D6. Experimental.
//!
//! The device index is found with a Root ping (`0xFF`, then `0x01` for the first device of
//! a receiver); feature indices are looked up once at open. Colour zones come from 0x8070
//! (or 0x8071) and are set with volatile "fixed colour" effects; the battery (0x1004 or
//! 0x1000) and the current DPI (0x2201) are read-only properties. Nothing is restored at
//! close: the volatile colour stays until the device resets or other software sets it.
//!
//! Protocol notes: docs/protocols/logitech.md

pub mod session;

use std::time::Duration;

use lightsmith_core::property::ids;
use lightsmith_core::{
    Caps, DeviceId, DeviceInfo, DeviceKind, Error, ModeInfo, ModeParams, ModeSettings,
    OutputFormat, ParamValue, PropertyGroup, PropertySpec, PropertyUnit, Result, Rgb, Zone,
};

use super::{HidCandidate, HidInterface};
use crate::transport::Transport;
use crate::{Candidate, Detector, Device, Frame, Stability, check_frame_len};
use session::{Battery, Features, Lighting};

/// Driver name.
pub const DRIVER: &str = "logitech_hidpp";
/// Logitech USB vendor id.
pub const VID: u16 = 0x046D;
/// Each zone write waits for its reply; wireless round trips take several milliseconds.
pub const MIN_FRAME_INTERVAL: Duration = Duration::from_millis(100);
/// Battery poll interval while a client watches properties.
pub const POLL_INTERVAL: Duration = Duration::from_secs(30);

/// HID++ long-report collections: (usage page, usage).
const LONG_COLLECTIONS: [(u16, u16); 2] = [(0xFF00, 0x0002), (0xFF43, 0x0202)];

/// The Logitech HID++ detector.
pub static DETECTOR: LogitechHidppDetector = LogitechHidppDetector;

/// Claims Logitech candidates with a HID++ long-report collection.
pub struct LogitechHidppDetector;

fn hid(c: &Candidate) -> Option<&HidCandidate> {
    #[allow(unreachable_patterns)]
    match c {
        Candidate::Hid(h) => Some(h),
        _ => None,
    }
}

/// The HID++ long-report collection of `h`, if any.
pub fn long_interface(h: &HidCandidate) -> Option<&HidInterface> {
    LONG_COLLECTIONS.iter().find_map(|&(page, usage)| {
        h.interfaces
            .iter()
            .find(|i| i.usage_page == page && i.usage == usage)
    })
}

/// Device kind from the candidate's HID collections: mouse if it has a generic-desktop
/// mouse collection, else keyboard if it has a keyboard collection, else other.
pub fn kind_from_usages(h: &HidCandidate) -> DeviceKind {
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
        hid(c).is_some_and(|h| h.vid == VID && long_interface(h).is_some())
    }

    fn identify(&self, c: &Candidate) -> Option<DeviceId> {
        hid(c).map(|h| h.id.clone())
    }

    fn open(&self, c: &Candidate) -> Result<Box<dyn Device>> {
        let h = hid(c).ok_or_else(|| Error::internal("logitech_hidpp: not a HID candidate"))?;
        open_hid(h)
    }
}

#[cfg(windows)]
fn open_hid(h: &HidCandidate) -> Result<Box<dyn Device>> {
    let iface = long_interface(h).ok_or_else(|| {
        Error::unsupported(format!("{} has no HID++ long-report collection", h.id))
            .with_reason("unsupported")
    })?;
    let what = format!("HID++ interface of {}", h.id);
    let transport = super::transport::open_interface(&iface.path, &what)?;
    let device = HidppDevice::open(Box::new(transport), &Meta::from_candidate(h))?;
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

/// Enumeration data the device is built from.
#[derive(Debug, Clone)]
pub struct Meta {
    pub id: DeviceId,
    pub vid: u16,
    pub pid: u16,
    pub product: Option<String>,
    pub location: String,
    pub serial: Option<String>,
    pub kind: DeviceKind,
}

impl Meta {
    pub fn from_candidate(h: &HidCandidate) -> Self {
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
pub struct HidppDevice {
    info: DeviceInfo,
    transport: Box<dyn Transport>,
    index: u8,
    lighting: Option<Lighting>,
    battery: Option<Battery>,
    dpi_index: u8,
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
    /// Run the open sequence (Root ping, feature lookup, zone / battery discovery; reads
    /// only) and build the device.
    pub fn open(mut transport: Box<dyn Transport>, meta: &Meta) -> Result<Self> {
        let t = transport.as_mut();
        let index = session::find_device_index(t)?;
        let features = Features::lookup(t, index)?;
        let lighting = Lighting::discover(t, index, &features)?.filter(|l| !l.zones.is_empty());
        let battery = Battery::detect(t, index, &features)?;
        if lighting.is_none() && battery.is_none() {
            return Err(Error::unsupported(format!(
                "{}: HID++ device has no colour LED or battery feature",
                meta.id
            )));
        }

        let mut kind = meta.kind;
        let mut name = None;
        if features.device_name != 0 {
            if let Some(k) = session::read_device_type(t, index, features.device_name)
                .ok()
                .and_then(kind_from_type)
            {
                kind = k;
            }
            name = session::read_name(t, index, features.device_name)
                .ok()
                .filter(|n| !n.is_empty());
        }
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
        if features.adjustable_dpi != 0 {
            properties.push(
                PropertySpec::number(
                    ids::POINTER_DPI,
                    PropertyGroup::Pointer,
                    "Pointer speed",
                    0.0,
                    65535.0,
                )
                .with_unit(PropertyUnit::Dpi),
            );
        }

        let zones = lighting
            .as_ref()
            .map(zone_names)
            .unwrap_or_default()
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
        let info = DeviceInfo {
            id: meta.id.clone(),
            kind,
            vendor: "Logitech".into(),
            // Behind a receiver the VID/PID name the receiver, not the device.
            model: receiver.then(|| name.clone()),
            name,
            location,
            serial: meta.serial.clone(),
            zones,
            modes,
            caps,
            min_frame_interval: MIN_FRAME_INTERVAL,
            keepalive_interval: None,
            firmware_version: None,
            properties,
        };
        info.validate()?;
        tracing::info!(
            device_id = %meta.id,
            bus = "hid",
            driver = DRIVER,
            index,
            zones = info.zones.len(),
            battery = battery.is_some(),
            "HID++ device opened"
        );
        let last = vec![None; info.zones.len()];
        Ok(Self {
            info,
            transport,
            index,
            lighting,
            battery,
            dpi_index: features.adjustable_dpi,
            last,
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

impl Device for HidppDevice {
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
        let Frame::Rgb(colors) = frame else {
            return Err(Error::invalid_params("HID++ devices take RGB frames"));
        };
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
            "device '{}' never saves to flash: Lightsmith only sends volatile HID++ lighting calls",
            self.info.id
        )))
    }

    fn read_properties(&mut self, wanted: &[&str]) -> Result<Vec<(String, ParamValue)>> {
        self.check_open()?;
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
        if self.dpi_index != 0
            && wants(ids::POINTER_DPI)
            && let Some(dpi) = session::read_dpi(t, self.index, self.dpi_index)?
        {
            out.push((
                ids::POINTER_DPI.to_owned(),
                ParamValue::Number(f64::from(dpi)),
            ));
        }
        Ok(out)
    }

    fn property_poll_interval(&self) -> Option<Duration> {
        self.battery.is_some().then_some(POLL_INTERVAL)
    }

    fn close(&mut self) -> Result<()> {
        if !self.closed {
            self.closed = true;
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
mod tests {
    use super::session::{INDEX_DIRECT, encode};
    use super::*;
    use crate::transport::{RecordingTransport, TransportOp};
    use std::sync::{Arc, Mutex};

    /// Shares the recording with the test after the device takes the transport.
    struct Shared(Arc<Mutex<RecordingTransport>>);

    impl Transport for Shared {
        fn write(&mut self, data: &[u8]) -> Result<usize> {
            self.0.lock().expect("lock").write(data)
        }
        fn send_feature_report(&mut self, data: &[u8]) -> Result<()> {
            self.0.lock().expect("lock").send_feature_report(data)
        }
        fn get_feature_report(&mut self, buf: &mut [u8]) -> Result<usize> {
            self.0.lock().expect("lock").get_feature_report(buf)
        }
        fn read_timeout(&mut self, buf: &mut [u8], timeout: Duration) -> Result<usize> {
            self.0.lock().expect("lock").read_timeout(buf, timeout)
        }
    }

    fn reply(index: u8, function: u8, params: &[u8]) -> Vec<u8> {
        encode(INDEX_DIRECT, index, function, params).to_vec()
    }

    fn meta() -> Meta {
        Meta {
            id: DeviceId::new("hid", VID, 0xC08B, "test").expect("id"),
            vid: VID,
            pid: 0xC08B,
            product: Some("Gaming Mouse".into()),
            location: "port".into(),
            serial: None,
            kind: DeviceKind::Mouse,
        }
    }

    /// Root ping + feature lookups (name absent, 1000 battery absent, ...).
    fn open_reads(features: [u8; 7]) -> Vec<Vec<u8>> {
        let mut r = vec![reply(0x00, 1, &[4, 2, 0x5A])];
        r.extend(features.iter().map(|&i| reply(0x00, 0, &[i])));
        r
    }

    #[test]
    fn mouse_with_two_8070_zones() {
        // Features: name, 1000, 1001, 1004, 2201, 8070, 8071.
        let mut reads = open_reads([0, 0, 0, 0, 0x09, 0x0B, 0]);
        reads.extend([
            reply(0x0B, 0, &[2]),
            reply(0x0B, 1, &[0, 0x00, 0x01, 2]),
            reply(0x0B, 2, &[0, 0, 0x00, 0x00]),
            reply(0x0B, 2, &[0, 1, 0x00, 0x01]),
            reply(0x0B, 1, &[1, 0x00, 0x02, 2]),
            reply(0x0B, 2, &[1, 0, 0x00, 0x00]),
            reply(0x0B, 2, &[1, 1, 0x00, 0x01]),
        ]);
        let rec = Arc::new(Mutex::new(RecordingTransport::with_reads(reads)));
        let mut dev = HidppDevice::open(Box::new(Shared(rec.clone())), &meta()).expect("open");
        let names: Vec<&str> = dev.info().zones.iter().map(Zone::name).collect();
        assert_eq!(names, ["Primary", "Logo"]);
        assert_eq!(dev.info().modes[0].name, "Direct");
        assert_eq!(dev.info().kind, DeviceKind::Mouse);
        assert_eq!(dev.property_poll_interval(), None);
        let props: Vec<String> = dev.properties().into_iter().map(|p| p.id).collect();
        assert_eq!(props, [ids::POINTER_DPI]);

        let red = Rgb { r: 255, g: 0, b: 0 };
        let blue = Rgb { r: 0, g: 0, b: 255 };
        {
            let mut t = rec.lock().expect("lock");
            t.clear();
            t.push_read(reply(0x0B, 3, &[0]));
            t.push_read(reply(0x0B, 3, &[1]));
        }
        dev.write_frame(Frame::Rgb(&[red, blue])).expect("frame");
        dev.write_frame(Frame::Rgb(&[red, blue]))
            .expect("unchanged");
        let ops = rec.lock().expect("lock").take_ops();
        let writes: Vec<Vec<u8>> = ops
            .into_iter()
            .filter_map(|op| match op {
                TransportOp::Write(b) => Some(b),
                _ => None,
            })
            .collect();
        assert_eq!(
            writes,
            vec![
                vec![
                    0x11, 0xFF, 0x0B, 0x3A, 0, 1, 255, 0, 0, 0x02, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0
                ],
                vec![
                    0x11, 0xFF, 0x0B, 0x3A, 1, 1, 0, 0, 255, 0x02, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0
                ],
            ]
        );
        dev.close().expect("close");
    }

    #[test]
    fn battery_only_device_reads_properties() {
        // Features: name, 1000, 1001, 1004, 2201, 8070, 8071.
        let mut reads = open_reads([0, 0x05, 0, 0x06, 0, 0, 0]);
        reads.push(reply(0x06, 0, &[0x0F, 0x02]));
        let rec = Arc::new(Mutex::new(RecordingTransport::with_reads(reads)));
        let mut dev = HidppDevice::open(Box::new(Shared(rec.clone())), &meta()).expect("open");
        assert!(dev.info().zones.is_empty());
        assert_eq!(dev.property_poll_interval(), Some(POLL_INTERVAL));
        rec.lock()
            .expect("lock")
            .push_read(reply(0x06, 1, &[42, 0x04, 0, 0]));
        let values = dev
            .read_properties(&[ids::BATTERY_LEVEL, ids::BATTERY_CHARGING])
            .expect("read");
        assert_eq!(
            values,
            vec![
                (ids::BATTERY_LEVEL.to_owned(), ParamValue::Number(42.0)),
                (ids::BATTERY_CHARGING.to_owned(), ParamValue::Bool(false)),
            ]
        );
    }

    #[test]
    fn nothing_useful_is_not_published() {
        let reads = open_reads([0, 0, 0x07, 0, 0x09, 0, 0]);
        let rec = Arc::new(Mutex::new(RecordingTransport::with_reads(reads)));
        let e = HidppDevice::open(Box::new(Shared(rec)), &meta())
            .err()
            .expect("not published");
        assert_eq!(e.reason(), None);
        assert_eq!(crate::classify_open_error(&e), None);
    }
}
