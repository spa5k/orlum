// SPDX-License-Identifier: GPL-3.0-or-later
//! Generic HID LampArray driver (HID Usage Tables, "Lighting and Illumination" page 0x59),
//! design D7. Implemented from the public usage tables; report ids and field layouts are
//! taken from each device's report descriptor.

use std::time::Duration;

use lightsmith_core::{
    Caps, DeviceId, DeviceInfo, DeviceKind, Error, LedPos, ModeSettings, OutputFormat, Result, Rgb,
    Zone,
};

use super::descriptor::{Field, Report, ReportDescriptor, ReportKind, read_field, write_field};
use super::{HidCandidate, LIGHTING_PAGE};
use crate::transport::Transport;
use crate::{Candidate, Detector, Device, Frame, check_frame_len};

// Usages on page 0x59.
const LAMP_ARRAY_ATTRIBUTES_REPORT: u16 = 0x02;
const LAMP_COUNT: u16 = 0x03;
const BOUNDING_BOX_WIDTH: u16 = 0x04;
const BOUNDING_BOX_HEIGHT: u16 = 0x05;
const LAMP_ARRAY_KIND: u16 = 0x07;
const MIN_UPDATE_INTERVAL: u16 = 0x08;
const LAMP_ATTRIBUTES_REQUEST_REPORT: u16 = 0x20;
const LAMP_ID: u16 = 0x21;
const LAMP_ATTRIBUTES_RESPONSE_REPORT: u16 = 0x22;
const POSITION_X: u16 = 0x23;
const POSITION_Y: u16 = 0x24;
const RED_LEVEL_COUNT: u16 = 0x28;
const GREEN_LEVEL_COUNT: u16 = 0x29;
const BLUE_LEVEL_COUNT: u16 = 0x2A;
const INTENSITY_LEVEL_COUNT: u16 = 0x2B;
const IS_PROGRAMMABLE: u16 = 0x2C;
const LAMP_MULTI_UPDATE_REPORT: u16 = 0x50;
const RED_CHANNEL: u16 = 0x51;
const GREEN_CHANNEL: u16 = 0x52;
const BLUE_CHANNEL: u16 = 0x53;
const INTENSITY_CHANNEL: u16 = 0x54;
const LAMP_UPDATE_FLAGS: u16 = 0x55;
const LAMP_RANGE_UPDATE_REPORT: u16 = 0x60;
const LAMP_ID_START: u16 = 0x61;
const LAMP_ID_END: u16 = 0x62;
const LAMP_ARRAY_CONTROL_REPORT: u16 = 0x70;
const AUTONOMOUS_MODE: u16 = 0x71;

const UPDATE_COMPLETE: u32 = 0x01;
const MIN_FRAME_INTERVAL_FLOOR: Duration = Duration::from_millis(16);

/// The generic LampArray detector (registered last in `HID_DETECTORS`).
pub static DETECTOR: LampArrayDetector = LampArrayDetector;

/// Claims candidates exposing a usage page 0x59 LampArray top-level collection.
pub struct LampArrayDetector;

fn hid(c: &Candidate) -> Option<&HidCandidate> {
    #[allow(unreachable_patterns)]
    match c {
        Candidate::Hid(h) => Some(h),
        _ => None,
    }
}

impl Detector for LampArrayDetector {
    fn name(&self) -> &'static str {
        "lamparray"
    }

    fn matches(&self, c: &Candidate) -> bool {
        hid(c).is_some_and(|h| h.lamparray_interface().is_some())
    }

    fn identify(&self, c: &Candidate) -> Option<DeviceId> {
        hid(c).map(|h| h.id.clone())
    }

    fn open(&self, c: &Candidate) -> Result<Box<dyn Device>> {
        let h = hid(c).ok_or_else(|| Error::internal("lamparray: not a HID candidate"))?;
        open_hid(h)
    }
}

#[cfg(windows)]
fn open_hid(h: &HidCandidate) -> Result<Box<dyn Device>> {
    let iface = h.lamparray_interface().ok_or_else(|| {
        Error::unsupported(format!("{} has no LampArray collection", h.id))
            .with_reason("unsupported")
    })?;
    let what = format!("LampArray interface of {}", h.id);
    let transport = super::transport::open_interface(&iface.path, &what)?;
    let descriptor = transport.report_descriptor()?;
    let layout = Layout::from_descriptor(&ReportDescriptor::parse(&descriptor))
        .map_err(|e| e.with_hint("this device's LampArray report descriptor is incomplete"))?;
    let device = LampArrayDevice::acquire(Box::new(transport), layout, h)?;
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

/// Report layouts the driver needs, found in the report descriptor.
#[derive(Debug, Clone)]
pub struct Layout {
    attributes: Report,
    request: Report,
    response: Report,
    multi: Report,
    range: Option<Report>,
    control: Report,
    /// Feature buffer size for GET_REPORT (largest feature report incl. report id).
    feature_len: usize,
}

fn find_report(desc: &ReportDescriptor, collection: u16, marker: u16) -> Option<Report> {
    let by_collection = desc.reports.iter().find(|r| {
        r.kind != ReportKind::Input
            && r.collections.contains(&(LIGHTING_PAGE, collection))
            && !r.fields.is_empty()
    });
    by_collection
        .or_else(|| {
            desc.reports
                .iter()
                .find(|r| r.kind != ReportKind::Input && r.has(LIGHTING_PAGE, marker))
        })
        .cloned()
}

impl Layout {
    /// Locate the LampArray reports in a parsed descriptor.
    pub fn from_descriptor(desc: &ReportDescriptor) -> Result<Self> {
        let need = |collection: u16, marker: u16, name: &str| {
            find_report(desc, collection, marker).ok_or_else(|| {
                Error::device_io(format!("LampArray descriptor has no {name} report"))
            })
        };
        let attributes = need(
            LAMP_ARRAY_ATTRIBUTES_REPORT,
            LAMP_ARRAY_KIND,
            "LampArrayAttributes",
        )?;
        let response = need(
            LAMP_ATTRIBUTES_RESPONSE_REPORT,
            POSITION_X,
            "LampAttributesResponse",
        )?;
        let request = desc
            .reports
            .iter()
            .find(|r| {
                r.kind != ReportKind::Input
                    && r.collections
                        .contains(&(LIGHTING_PAGE, LAMP_ATTRIBUTES_REQUEST_REPORT))
            })
            .or_else(|| {
                desc.reports.iter().find(|r| {
                    r.kind != ReportKind::Input
                        && !r.fields.is_empty()
                        && r.fields
                            .iter()
                            .all(|f| f.usage_page == LIGHTING_PAGE && f.usage == LAMP_ID)
                })
            })
            .cloned()
            .ok_or_else(|| {
                Error::device_io("LampArray descriptor has no LampAttributesRequest report")
            })?;
        let multi = need(LAMP_MULTI_UPDATE_REPORT, RED_CHANNEL, "LampMultiUpdate")?;
        let range = find_report(desc, LAMP_RANGE_UPDATE_REPORT, LAMP_ID_START);
        let control = need(
            LAMP_ARRAY_CONTROL_REPORT,
            AUTONOMOUS_MODE,
            "LampArrayControl",
        )?;
        if attributes.kind != ReportKind::Feature || response.kind != ReportKind::Feature {
            return Err(Error::device_io(
                "LampArray attribute reports are not feature reports",
            ));
        }
        if multi.fields_with(LIGHTING_PAGE, LAMP_ID).is_empty() {
            return Err(Error::device_io(
                "LampMultiUpdate report has no LampId slots",
            ));
        }
        Ok(Self {
            feature_len: desc.max_len(ReportKind::Feature).max(2),
            attributes,
            request,
            response,
            multi,
            range,
            control,
        })
    }
}

#[derive(Debug, Clone, Copy)]
struct Lamp {
    id: u32,
    x: u32,
    y: u32,
    levels: [u32; 4],
    programmable: bool,
}

/// An acquired LampArray device.
pub struct LampArrayDevice {
    info: DeviceInfo,
    transport: Box<dyn Transport>,
    layout: Layout,
    /// Programmable lamps in lamp-id order (frame index → lamp).
    lamps: Vec<Lamp>,
    /// All lamps are programmable and share level counts, so range updates are safe.
    uniform_ok: bool,
    released: bool,
}

fn get(report: &Report, payload: &[u8], usage: u16) -> u32 {
    report
        .field(LIGHTING_PAGE, usage)
        .map_or(0, |f| read_field(payload, f))
}

fn set(report: &Report, payload: &mut [u8], usage: u16, value: u32) {
    if let Some(f) = report.field(LIGHTING_PAGE, usage) {
        write_field(payload, f, value);
    }
}

fn map_kind(kind: u32) -> DeviceKind {
    match kind {
        1 => DeviceKind::Keyboard,
        2 => DeviceKind::Mouse,
        5 | 10 => DeviceKind::Light,
        _ => DeviceKind::Other,
    }
}

/// Quantize an 8-bit channel to a lamp's level count (0 means "not reported": 256 levels).
fn quantize(value: u8, levels: u32) -> u32 {
    let max = if levels == 0 {
        255
    } else {
        levels.saturating_sub(1)
    };
    (u32::from(value) * max + 127) / 255
}

impl LampArrayDevice {
    fn send(&mut self, report: &Report, buf: &[u8]) -> Result<()> {
        match report.kind {
            ReportKind::Output => self.transport.write(buf).map(|_| ()),
            _ => self.transport.send_feature_report(buf),
        }
    }

    fn get_feature(&mut self, report: &Report) -> Result<Vec<u8>> {
        let mut buf = vec![0u8; self.layout.feature_len.max(1 + report.byte_len())];
        buf[0] = report.id;
        let n = self.transport.get_feature_report(&mut buf)?;
        buf.truncate(n.max(1));
        // Payload starts after the report id byte.
        Ok(buf.split_off(1))
    }

    fn set_autonomous(&mut self, on: bool) -> Result<()> {
        let report = self.layout.control.clone();
        let mut buf = report.new_buffer();
        set(&report, &mut buf[1..], AUTONOMOUS_MODE, u32::from(on));
        self.send(&report, &buf)
    }

    /// Acquire: attributes, per-lamp attributes, autonomous mode off.
    pub fn acquire(
        transport: Box<dyn Transport>,
        layout: Layout,
        cand: &HidCandidate,
    ) -> Result<Self> {
        let id = cand.id.clone();
        let mut dev = Self {
            info: DeviceInfo {
                id: id.clone(),
                kind: DeviceKind::Other,
                vendor: cand
                    .manufacturer
                    .clone()
                    .unwrap_or_else(|| "Unknown".into()),
                name: cand
                    .product
                    .clone()
                    .unwrap_or_else(|| format!("LampArray {:04x}:{:04x}", cand.vid, cand.pid)),
                location: format!("HID: {}", cand.location),
                serial: cand.serial.clone(),
                zones: Vec::new(),
                modes: Vec::new(),
                caps: Caps::default(),
                min_frame_interval: MIN_FRAME_INTERVAL_FLOOR,
                keepalive_interval: None,
                model: None,
                firmware_version: None,
                properties: Vec::new(),
            },
            transport,
            layout,
            lamps: Vec::new(),
            uniform_ok: false,
            released: true,
        };

        let attrs_report = dev.layout.attributes.clone();
        let attrs = dev.get_feature(&attrs_report)?;
        let lamp_count = get(&attrs_report, &attrs, LAMP_COUNT);
        let width = get(&attrs_report, &attrs, BOUNDING_BOX_WIDTH);
        let height = get(&attrs_report, &attrs, BOUNDING_BOX_HEIGHT);
        let kind = get(&attrs_report, &attrs, LAMP_ARRAY_KIND);
        let min_update_us = get(&attrs_report, &attrs, MIN_UPDATE_INTERVAL);
        if lamp_count == 0 {
            return Err(
                Error::device_io(format!("LampArray {id} reports zero lamps"))
                    .with_hint("the device reported no lamps; replug it or update its firmware"),
            );
        }
        if lamp_count > 65_535 {
            return Err(Error::device_io(format!(
                "LampArray {id} reports an implausible lamp count {lamp_count}"
            )));
        }

        let mut all = Vec::with_capacity(lamp_count as usize);
        let req = dev.layout.request.clone();
        let resp = dev.layout.response.clone();
        let mut requested = false;
        for lamp_id in 0..lamp_count {
            if !requested {
                let mut buf = req.new_buffer();
                set(&req, &mut buf[1..], LAMP_ID, lamp_id);
                dev.send(&req, &buf)?;
            }
            let mut payload = dev.get_feature(&resp)?;
            if get(&resp, &payload, LAMP_ID) != lamp_id {
                // Device did not auto-increment: request this lamp explicitly.
                let mut buf = req.new_buffer();
                set(&req, &mut buf[1..], LAMP_ID, lamp_id);
                dev.send(&req, &buf)?;
                payload = dev.get_feature(&resp)?;
                if get(&resp, &payload, LAMP_ID) != lamp_id {
                    return Err(Error::device_io(format!(
                        "LampArray {id} answered the wrong lamp for lamp {lamp_id}"
                    )));
                }
            }
            requested = true;
            all.push(Lamp {
                id: lamp_id,
                x: get(&resp, &payload, POSITION_X),
                y: get(&resp, &payload, POSITION_Y),
                levels: [
                    get(&resp, &payload, RED_LEVEL_COUNT),
                    get(&resp, &payload, GREEN_LEVEL_COUNT),
                    get(&resp, &payload, BLUE_LEVEL_COUNT),
                    get(&resp, &payload, INTENSITY_LEVEL_COUNT),
                ],
                programmable: resp
                    .field(LIGHTING_PAGE, IS_PROGRAMMABLE)
                    .is_none_or(|f| read_field(&payload, f) != 0),
            });
        }

        dev.uniform_ok = dev.layout.range.is_some()
            && all
                .iter()
                .all(|l| l.programmable && l.levels == all[0].levels);
        dev.lamps = all.into_iter().filter(|l| l.programmable).collect();
        if dev.lamps.is_empty() {
            return Err(
                Error::device_io(format!("LampArray {id} has no programmable lamps"))
                    .with_hint("this device exposes no lamps that can be controlled"),
            );
        }

        let norm = |v: u32, extent: u32| {
            if extent == 0 {
                0.0
            } else {
                (v as f32 / extent as f32).clamp(0.0, 1.0)
            }
        };
        let leds = dev
            .lamps
            .iter()
            .map(|l| {
                (
                    format!("Lamp {}", l.id),
                    LedPos {
                        x: norm(l.x, width),
                        y: norm(l.y, height),
                    },
                )
            })
            .collect();
        dev.info.zones = vec![Zone::linear_at("Lamps", leds)?];
        dev.info.kind = map_kind(kind);
        dev.info.min_frame_interval =
            Duration::from_micros(u64::from(min_update_us)).max(MIN_FRAME_INTERVAL_FLOOR);
        let mut caps = Caps::default();
        caps.direct = true;
        caps.per_led = true;
        caps.output_format = OutputFormat::Rgb;
        dev.info.caps = caps;

        dev.set_autonomous(false)?;
        dev.released = false;
        tracing::info!(
            device_id = %id,
            bus = "hid",
            driver = "lamparray",
            lamps = dev.lamps.len(),
            "LampArray acquired"
        );
        Ok(dev)
    }

    fn write_range(&mut self, color: Rgb) -> Result<()> {
        let Some(report) = self.layout.range.clone() else {
            return Ok(());
        };
        let levels = self.lamps[0].levels;
        let last = self.lamps.last().map_or(0, |l| l.id);
        let mut buf = report.new_buffer();
        let p = &mut buf[1..];
        set(&report, p, LAMP_UPDATE_FLAGS, UPDATE_COMPLETE);
        set(&report, p, LAMP_ID_START, 0);
        set(&report, p, LAMP_ID_END, last);
        set(&report, p, RED_CHANNEL, quantize(color.r, levels[0]));
        set(&report, p, GREEN_CHANNEL, quantize(color.g, levels[1]));
        set(&report, p, BLUE_CHANNEL, quantize(color.b, levels[2]));
        set(&report, p, INTENSITY_CHANNEL, quantize(255, levels[3]));
        self.send(&report, &buf)
    }

    fn write_multi(&mut self, colors: &[Rgb]) -> Result<()> {
        let report = self.layout.multi.clone();
        let slot = |u: u16| -> Vec<Field> { report.fields_with(LIGHTING_PAGE, u) };
        let (ids, reds, greens, blues, intens) = (
            slot(LAMP_ID),
            slot(RED_CHANNEL),
            slot(GREEN_CHANNEL),
            slot(BLUE_CHANNEL),
            slot(INTENSITY_CHANNEL),
        );
        let per_report = ids
            .len()
            .min(reds.len())
            .min(greens.len())
            .min(blues.len())
            .max(1);
        let lamps = self.lamps.clone();
        let chunks = lamps.len().div_ceil(per_report);
        for (n, chunk) in lamps.chunks(per_report).enumerate() {
            let mut buf = report.new_buffer();
            let p = &mut buf[1..];
            set(&report, p, LAMP_COUNT, chunk.len() as u32);
            if n + 1 == chunks {
                set(&report, p, LAMP_UPDATE_FLAGS, UPDATE_COMPLETE);
            }
            for (i, lamp) in chunk.iter().enumerate() {
                let c = colors[n * per_report + i];
                write_field(p, ids[i], lamp.id);
                write_field(p, reds[i], quantize(c.r, lamp.levels[0]));
                write_field(p, greens[i], quantize(c.g, lamp.levels[1]));
                write_field(p, blues[i], quantize(c.b, lamp.levels[2]));
                if let Some(f) = intens.get(i) {
                    write_field(p, *f, quantize(255, lamp.levels[3]));
                }
            }
            self.send(&report, &buf)?;
        }
        Ok(())
    }
}

impl Device for LampArrayDevice {
    fn info(&self) -> &DeviceInfo {
        &self.info
    }

    fn set_mode(&mut self, index: usize, settings: &ModeSettings) -> Result<()> {
        let _ = (index, settings);
        Err(Error::unsupported(format!(
            "LampArray device '{}' has no hardware modes",
            self.info.id
        )))
    }

    fn write_frame(&mut self, frame: Frame<'_>) -> Result<()> {
        check_frame_len(&self.info, &frame)?;
        let Frame::Rgb(colors) = frame else {
            return Err(Error::invalid_params("LampArray devices take RGB frames"));
        };
        if self.uniform_ok && colors.iter().all(|c| *c == colors[0]) {
            return self.write_range(colors[0]);
        }
        self.write_multi(colors)
    }

    fn close(&mut self) -> Result<()> {
        if self.released {
            return Ok(());
        }
        self.released = true;
        let result = self.set_autonomous(true);
        tracing::info!(
            device_id = %self.info.id,
            bus = "hid",
            driver = "lamparray",
            "LampArray released to autonomous mode"
        );
        result
    }
}

impl Drop for LampArrayDevice {
    fn drop(&mut self) {
        if !self.released {
            let _ = self.close();
        }
    }
}
