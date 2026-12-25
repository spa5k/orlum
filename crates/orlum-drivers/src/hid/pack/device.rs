// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! The pack [`Device`]: drives one opened HID interface with the packets a pack describes
//! (design D3/D4). It never sends a packet the pack does not describe, and never saves to
//! flash.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use orlum_core::{
    Caps, DeviceId, DeviceInfo, Error, ModeInfo, ModeParams, ModeSettings, OutputFormat,
    ParamValue, Result, Rgb, Zone,
};

use super::render::{self, Layout, Packet};
use super::schema::{ReadKind, ScopeKind, WriteKind};
use super::validate::mode_params;
use super::{
    Decode, DeviceProperty, Pack, PackDevice, PropReply, PropertyRead, ZoneShapeSpec, ZoneSpec,
};
use crate::transport::Transport;
use crate::{Device, Frame, check_frame_len, ensure_open};

/// How often volatile pack properties are polled while watched.
const PROPERTY_POLL: Duration = Duration::from_secs(5);

/// Per-device data from enumeration.
pub(crate) struct DeviceMeta {
    pub id: DeviceId,
    pub location: String,
    pub serial: Option<String>,
}

/// An opened pack device.
pub(crate) struct PackHidDevice {
    pack: &'static Pack,
    dev: usize,
    info: DeviceInfo,
    /// The pack's properties this device has, with its own ranges.
    properties: Vec<DeviceProperty<'static>>,
    transport: Box<dyn Transport>,
    /// `init` was sent since open (or since the last hardware mode).
    initialized: bool,
    /// The last frame sent completely.
    last: Option<Vec<Rgb>>,
    last_sent_at: Option<Instant>,
    /// Anything was sent since open (release is only sent then).
    touched: bool,
    closed: bool,
    /// Output reports the opened collection declares, as (report id, length including the
    /// id byte); `None` when the descriptor could not be read. Property requests are only
    /// written as output reports the collection declares.
    output_reports: Option<Vec<(u8, usize)>>,
}

fn build_zone(z: &ZoneSpec) -> Result<Zone> {
    match z.shape {
        ZoneShapeSpec::Linear {
            leds: 1,
            resizable: None,
        } => Zone::single(&z.name),
        ZoneShapeSpec::Linear { leds, resizable } => match resizable {
            Some((min, max)) => {
                Zone::linear(&z.name, leds, Some(min..=max))?.with_default_led_count(leds)
            }
            None => Zone::linear(&z.name, leds, None),
        },
        ZoneShapeSpec::Matrix { rows, cols } => {
            let n = rows * cols;
            let names = z.led_names.clone().unwrap_or_else(|| {
                (0..n)
                    .map(|i| format!("{} R{}C{}", z.name, i / cols + 1, i % cols + 1))
                    .collect()
            });
            Zone::matrix(&z.name, cols, rows, (0..n).map(Some).collect(), names)
        }
    }
}

/// The published description of device `dev` of `pack`.
pub(crate) fn device_info(pack: &Pack, dev: &PackDevice, meta: &DeviceMeta) -> Result<DeviceInfo> {
    let zones = dev
        .zones
        .iter()
        .map(build_zone)
        .collect::<Result<Vec<_>>>()?;
    // A device without zones has settings only, whatever the others in the pack have.
    let lights = !zones.is_empty();
    let direct = lights && pack.direct.is_some();
    let mut modes = Vec::new();
    if direct {
        modes.push(ModeInfo::new("Direct", ModeParams::default()));
    }
    if lights {
        modes.extend(
            pack.modes
                .iter()
                .map(|m| ModeInfo::new(m.name.clone(), mode_params(m))),
        );
    }
    let mut caps = Caps::default();
    caps.direct = direct;
    caps.per_led = direct;
    caps.resizable_zones = zones.iter().any(|z| z.resizable().is_some());
    caps.hardware_modes = lights && !pack.modes.is_empty();
    caps.hardware_brightness = false;
    caps.save_to_flash = false;
    caps.output_format = OutputFormat::Rgb;
    let info = DeviceInfo::new(
        meta.id.clone(),
        dev.kind,
        dev.vendor.clone(),
        dev.name.clone(),
        meta.location.clone(),
    )
    .with_serial(meta.serial.clone())
    .with_zones(zones)
    .with_modes(modes)
    .with_caps(caps)
    .with_min_frame_interval(pack.min_frame_interval)
    .with_keepalive_interval(pack.keepalive)
    .with_model(dev.model.clone())
    .with_properties(
        pack.device_properties(dev)?
            .into_iter()
            .map(|p| p.spec)
            .collect(),
    );
    info.validate()?;
    Ok(info)
}

impl PackHidDevice {
    /// Wrap an opened transport. Sends nothing.
    pub(crate) fn new(
        pack: &'static Pack,
        dev: usize,
        meta: DeviceMeta,
        transport: Box<dyn Transport>,
    ) -> Result<Self> {
        let spec = pack
            .devices
            .get(dev)
            .ok_or_else(|| Error::internal(format!("pack '{}' has no device[{dev}]", pack.id)))?;
        let info = device_info(pack, spec, &meta)?;
        Ok(Self {
            pack,
            dev,
            info,
            properties: pack.device_properties(spec)?,
            transport,
            initialized: false,
            last: None,
            last_sent_at: None,
            touched: false,
            closed: false,
            output_reports: None,
        })
    }

    /// Restrict property requests sent as output reports to these (report id, length
    /// including the id byte) pairs, taken from the collection's report descriptor. Two
    /// keyboards behind one receiver id can carry different vendor collections (17-byte
    /// report 0x08 or 20-byte report 0x13), and Windows pads or truncates a write of the
    /// wrong length instead of refusing it, so the frame of one would reach the other.
    #[must_use]
    pub(crate) fn with_output_reports(mut self, reports: Vec<(u8, usize)>) -> Self {
        self.output_reports = Some(reports);
        self
    }

    /// Whether `p` is a property request the collection declares (always true for
    /// feature reports and when the descriptor is unknown).
    fn request_declared(&self, p: &Packet) -> bool {
        match (&self.output_reports, p.write) {
            (Some(reports), WriteKind::Output) => {
                let id = p.bytes.first().copied().unwrap_or(0);
                reports.contains(&(id, p.bytes.len()))
            }
            _ => true,
        }
    }

    fn spec(&self) -> &'static PackDevice {
        &self.pack.devices[self.dev]
    }

    fn layout(&self) -> Layout<'static> {
        let lens: Vec<usize> = self.info.zones.iter().map(Zone::len).collect();
        Layout::new(self.spec(), &lens)
    }

    fn send(&mut self, p: &Packet) -> Result<()> {
        self.touched = true;
        match p.write {
            WriteKind::Output => {
                self.transport.write(&p.bytes)?;
            }
            WriteKind::Feature => self.transport.send_feature_report(&p.bytes)?,
        }
        if let Some(d) = &p.drain {
            let report_id = d
                .report_id
                .unwrap_or_else(|| p.bytes.first().copied().unwrap_or(0));
            // A failed drain read is ignored (design D3).
            let _ = self.read(d.read, d.len, d.timeout, report_id);
        }
        if let Some(delay) = p.delay {
            std::thread::sleep(delay);
        }
        Ok(())
    }

    fn send_all(&mut self, packets: &[Packet]) -> Result<()> {
        for p in packets {
            self.send(p)?;
        }
        Ok(())
    }

    /// Read one report. `None` on error or timeout.
    fn read(
        &mut self,
        kind: ReadKind,
        len: usize,
        timeout: Duration,
        report_id: u8,
    ) -> Option<Vec<u8>> {
        let mut buf = vec![0u8; len];
        let n = match kind {
            ReadKind::Input => self.transport.read_timeout(&mut buf, timeout),
            ReadKind::Feature => {
                buf[0] = report_id;
                self.transport.get_feature_report(&mut buf)
            }
        }
        .ok()?;
        if n == 0 {
            return None;
        }
        buf.truncate(n);
        Some(buf)
    }

    /// Read until a report passes `good`, at most `skip` more times. Every report read is
    /// added to `reads`.
    fn read_reply(
        &mut self,
        r: &PropReply,
        report_id: u8,
        reads: &mut Vec<Vec<u8>>,
        good: &dyn Fn(&[u8]) -> bool,
    ) -> Option<Vec<u8>> {
        let wait = r.wait(&self.spec().params).unwrap_or_default();
        let mut waited = reads.is_empty();
        while reads.len() <= r.skip {
            if !waited && !wait.is_zero() {
                std::thread::sleep(wait);
            }
            waited = false;
            let report = self.read(r.read, r.len, r.timeout, report_id)?;
            let found = good(&report).then(|| report.clone());
            reads.push(report);
            if found.is_some() {
                return found;
            }
        }
        None
    }

    fn zone_mask(&self, last: &[Rgb], colors: &[Rgb]) -> Vec<bool> {
        let mut at = 0;
        self.info
            .zones
            .iter()
            .map(|z| {
                let range = at..at + z.len();
                at += z.len();
                last.get(range.clone()) != colors.get(range)
            })
            .collect()
    }
}

fn decode(prop: &DeviceProperty<'_>, reply: &[u8]) -> Option<ParamValue> {
    let p = prop.def;
    let v = &p.value;
    let bytes = reply.get(v.offset..v.offset + v.len)?;
    let mut raw: u64 = match (bytes, v.big_endian) {
        ([b], _) => u64::from(*b),
        ([a, b], false) => u64::from(u16::from_le_bytes([*a, *b])),
        ([a, b], true) => u64::from(u16::from_be_bytes([*a, *b])),
        _ => return None,
    };
    if let Some(mask) = v.mask {
        raw &= mask;
    }
    raw >>= v.shift;
    match &p.decode {
        Decode::Number => {
            let mut x = raw as f64 * v.mul + v.add;
            let (min, max) = (prop.spec.min.unwrap_or(x), prop.spec.max.unwrap_or(x));
            x = x.max(min).min(max);
            // A scaled raw value lands next to its step: 900 s * 1/60 is not quite 15 min, and
            // 15 % is 38 of 255, which is 14.9 %. Half a raw unit away is the same setting.
            if let Some(step) = prop.spec.step {
                let snapped = min + ((x - min) / step).round() * step;
                if (snapped - x).abs() <= v.mul.abs() / 2.0 {
                    x = snapped;
                }
            }
            Some(ParamValue::Number(x))
        }
        Decode::Bool(true_values) => Some(ParamValue::Bool(if true_values.is_empty() {
            raw != 0
        } else {
            true_values
                .iter()
                .any(|t| u64::try_from(*t).ok() == Some(raw))
        })),
        Decode::Enum(map) => i64::try_from(raw)
            .ok()
            .and_then(|k| map.get(&k))
            .map(|s| ParamValue::Enum(s.clone())),
    }
}

fn matches(r: &PropReply, reply: &[u8]) -> bool {
    r.matches
        .iter()
        .all(|(offset, value)| reply.get(*offset) == Some(value))
}

fn reply_matches(p: &PropertyRead, reply: &[u8]) -> bool {
    matches(&p.reply, reply) && reply.len() >= p.value.offset + p.value.len
}

/// Requests in a row without an answer after which a read stops.
const GIVE_UP_AFTER: usize = 3;

impl Device for PackHidDevice {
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
        mode.params.validate(settings)?;
        let offset = usize::from(self.pack.direct.is_some());
        if index < offset {
            // Direct: the next frame is sent in full.
            self.last = None;
            return Ok(());
        }
        let m = &self.pack.modes[index - offset];
        let packets = render::render_mode(m, &self.spec().params, settings)?;
        // After a hardware mode, direct control starts over with `init`.
        self.initialized = false;
        self.last = None;
        self.send_all(&packets)?;
        tracing::debug!(
            device_id = %self.info.id,
            bus = "hid",
            driver = %self.pack.id,
            mode = %m.name,
            "pack mode set"
        );
        Ok(())
    }

    fn write_frame(&mut self, frame: Frame<'_>) -> Result<()> {
        ensure_open(self.closed, &self.info.id)?;
        let direct = self.pack.direct.as_ref().filter(|_| self.info.caps.direct);
        let direct = direct.ok_or_else(|| {
            Error::unsupported(format!(
                "device '{}' has no direct mode; use a hardware mode",
                self.info.id
            ))
        })?;
        check_frame_len(&self.info, &frame)?;
        let Frame::Rgb(colors) = frame else {
            return Err(Error::invalid_params(
                "protocol pack devices take RGB frames",
            ));
        };
        let keepalive_due = self
            .pack
            .keepalive
            .zip(self.last_sent_at)
            .is_some_and(|(k, t)| t.elapsed() >= k);
        let skip = direct.skip_unchanged && self.initialized && !keepalive_due;
        let mask = match (&self.last, skip) {
            (Some(last), true) => Some(self.zone_mask(last, colors)),
            _ => None,
        };
        if mask
            .as_ref()
            .is_some_and(|m| m.iter().all(|changed| !changed))
        {
            return Ok(());
        }
        let layout = self.layout();
        let mut packets = if self.initialized {
            Vec::new()
        } else {
            render::render_init(direct, &layout)?
        };
        let include = match direct.scope {
            ScopeKind::Zone => mask.as_deref(),
            ScopeKind::Device => None,
        };
        packets.extend(render::render_frame(direct, &layout, colors, include)?);
        // Forget the last frame until this one is fully sent.
        self.last = None;
        self.send_all(&packets)?;
        self.initialized = true;
        self.last = Some(colors.to_vec());
        self.last_sent_at = Some(Instant::now());
        Ok(())
    }

    fn resize_zone(&mut self, zone: &str, len: usize) -> Result<()> {
        ensure_open(self.closed, &self.info.id)?;
        let id = self.info.id.clone();
        let target = self
            .info
            .zones
            .iter_mut()
            .find(|z| z.name() == zone)
            .ok_or_else(|| Error::not_found(format!("zone '{zone}' not found on device '{id}'")))?;
        target.resize(len)?;
        self.last = None;
        tracing::debug!(
            device_id = %id,
            bus = "hid",
            driver = %self.pack.id,
            zone,
            len,
            "zone resized"
        );
        Ok(())
    }

    fn save_to_flash(&mut self) -> Result<()> {
        Err(Error::unsupported(format!(
            "device '{}' never saves to flash: protocol packs only change volatile lighting state",
            self.info.id
        )))
    }

    fn read_properties(&mut self, ids: &[&str]) -> Result<Vec<(String, ParamValue)>> {
        ensure_open(self.closed, &self.info.id)?;
        let wanted: Vec<DeviceProperty<'static>> = self
            .properties
            .iter()
            .filter(|p| ids.contains(&p.spec.id.as_str()))
            .cloned()
            .collect();
        // Properties with an identical request and reply read share one exchange.
        let mut groups: Vec<Vec<DeviceProperty<'static>>> = Vec::new();
        for p in wanted {
            match groups.iter_mut().find(|g| {
                let (q, p) = (g[0].def, p.def);
                q.request == p.request
                    && q.reply.read == p.reply.read
                    && q.reply.len == p.reply.len
                    && q.reply.report_id == p.reply.report_id
            }) {
                Some(g) => g.push(p),
                None => groups.push(vec![p]),
            }
        }
        let params: &BTreeMap<String, i64> = &self.spec().params;
        let mut out = Vec::new();
        let mut unanswered = 0;
        for group in groups {
            // The device is asleep: every further request would only wait as long again.
            if unanswered >= GIVE_UP_AFTER {
                tracing::debug!(
                    device_id = %self.info.id,
                    bus = "hid",
                    driver = %self.pack.id,
                    "no answers; other properties not read"
                );
                break;
            }
            let answered_before = out.len();
            let first = group[0].def;
            let mut report_id = first.reply.report_id.unwrap_or(0);
            if let Some(req) = &first.request
                && let Some(packet) = render::render_request(req, params)?
            {
                if !self.request_declared(&packet) {
                    for p in &group {
                        tracing::debug!(
                            device_id = %self.info.id,
                            bus = "hid",
                            driver = %self.pack.id,
                            property = %p.spec.id,
                            report_id = packet.bytes.first().copied().unwrap_or(0),
                            len = packet.bytes.len(),
                            "collection does not declare this output report; request not sent"
                        );
                    }
                    continue;
                }
                report_id = first
                    .reply
                    .report_id
                    .unwrap_or_else(|| packet.bytes.first().copied().unwrap_or(0));
                self.send(&packet)?;
            }
            let mut reads: Vec<Vec<u8>> = Vec::new();
            for p in group {
                let good = |r: &[u8]| reply_matches(p.def, r);
                let mut found = reads.iter().find(|r| good(r)).cloned();
                if found.is_none() {
                    found = self.read_reply(&p.def.reply, report_id, &mut reads, &good);
                }
                match found.as_deref().and_then(|r| decode(&p, r)) {
                    Some(v) => out.push((p.spec.id.clone(), v)),
                    None => tracing::debug!(
                        device_id = %self.info.id,
                        bus = "hid",
                        driver = %self.pack.id,
                        property = %p.spec.id,
                        "no matching reply; property unavailable"
                    ),
                }
            }
            if out.len() > answered_before {
                unanswered = 0;
            } else {
                unanswered += 1;
            }
        }
        Ok(out)
    }

    fn write_properties(&mut self, values: &[(String, ParamValue)]) -> Result<()> {
        ensure_open(self.closed, &self.info.id)?;
        let params: &BTreeMap<String, i64> = &self.spec().params;
        // Render everything first, so a bad value sends nothing.
        let mut writes = Vec::with_capacity(values.len());
        for (id, value) in values {
            let p = self
                .properties
                .iter()
                .find(|p| p.spec.id == *id)
                .ok_or_else(|| {
                    Error::not_found(format!("device '{}' has no property '{id}'", self.info.id))
                })?;
            writes.push((p.def, render::render_write(p.def, params, value)?));
        }
        for (def, packets) in writes {
            for packet in packets {
                self.send(&packet)?;
                let Some(reply) = def.write.as_ref().and_then(|w| w.reply.as_ref()) else {
                    continue;
                };
                let report_id = reply
                    .report_id
                    .unwrap_or_else(|| packet.bytes.first().copied().unwrap_or(0));
                let confirmed =
                    self.read_reply(reply, report_id, &mut Vec::new(), &|r| matches(reply, r));
                if confirmed.is_none() {
                    return Err(Error::device_io(format!(
                        "device '{}' did not confirm the new value of '{}'",
                        self.info.id, def.spec.id
                    ))
                    .with_hint(
                        "It may be asleep, switched off or out of range. Wake it and try again.",
                    ));
                }
            }
        }
        Ok(())
    }

    fn property_poll_interval(&self) -> Option<Duration> {
        (!self.properties.is_empty()).then_some(PROPERTY_POLL)
    }

    fn close(&mut self) -> Result<()> {
        if self.closed {
            return Ok(());
        }
        if self.touched
            && let Some(direct) = &self.pack.direct
            && !direct.release.is_empty()
        {
            let sent = render::render_release(direct, &self.layout())
                .and_then(|packets| self.send_all(&packets));
            if let Err(error) = sent {
                tracing::warn!(
                    device_id = %self.info.id,
                    bus = "hid",
                    driver = %self.pack.id,
                    %error,
                    "release packets failed"
                );
            }
        }
        self.closed = true;
        tracing::info!(
            device_id = %self.info.id,
            bus = "hid",
            driver = %self.pack.id,
            "protocol pack device released"
        );
        Ok(())
    }
}
