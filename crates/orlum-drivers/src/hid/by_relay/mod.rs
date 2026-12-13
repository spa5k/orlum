// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Compx "BY" 2.4 GHz keyboard receiver driver (`by_relay_keyboard`, 20-byte report `0x13`
//! on collection `ff02:0002`). Verified on an Aula F75 (battery, model 0xcd, per-key lighting).
//!
//! First supported keyboard: Aula F75 three-mode (`3554:fa09`, model byte `0xCD`, 80-key
//! matrix).
//!
//! Opening is read-only: it checks that the opened collection declares 20-byte input and
//! output report `0x13`, then asks the battery query (`13 4a 01 00 ... 5e`) to see whether
//! a keyboard answers at all, then the model query (`13 05 01 00 ... 19`, then
//! `13 05 00 00 ... 18`). A keyboard that answers the battery query but not the model query
//! opens with the Aula F75 layout and `model = "unverified"`. Known models
//! expose a single keyboard-matrix zone with RAM-only live `0x88` frames (Direct mode only,
//! `min_frame_interval` 120 ms, `keepalive_interval` 500 ms so the engine worker re-sends
//! still frames before the firmware effect returns). Unknown model bytes open battery-only
//! (no zones, lighting frames refused). A silent keyboard (asleep / out of range) reports
//! `offline` so the engine defers and retries automatically.
//!
//! Battery (`battery.level`, `battery.charging`) is read with command `0x4A`, polled and
//! rate-limited to at most once every 60 seconds because a query can wake an idle keyboard.
//! `close()` sends nothing; the keyboard returns to its own effect by itself. Flash-backed
//! config/palette writes (`0x04`, `0x09`), keymap/macro commands, reset (`0x06`), and
//! `ff04:0002` feature reports are never sent.
//!
//! Protocol notes: `docs/protocols/aula.md`, `docs/protocols/compx.md`.

pub mod layout;
pub mod packet;
pub mod session;

use std::time::{Duration, Instant};

use orlum_core::property::ids;
use orlum_core::{
    Caps, DeviceId, DeviceInfo, DeviceKind, Error, ModeInfo, ModeParams, ModeSettings,
    OutputFormat, ParamValue, PropertyGroup, PropertySpec, PropertyUnit, Result, Zone,
};

use super::descriptor::{ReportDescriptor, ReportKind};
use super::{HidCandidate, HidInterface};
use crate::transport::Transport;
use crate::{Candidate, Detector, Device, Frame, Stability, check_frame_len};
use layout::KeyboardModel;
use session::BatteryReading;

/// Stable driver / detector name.
pub const DRIVER: &str = "by_relay_keyboard";
/// Shortest interval between live `0x88` frames (measured smooth at 120 ms; 80 ms flickered).
pub const MIN_FRAME_INTERVAL: Duration = Duration::from_millis(120);
/// Keepalive interval: the firmware's own effect returns ~0.5–1 s after frames stop, so the
/// engine worker re-sends still frames every 500 ms.
pub const KEEPALIVE_INTERVAL: Duration = Duration::from_millis(500);
/// Volatile battery poll interval and minimum interval between hardware `0x4A` queries
/// (queries can wake an idle keyboard).
pub const PROPERTY_POLL_INTERVAL: Duration = Duration::from_secs(60);
/// Name of a keyboard whose model is not known.
pub const UNKNOWN_MODEL_NAME: &str = "2.4G Wireless Keyboard";
/// `model` reported when the keyboard answers the battery query but not the model query.
pub const MODEL_UNVERIFIED: &str = "unverified";

/// One known Compx "BY" 2.4 GHz keyboard receiver USB id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReceiverEntry {
    pub vid: u16,
    pub pid: u16,
}

/// Known Compx "BY" 2.4 GHz keyboard receivers speaking the 20-byte report `0x13` relay
/// protocol on collection `ff02:0002`.
///
/// Matching additionally requires the collection to declare 20-byte input and output report
/// `0x13`, so older `3554:fa09` units declaring a 17-byte report `0x08` are never matched.
pub const RECEIVERS: &[ReceiverEntry] = &[
    // Compx 2.4G Wireless Receiver (Aula F75 / F99, MCHOSE G75 Pro / K87, KZZI K75);
    // source: docs/protocols/aula.md & docs/protocols/compx.md (owner's F75 passive
    // descriptor 2026-12-13, sanshoku Windows bench 2026-10, OpenRGB #5166, MCHOSE M HUB).
    ReceiverEntry {
        vid: 0x3554,
        pid: 0xFA09,
    },
];

/// The BY relay keyboard detector (registered in `CODE_DETECTORS` before protocol packs).
pub static DETECTOR: ByRelayDetector = ByRelayDetector;

/// Claims known BY 2.4 GHz receiver candidates whose `ff02:0002` collection declares 20-byte
/// input and output report `0x13`.
pub struct ByRelayDetector;

fn hid(c: &Candidate) -> Option<&HidCandidate> {
    #[allow(unreachable_patterns)]
    match c {
        Candidate::Hid(h) => Some(h),
        _ => None,
    }
}

/// Whether `(vid, pid)` appears in [`RECEIVERS`].
pub fn is_known_receiver(vid: u16, pid: u16) -> bool {
    RECEIVERS.iter().any(|r| r.vid == vid && r.pid == pid)
}

/// The `ff02:0002` collection of `h` that declares 20-byte input and output report `0x13`,
/// if any.
pub fn relay_interface(h: &HidCandidate) -> Option<&HidInterface> {
    h.interfaces.iter().find(|i| {
        i.usage_page == session::USAGE_PAGE
            && i.usage == session::USAGE
            && i.has_output_report(packet::REPORT_ID, packet::REPORT_LEN)
            && i.has_input_report(packet::REPORT_ID, packet::REPORT_LEN)
    })
}

/// Whether a parsed HID report descriptor declares both output and input report `0x13` with
/// total length 20 bytes (including the report-id byte).
pub fn descriptor_matches_relay(desc: &ReportDescriptor) -> bool {
    desc.declares(ReportKind::Output, packet::REPORT_ID, packet::REPORT_LEN)
        && desc.declares(ReportKind::Input, packet::REPORT_ID, packet::REPORT_LEN)
}

/// Verify that `desc` declares 20-byte input and output report `0x13` before writing any
/// packet to the opened interface.
pub fn check_descriptor(desc: &ReportDescriptor, id: &DeviceId) -> Result<()> {
    if descriptor_matches_relay(desc) {
        return Ok(());
    }
    Err(Error::unsupported(format!(
        "{id}: collection ff02:0002 does not declare 20-byte input and output report 0x13"
    ))
    .with_reason("unsupported")
    .with_hint(
        "This receiver appears to use a different report class (such as the 17-byte report 0x08 variant); nothing was written to it.",
    ))
}

impl Detector for ByRelayDetector {
    fn name(&self) -> &'static str {
        DRIVER
    }

    fn stability(&self) -> Stability {
        // Verified 2026-12-13 on the owner's Aula F75: model query, battery and live red frame.
        Stability::Verified
    }

    fn matches(&self, c: &Candidate) -> bool {
        hid(c).is_some_and(|h| is_known_receiver(h.vid, h.pid) && relay_interface(h).is_some())
    }

    fn identify(&self, c: &Candidate) -> Option<DeviceId> {
        hid(c).map(|h| h.id.clone())
    }

    /// A keyboard asleep behind the receiver is still a keyboard: which one is unknown
    /// until it answers the model query (the engine remembers that answer).
    fn offline_info(&self, c: &Candidate) -> Option<DeviceInfo> {
        let h = hid(c)?;
        Some(DeviceInfo {
            id: h.id.clone(),
            kind: DeviceKind::Keyboard,
            vendor: String::new(),
            name: UNKNOWN_MODEL_NAME.to_owned(),
            location: format!("HID: {}", h.location),
            serial: h.serial.clone(),
            zones: Vec::new(),
            modes: Vec::new(),
            caps: Caps::default(),
            min_frame_interval: MIN_FRAME_INTERVAL,
            keepalive_interval: None,
            model: None,
            firmware_version: None,
            properties: Vec::new(),
        })
    }

    fn open(&self, c: &Candidate) -> Result<Box<dyn Device>> {
        let h = hid(c).ok_or_else(|| Error::internal("by_relay_keyboard: not a HID candidate"))?;
        open_hid(h)
    }
}

#[cfg(windows)]
fn open_hid(h: &HidCandidate) -> Result<Box<dyn Device>> {
    let iface = relay_interface(h).ok_or_else(|| {
        Error::unsupported(format!(
            "{} has no 20-byte report 0x13 collection on ff02:0002",
            h.id
        ))
        .with_reason("unsupported")
    })?;
    let what = format!("BY relay interface of {}", h.id);
    let transport = super::transport::open_interface(&iface.path, &what)?;
    let desc_bytes = transport.report_descriptor().map_err(|e| {
        Error::unsupported(format!(
            "{}: could not read HID report descriptor ({})",
            h.id,
            e.message()
        ))
        .with_reason("unsupported")
        .with_hint(
            "Orlum refuses to write BY relay frames without confirming the collection declares 20-byte report 0x13.",
        )
    })?;
    let desc = ReportDescriptor::parse(&desc_bytes);
    check_descriptor(&desc, &h.id)?;
    let device = ByRelayDevice::open(Box::new(transport), &Meta::from_candidate(h))?;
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

/// Enumeration metadata used to build a [`ByRelayDevice`].
#[derive(Debug, Clone)]
pub struct Meta {
    pub id: DeviceId,
    pub vid: u16,
    pub pid: u16,
    pub manufacturer: Option<String>,
    pub product: Option<String>,
    pub location: String,
    pub serial: Option<String>,
}

impl Meta {
    pub fn from_candidate(h: &HidCandidate) -> Self {
        Self {
            id: h.id.clone(),
            vid: h.vid,
            pid: h.pid,
            manufacturer: h.manufacturer.clone().filter(|s| !s.trim().is_empty()),
            product: h.product.clone().filter(|s| !s.trim().is_empty()),
            location: h.location.clone(),
            serial: h.serial.clone(),
        }
    }
}

fn battery_properties() -> Vec<PropertySpec> {
    vec![
        PropertySpec::number(
            ids::BATTERY_LEVEL,
            PropertyGroup::Battery,
            "Battery",
            0.0,
            100.0,
        )
        .with_unit(PropertyUnit::Percent)
        .volatile(),
        PropertySpec::boolean(ids::BATTERY_CHARGING, PropertyGroup::Battery, "Charging").volatile(),
    ]
}

/// An opened Compx "BY" 2.4 GHz receiver keyboard.
pub struct ByRelayDevice {
    info: DeviceInfo,
    transport: Box<dyn Transport>,
    /// Verified key layout for known models; `None` when opened battery-only.
    model: Option<&'static KeyboardModel>,
    /// Published with `ok` status when opened battery-only for an unknown model byte.
    hint: Option<String>,
    /// Timestamp of the last hardware `0x4A` battery query (for 60 s rate limiting).
    last_battery_query: Option<Instant>,
    /// Cached reading from the last hardware `0x4A` battery query.
    last_battery: Option<BatteryReading>,
    /// Minimum interval between hardware `0x4A` queries.
    battery_min_interval: Duration,
    /// Pause before retrying a silent battery query once.
    retry_wait: Duration,
    closed: bool,
}

impl ByRelayDevice {
    /// Run the read-only open sequence and construct the device.
    ///
    /// 1. Presence: the battery query `0x4A` (asked twice), the one read the owner's F75
    ///    receiver is measured to answer. Silence fails with reason `"offline"` so the
    ///    engine keeps retrying.
    /// 2. Identity: the model query `0x05` (two request forms, see
    ///    [`session::query_model`]).
    ///    - Known model byte (currently `0xCD` for Aula F75): keyboard matrix zone with live
    ///      `0x88` Direct frames and battery properties.
    ///    - Any other model byte: battery-only (no zones, lighting disabled, `model`
    ///      reports the hex byte, `status_hint()` explains why).
    ///    - No usable model reply although the battery query was answered: opens with the
    ///      Aula F75 layout (the keyboard this receiver id and descriptor ship with), `model`
    ///      reads `unverified`, and `status_hint()` says so. `0x88` frames are RAM-only, so
    ///      a wrong guess only misplaces colours until the keyboard's own effect returns.
    pub fn open(transport: Box<dyn Transport>, meta: &Meta) -> Result<Self> {
        Self::open_with(transport, meta, session::RETRY_WAIT)
    }

    fn open_with(
        mut transport: Box<dyn Transport>,
        meta: &Meta,
        retry_wait: Duration,
    ) -> Result<Self> {
        let prefixed = |e: Error| {
            let mut out = Error::new(e.code(), format!("{}: {}", meta.id, e.message()));
            if let Some(reason) = e.reason() {
                out = out.with_reason(reason);
            }
            if let Some(hint) = e.hint() {
                out = out.with_hint(hint);
            }
            out
        };
        let battery =
            match session::probe_presence(transport.as_mut(), retry_wait).map_err(prefixed)? {
                session::Presence::Answered(reading) => reading,
                session::Presence::Silent => return Err(prefixed(session::offline_error())),
            };
        let battery_at = Instant::now();
        let model_byte = session::query_model(transport.as_mut(), retry_wait).map_err(prefixed)?;

        let (known, model_tag, assumed) = match model_byte {
            Some(b) => (layout::lookup_model(b), format!("0x{b:02x}"), false),
            None => {
                tracing::warn!(
                    device_id = %meta.id,
                    bus = "hid",
                    driver = DRIVER,
                    "BY relay keyboard answered the battery query but not the model query; assuming the Aula F75 layout"
                );
                (
                    Some(layout::receiver_default_model()),
                    MODEL_UNVERIFIED.to_owned(),
                    true,
                )
            }
        };

        let (vendor, name, zones, modes, caps, keepalive_interval, hint) = match known {
            Some(km) => {
                let zone: Zone = layout::build_zone(km)?;
                let mut caps = Caps::default();
                caps.direct = true;
                caps.per_led = true;
                caps.hardware_brightness = false;
                caps.resizable_zones = false;
                caps.save_to_flash = false;
                caps.hardware_modes = false;
                caps.output_format = OutputFormat::Rgb;
                (
                    km.vendor.to_owned(),
                    km.name.to_owned(),
                    vec![zone],
                    vec![ModeInfo::new("Direct", ModeParams::default())],
                    caps,
                    Some(KEEPALIVE_INTERVAL),
                    assumed.then(|| format!(
                        "The keyboard answered the battery query but not the model query, so Orlum assumed the {} key layout. Lighting is never saved to the keyboard; if colours land on the wrong keys, report your keyboard model.",
                        km.name
                    )),
                )
            }
            None => {
                let mut caps = Caps::default();
                caps.output_format = OutputFormat::Rgb;
                (
                    meta.manufacturer
                        .clone()
                        .unwrap_or_else(|| "Compx".to_owned()),
                    format!("{UNKNOWN_MODEL_NAME} ({model_tag})"),
                    Vec::new(),
                    Vec::new(),
                    caps,
                    None,
                    Some(format!(
                        "Keyboard reported unknown BY relay model byte {model_tag}; opened battery-only because its key layout is unknown. Lighting frames are disabled."
                    )),
                )
            }
        };

        let info = DeviceInfo {
            id: meta.id.clone(),
            kind: DeviceKind::Keyboard,
            vendor,
            name,
            location: format!("HID: {}", meta.location),
            serial: meta.serial.clone(),
            zones,
            modes,
            caps,
            min_frame_interval: MIN_FRAME_INTERVAL,
            keepalive_interval,
            model: Some(model_tag.clone()),
            firmware_version: None,
            properties: battery_properties(),
        };
        info.validate()?;

        tracing::info!(
            device_id = %meta.id,
            bus = "hid",
            driver = DRIVER,
            model = %model_tag,
            lighting = known.is_some(),
            "BY relay keyboard opened"
        );

        Ok(Self {
            info,
            transport,
            model: known,
            hint,
            last_battery_query: Some(battery_at),
            last_battery: battery,
            battery_min_interval: PROPERTY_POLL_INTERVAL,
            retry_wait: session::RETRY_WAIT,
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

    #[cfg(test)]
    fn with_test_timings(mut self, retry_wait: Duration, battery_min_interval: Duration) -> Self {
        self.retry_wait = retry_wait;
        self.battery_min_interval = battery_min_interval;
        self
    }
}

impl Device for ByRelayDevice {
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
        let Some(model) = self.model else {
            return Err(Error::unsupported(format!(
                "device '{}' ({}) is opened battery-only because its key layout is unknown",
                self.info.id,
                self.info.model.as_deref().unwrap_or("unknown model")
            )));
        };
        check_frame_len(&self.info, &frame)?;
        let Frame::Rgb(colors) = frame else {
            return Err(Error::invalid_params("BY relay keyboards take RGB frames"));
        };
        let packets = layout::encode_frame(colors, model.keys)?;
        // Always transmit the full frame: the engine worker calls `write_frame` on every
        // `keepalive_interval` tick to prevent the keyboard's firmware effect from returning.
        session::write_live_frame(self.transport.as_mut(), &packets)
    }

    fn save_to_flash(&mut self) -> Result<()> {
        Err(Error::unsupported(format!(
            "device '{}' never saves to flash: Orlum does not write flash-backed BY relay config or palette blocks",
            self.info.id
        )))
    }

    fn read_properties(&mut self, wanted: &[&str]) -> Result<Vec<(String, ParamValue)>> {
        self.check_open()?;
        let wants_level = wanted.contains(&ids::BATTERY_LEVEL);
        let wants_charging = wanted.contains(&ids::BATTERY_CHARGING);
        if !wants_level && !wants_charging {
            return Ok(Vec::new());
        }

        let due = self
            .last_battery_query
            .is_none_or(|last| last.elapsed() >= self.battery_min_interval);
        if due {
            let reading = session::query_battery(self.transport.as_mut(), self.retry_wait)?;
            self.last_battery_query = Some(Instant::now());
            self.last_battery = reading;
            if reading.is_none() {
                tracing::debug!(
                    device_id = %self.info.id,
                    bus = "hid",
                    driver = DRIVER,
                    "no battery reading from BY relay keyboard (asleep or unrecognised state)"
                );
            }
        }

        let mut out = Vec::new();
        if let Some(reading) = self.last_battery {
            if wants_level && let Some(level) = reading.level {
                out.push((
                    ids::BATTERY_LEVEL.to_owned(),
                    ParamValue::Number(f64::from(level)),
                ));
            }
            if wants_charging {
                out.push((
                    ids::BATTERY_CHARGING.to_owned(),
                    ParamValue::Bool(reading.charging),
                ));
            }
        }
        Ok(out)
    }

    fn property_poll_interval(&self) -> Option<Duration> {
        Some(PROPERTY_POLL_INTERVAL)
    }

    fn status_hint(&self) -> Option<String> {
        self.hint.clone()
    }

    fn close(&mut self) -> Result<()> {
        if !self.closed {
            self.closed = true;
            tracing::info!(
                device_id = %self.info.id,
                bus = "hid",
                driver = DRIVER,
                "BY relay keyboard released"
            );
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use orlum_core::{ErrorCode, Rgb};

    use super::*;
    use crate::hid::by_relay::layout::{
        F75_KEY_COUNT, F75_KEYS, MAX_FRAME_BODY_BYTES, MAX_FRAME_COLORS, MODEL_AULA_F75,
    };
    use crate::hid::by_relay::packet::{
        REPORT_ID, REPORT_LEN, checksum, cmd, encode_packet, parse_packet,
    };
    use crate::transport::{RecordingTransport, TransportOp};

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

    fn meta() -> Meta {
        Meta {
            id: DeviceId::new("hid", 0x3554, 0xFA09, "test").expect("id"),
            vid: 0x3554,
            pid: 0xFA09,
            manufacturer: Some("Compx".to_owned()),
            product: Some("2.4G Wireless Receiver".to_owned()),
            location: "port-1".to_owned(),
            serial: None,
        }
    }

    fn model_reply(model_byte: u8) -> Vec<u8> {
        encode_packet(
            cmd::MODEL,
            1,
            0,
            0,
            &[
                0x03, 0x00, 0x00, 0x00, 0x00, model_byte, 0x01, 0x00, 0x00, 0x00,
            ],
        )
        .expect("model reply")
        .to_vec()
    }

    /// Script a transport whose first read answers the open-time presence probe (battery
    /// `0x4A`, 100 % on battery), followed by `reads`.
    fn script<const N: usize>(reads: [Vec<u8>; N]) -> Arc<Mutex<RecordingTransport>> {
        let mut t = RecordingTransport::with_reads([battery_reply(0x64, 0x01)]);
        for r in reads {
            t.push_read(r);
        }
        Arc::new(Mutex::new(t))
    }

    /// Open without retry pauses, then forget the open-time battery reading so tests see
    /// the next battery query on the wire.
    fn open_fresh(rec: &Arc<Mutex<RecordingTransport>>) -> ByRelayDevice {
        let mut dev =
            ByRelayDevice::open_with(Box::new(Shared(rec.clone())), &meta(), Duration::ZERO)
                .expect("open");
        dev.last_battery_query = None;
        dev.last_battery = None;
        dev
    }

    fn battery_reply(level: u8, state: u8) -> Vec<u8> {
        encode_packet(cmd::BATTERY, 1, 0, 0, &[level, state])
            .expect("battery reply")
            .to_vec()
    }

    fn writes(ops: &[TransportOp]) -> Vec<Vec<u8>> {
        ops.iter()
            .filter_map(|op| match op {
                TransportOp::Write(b) => Some(b.clone()),
                _ => None,
            })
            .collect()
    }

    fn assert_all_ops_allowed(ops: &[TransportOp]) {
        for op in ops {
            match op {
                TransportOp::Write(bytes) => {
                    assert_eq!(bytes.len(), REPORT_LEN);
                    assert_eq!(bytes[0], REPORT_ID);
                    assert!(
                        cmd::ALLOWED.contains(&bytes[1]),
                        "disallowed command 0x{:02X} emitted",
                        bytes[1]
                    );
                    assert!(
                        !cmd::NEVER_SENT.contains(&bytes[1]),
                        "forbidden command 0x{:02X} emitted",
                        bytes[1]
                    );
                    assert_eq!(bytes[REPORT_LEN - 1], checksum(bytes));
                }
                TransportOp::ReadTimeout { .. } => {}
                TransportOp::SendFeatureReport(_) | TransportOp::GetFeatureReport { .. } => {
                    panic!("BY relay driver must never use HID feature reports: {op:?}");
                }
            }
        }
    }

    fn candidate_with_reports(
        vid: u16,
        pid: u16,
        usage_page: u16,
        usage: u16,
        input_reports: Vec<(u8, usize)>,
        output_reports: Vec<(u8, usize)>,
    ) -> Candidate {
        Candidate::Hid(HidCandidate {
            id: DeviceId::new("hid", vid, pid, "test").expect("id"),
            vid,
            pid,
            manufacturer: Some("Compx".to_owned()),
            product: Some("2.4G Wireless Receiver".to_owned()),
            serial: None,
            instance_id: "USB\\VID_3554&PID_FA09\\TEST".to_owned(),
            location: "port-1".to_owned(),
            interfaces: vec![HidInterface {
                path: "test-path".to_owned(),
                interface_number: 1,
                usage_page,
                usage,
                input_reports,
                output_reports,
            }],
        })
    }

    #[test]
    fn a_sleeping_keyboard_is_still_a_keyboard() {
        let c = candidate_with_reports(0x3554, 0xFA09, 0xFF02, 0x0002, Vec::new(), Vec::new());
        let detector = ByRelayDetector;
        let info = detector.offline_info(&c).expect("offline info");
        assert_eq!(info.kind, DeviceKind::Keyboard);
        assert_eq!(info.name, "2.4G Wireless Keyboard");
        assert_eq!(info.model, None);
        assert_eq!(detector.known_kind(&c), Some(DeviceKind::Keyboard));
    }

    /// Build a minimal valid HID report descriptor declaring one input and one output report
    /// on `ff02:0002` with `report_id` and `total_len` bytes (including the report-id byte).
    fn vendor_descriptor(report_id: u8, total_len: u8) -> Vec<u8> {
        let payload_len = total_len - 1;
        vec![
            0x06,
            0x02,
            0xFF, // Usage Page (0xFF02)
            0x09,
            0x02, // Usage (0x02)
            0xA1,
            0x01, // Collection (Application)
            0x85,
            report_id, // Report ID
            0x75,
            0x08, // Report Size (8)
            0x95,
            payload_len, // Report Count
            0x09,
            0x01, // Usage (0x01)
            0x81,
            0x02, // Input (Data, Var, Abs)
            0x09,
            0x01, // Usage (0x01)
            0x91,
            0x02, // Output (Data, Var, Abs)
            0xC0, // End Collection
        ]
    }

    #[test]
    fn detector_matches_20_byte_collection_and_rejects_17_byte_collection() {
        assert_eq!(DETECTOR.name(), DRIVER);
        assert_eq!(DETECTOR.stability(), Stability::Verified);

        // 20-byte report 0x13 on 3554:fa09 ff02:0002 -> matches.
        let c20 = candidate_with_reports(
            0x3554,
            0xFA09,
            0xFF02,
            0x0002,
            vec![(0x13, 20)],
            vec![(0x13, 20)],
        );
        assert!(DETECTOR.matches(&c20));
        assert_eq!(
            DETECTOR.identify(&c20).map(|id| (id.vid(), id.pid())),
            Some((0x3554, 0xFA09))
        );

        // 17-byte report 0x08 on the same VID:PID and usage -> must NOT match.
        let c17 = candidate_with_reports(
            0x3554,
            0xFA09,
            0xFF02,
            0x0002,
            vec![(0x08, 17)],
            vec![(0x08, 17)],
        );
        assert!(!DETECTOR.matches(&c17));

        // Missing input or missing output 20-byte report -> must NOT match.
        let out_only =
            candidate_with_reports(0x3554, 0xFA09, 0xFF02, 0x0002, Vec::new(), vec![(0x13, 20)]);
        assert!(!DETECTOR.matches(&out_only));

        let in_only =
            candidate_with_reports(0x3554, 0xFA09, 0xFF02, 0x0002, vec![(0x13, 20)], Vec::new());
        assert!(!DETECTOR.matches(&in_only));

        // Wrong collection (ff04:0002 feature collection) -> must NOT match.
        let ff04 = candidate_with_reports(
            0x3554,
            0xFA09,
            0xFF04,
            0x0002,
            vec![(0x13, 20)],
            vec![(0x13, 20)],
        );
        assert!(!DETECTOR.matches(&ff04));

        // Unknown VID:PID -> must NOT match even with matching reports.
        let other_pid = candidate_with_reports(
            0x3554,
            0xFA0A,
            0xFF02,
            0x0002,
            vec![(0x13, 20)],
            vec![(0x13, 20)],
        );
        assert!(!DETECTOR.matches(&other_pid));

        // ReportDescriptor verification helper agrees on 20-byte vs 17-byte descriptors.
        let id = meta().id;
        let desc20 = ReportDescriptor::parse(&vendor_descriptor(0x13, 20));
        assert!(descriptor_matches_relay(&desc20));
        assert!(check_descriptor(&desc20, &id).is_ok());

        let desc17 = ReportDescriptor::parse(&vendor_descriptor(0x08, 17));
        assert!(!descriptor_matches_relay(&desc17));
        let err = check_descriptor(&desc17, &id).expect_err("17-byte rejected");
        assert_eq!(err.code(), ErrorCode::Unsupported);
        assert_eq!(err.reason(), Some("unsupported"));
    }

    #[test]
    fn open_with_model_0xcd_sets_up_f75_matrix_and_keepalive() {
        let rec = script([model_reply(MODEL_AULA_F75)]);
        let mut dev = open_fresh(&rec);

        let info = dev.info();
        assert_eq!(info.vendor, "Aula");
        assert_eq!(info.name, "Aula F75");
        assert_eq!(info.kind, DeviceKind::Keyboard);
        assert_eq!(info.model.as_deref(), Some("0xcd"));
        assert_eq!(info.zones.len(), 1);
        assert_eq!(info.zones[0].name(), "Keys");
        assert_eq!(info.zones[0].len(), F75_KEY_COUNT);
        assert_eq!(info.modes.len(), 1);
        assert_eq!(info.modes[0].name, "Direct");
        assert!(info.caps.direct && info.caps.per_led);
        assert!(!info.caps.hardware_modes && !info.caps.save_to_flash);
        assert_eq!(info.min_frame_interval, MIN_FRAME_INTERVAL);
        assert_eq!(info.keepalive_interval, Some(KEEPALIVE_INTERVAL));
        assert_eq!(dev.property_poll_interval(), Some(PROPERTY_POLL_INTERVAL));
        assert_eq!(dev.status_hint(), None);

        // Open sent only the read-only battery probe `13 4a 01 00 ... 5e` and the model
        // query `13 05 01 00 ... 19`.
        let ops = rec.lock().expect("lock").take_ops();
        assert_all_ops_allowed(&ops);
        let mut battery = vec![0u8; REPORT_LEN];
        battery[..4].copy_from_slice(&[0x13, 0x4A, 0x01, 0x00]);
        battery[19] = 0x5E;
        let mut model = vec![0u8; REPORT_LEN];
        model[..4].copy_from_slice(&[0x13, 0x05, 0x01, 0x00]);
        model[19] = 0x19;
        assert_eq!(writes(&ops), vec![battery, model]);

        // Only Direct mode (index 0) is supported; save_to_flash is unsupported.
        assert!(dev.set_mode(0, &ModeSettings::default()).is_ok());
        assert_eq!(
            dev.set_mode(1, &ModeSettings::default())
                .expect_err("no mode 1")
                .code(),
            ErrorCode::NotFound
        );
        assert_eq!(
            dev.save_to_flash().expect_err("no flash").code(),
            ErrorCode::Unsupported
        );

        // Close sends nothing.
        dev.close().expect("close");
        assert!(rec.lock().expect("lock").take_ops().is_empty());
    }

    #[test]
    fn open_with_unknown_model_is_battery_only_and_refuses_lighting() {
        let rec = script([model_reply(0xA4), battery_reply(0x61, 0x01)]);
        let mut dev = open_fresh(&rec);

        let info = dev.info();
        assert!(info.is_zoneless(), "unknown model must have no zones");
        assert!(info.modes.is_empty());
        assert!(!info.caps.direct && !info.caps.per_led);
        assert_eq!(info.keepalive_interval, None);
        assert_eq!(info.model.as_deref(), Some("0xa4"));
        assert!(
            dev.status_hint()
                .is_some_and(|h| h.contains("0xa4") && h.contains("battery-only"))
        );

        rec.lock().expect("lock").clear();
        // Lighting frame must be rejected without writing a single byte.
        let err = dev
            .write_frame(Frame::Rgb(&[]))
            .expect_err("lighting refused");
        assert_eq!(err.code(), ErrorCode::Unsupported);
        assert!(rec.lock().expect("lock").take_ops().is_empty());

        // Battery read still works.
        let values = dev
            .read_properties(&[ids::BATTERY_LEVEL, ids::BATTERY_CHARGING])
            .expect("battery");
        assert_eq!(
            values,
            vec![
                (ids::BATTERY_LEVEL.to_owned(), ParamValue::Number(97.0)),
                (ids::BATTERY_CHARGING.to_owned(), ParamValue::Bool(false)),
            ]
        );
        assert_all_ops_allowed(&rec.lock().expect("lock").take_ops());
    }

    #[test]
    fn battery_read_golden_bytes_charging_and_rate_limiting() {
        // Measured on owner's F75: 100%, on battery (0x01).
        let rec = script([model_reply(MODEL_AULA_F75), battery_reply(0x64, 0x01)]);
        let mut dev = open_fresh(&rec);
        rec.lock().expect("lock").clear();

        let values = dev
            .read_properties(&[ids::BATTERY_LEVEL, ids::BATTERY_CHARGING])
            .expect("read");
        assert_eq!(
            values,
            vec![
                (ids::BATTERY_LEVEL.to_owned(), ParamValue::Number(100.0)),
                (ids::BATTERY_CHARGING.to_owned(), ParamValue::Bool(false)),
            ]
        );
        let ops = rec.lock().expect("lock").take_ops();
        assert_all_ops_allowed(&ops);
        let mut want_query = vec![0u8; REPORT_LEN];
        want_query[..4].copy_from_slice(&[0x13, 0x4A, 0x01, 0x00]);
        want_query[19] = 0x5E;
        assert_eq!(writes(&ops), vec![want_query]);

        // Immediate second read within 60 s must return cached reading with zero bus writes.
        let cached = dev
            .read_properties(&[ids::BATTERY_LEVEL, ids::BATTERY_CHARGING])
            .expect("cached");
        assert_eq!(cached, values);
        assert!(
            rec.lock().expect("lock").take_ops().is_empty(),
            "rate limit must prevent back-to-back battery queries"
        );

        // On the cable (state 0x10): charging = true, level omitted (receiver pins at 100).
        let rec2 = script([model_reply(MODEL_AULA_F75), battery_reply(0x64, 0x10)]);
        let mut dev2 = open_fresh(&rec2).with_test_timings(Duration::ZERO, PROPERTY_POLL_INTERVAL);
        rec2.lock().expect("lock").clear();
        let cable = dev2
            .read_properties(&[ids::BATTERY_LEVEL, ids::BATTERY_CHARGING])
            .expect("cable");
        assert_eq!(
            cable,
            vec![(ids::BATTERY_CHARGING.to_owned(), ParamValue::Bool(true))]
        );
        assert_all_ops_allowed(&rec2.lock().expect("lock").take_ops());
    }

    #[test]
    fn solid_frame_and_keepalive_resend() {
        let rec = script([model_reply(MODEL_AULA_F75)]);
        let mut dev = open_fresh(&rec);
        rec.lock().expect("lock").clear();

        let red = vec![Rgb::new(255, 0, 0); F75_KEY_COUNT];
        dev.write_frame(Frame::Rgb(&red)).expect("solid red");
        // Calling write_frame again with the same frame (engine keepalive) must re-send.
        dev.write_frame(Frame::Rgb(&red)).expect("keepalive resend");

        let ops = rec.lock().expect("lock").take_ops();
        assert_all_ops_allowed(&ops);
        let mut want = vec![0u8; REPORT_LEN];
        want[..8].copy_from_slice(&[0x13, 0x88, 0x01, 0x00, 0x23, 0xFF, 0x00, 0x00]);
        want[19] = 0xBE;
        assert_eq!(writes(&ops), vec![want.clone(), want]);
    }

    #[test]
    fn two_colour_frame_golden_bytes() {
        let rec = script([model_reply(MODEL_AULA_F75)]);
        let mut dev = open_fresh(&rec);
        rec.lock().expect("lock").clear();

        // Escape (slot 0x00) = red, Space (slot 0x23) = dark blue, all other keys black.
        let mut frame = vec![Rgb::BLACK; F75_KEY_COUNT];
        let esc_idx = F75_KEYS.iter().position(|k| k.slot == 0x00).expect("Esc");
        let space_idx = F75_KEYS.iter().position(|k| k.slot == 0x23).expect("Space");
        frame[esc_idx] = Rgb::new(0xFF, 0x00, 0x00);
        frame[space_idx] = Rgb::new(0x00, 0x00, 0x8B);

        dev.write_frame(Frame::Rgb(&frame)).expect("two-colour");
        let ops = rec.lock().expect("lock").take_ops();
        assert_all_ops_allowed(&ops);

        // Body: [ff, 00, 00, 01, 00,  00, 00, 8b, 01, 23] (10 bytes, fits in 1 packet).
        // Header: 13 88 01 00 1a. Checksum = (13+88+01+00+1a+ff+01+8b+01+23) & ff = 0x65.
        let mut want = vec![0u8; REPORT_LEN];
        want[..15].copy_from_slice(&[
            0x13, 0x88, 0x01, 0x00, 0x1A, 0xFF, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x8B, 0x01,
            0x23,
        ]);
        want[19] = 0x65;
        assert_eq!(writes(&ops), vec![want]);
    }

    #[test]
    fn frame_with_more_than_37_colours_merges_within_limit_and_stays_allowed() {
        let rec = script([model_reply(MODEL_AULA_F75)]);
        let mut dev = open_fresh(&rec);
        rec.lock().expect("lock").clear();

        let frame: Vec<Rgb> = (0..F75_KEY_COUNT)
            .map(|i| {
                Rgb::new(
                    (i as u8) * 3 + 1,
                    ((i * 5) % 251 + 1) as u8,
                    255 - (i as u8) * 2,
                )
            })
            .collect();
        dev.write_frame(Frame::Rgb(&frame)).expect("80 colours");

        let ops = rec.lock().expect("lock").take_ops();
        assert_all_ops_allowed(&ops);
        let sent = writes(&ops);
        let mut body = Vec::new();
        for (idx, raw) in sent.iter().enumerate() {
            let p = parse_packet(raw).expect("valid packet");
            assert_eq!(usize::from(p.total), sent.len());
            assert_eq!(usize::from(p.index), idx);
            body.extend_from_slice(&p.body);
        }
        assert!(body.len() <= MAX_FRAME_BODY_BYTES);
        let mut offset = 0usize;
        let mut groups = 0usize;
        while offset < body.len() {
            let count = usize::from(body[offset + 3]);
            offset += 4 + count;
            groups += 1;
        }
        assert_eq!(offset, body.len());
        assert!(groups <= MAX_FRAME_COLORS);
    }

    #[test]
    fn no_emitted_packet_ever_uses_command_outside_allow_list() {
        // Exercise every device operation end-to-end (open, battery, solid, two-colour,
        // >37-colour, off, set_mode, save_to_flash, close) and assert every emitted packet
        // uses only `{0x05, 0x4A, 0x88}` and never uses feature reports.
        let rec = script([model_reply(MODEL_AULA_F75), battery_reply(0x55, 0x01)]);
        let mut dev = open_fresh(&rec);
        let _ = dev.read_properties(&[ids::BATTERY_LEVEL, ids::BATTERY_CHARGING]);
        let _ = dev.set_mode(0, &ModeSettings::default());
        let _ = dev.write_frame(Frame::Rgb(&vec![Rgb::new(10, 20, 30); F75_KEY_COUNT]));
        let mut two = vec![Rgb::BLACK; F75_KEY_COUNT];
        two[0] = Rgb::new(255, 0, 0);
        two[1] = Rgb::new(0, 0, 255);
        let _ = dev.write_frame(Frame::Rgb(&two));
        let many: Vec<Rgb> = (0..F75_KEY_COUNT)
            .map(|i| Rgb::new((i as u8) + 1, 100, 200))
            .collect();
        let _ = dev.write_frame(Frame::Rgb(&many));
        let _ = dev.write_frame(Frame::Rgb(&vec![Rgb::BLACK; F75_KEY_COUNT]));
        let _ = dev.save_to_flash();
        let _ = dev.close();

        let ops = rec.lock().expect("lock").take_ops();
        assert!(!writes(&ops).is_empty());
        assert_all_ops_allowed(&ops);
    }

    #[test]
    fn detector_precedes_packs_and_respects_gate_for_20_vs_17_byte() {
        struct TableBus(crate::DriverGate);
        impl crate::Bus for TableBus {
            fn name(&self) -> &'static str {
                "hid"
            }
            fn scan(&self) -> Result<Vec<Candidate>> {
                Ok(Vec::new())
            }
            fn detectors(&self) -> &'static [&'static dyn Detector] {
                *crate::hid::HID_DETECTORS
            }
            fn gate(&self) -> &crate::DriverGate {
                &self.0
            }
        }

        let c20 = candidate_with_reports(
            0x3554,
            0xFA09,
            0xFF02,
            0x0002,
            vec![(0x13, 20)],
            vec![(0x13, 20)],
        );
        let c17 = candidate_with_reports(
            0x3554,
            0xFA09,
            0xFF02,
            0x0002,
            vec![(0x08, 17)],
            vec![(0x08, 17)],
        );

        // When experimental drivers are enabled, by_relay_keyboard beats compx_keyboard_battery
        // on 20-byte collections, and never matches 17-byte collections.
        let all_bus = TableBus(crate::DriverGate::allow_all());
        assert!(matches!(
            crate::find_claim(&all_bus, &c20),
            Some(crate::Claim::Open(d)) if d.name() == DRIVER
        ));
        assert!(matches!(
            crate::find_claim(&all_bus, &c17),
            Some(crate::Claim::Open(d)) if d.name() != DRIVER
        ));

        // With the default gate, the verified driver opens the 20-byte receiver directly.
        let default_bus = TableBus(crate::DriverGate::default());
        assert!(matches!(
            crate::find_claim(&default_bus, &c20),
            Some(crate::Claim::Open(d)) if d.name() == DRIVER
        ));

        // Disabling by_relay_keyboard and enabling compx_keyboard_battery falls through to the pack.
        let mut pack_only = crate::DriverGate::default();
        pack_only.enable.insert("compx_keyboard_battery".to_owned());
        pack_only.disable.insert(DRIVER.to_owned());
        let pack_bus = TableBus(pack_only);
        assert!(matches!(
            crate::find_claim(&pack_bus, &c20),
            Some(crate::Claim::Open(d)) if d.name() == "compx_keyboard_battery"
        ));
    }

    #[test]
    fn silent_keyboard_on_open_is_offline_and_silent_battery_is_unavailable() {
        let rec = Arc::new(Mutex::new(RecordingTransport::with_reads([
            Vec::new(),
            Vec::new(),
        ])));
        let err = ByRelayDevice::open_with(Box::new(Shared(rec.clone())), &meta(), Duration::ZERO)
            .err()
            .expect("offline");
        assert_eq!(err.reason(), Some("offline"));
        // A silent keyboard is asked only the battery question, twice; never the model query.
        let sent = writes(&rec.lock().expect("lock").take_ops());
        assert_eq!(sent.len(), 2);
        assert!(sent.iter().all(|w| w[1] == cmd::BATTERY));
        assert_eq!(
            crate::classify_open_error(&err),
            Some(orlum_core::DeviceStatus::Offline)
        );

        let rec = script([model_reply(MODEL_AULA_F75), Vec::new(), Vec::new()]);
        let mut dev = open_fresh(&rec).with_test_timings(Duration::ZERO, PROPERTY_POLL_INTERVAL);
        rec.lock().expect("lock").clear();
        let values = dev
            .read_properties(&[ids::BATTERY_LEVEL, ids::BATTERY_CHARGING])
            .expect("silence is unavailable, not an error");
        assert!(values.is_empty());
        assert_eq!(writes(&rec.lock().expect("lock").take_ops()).len(), 2);

        // Immediate retry within 60 s is suppressed by the rate limit.
        assert!(
            dev.read_properties(&[ids::BATTERY_LEVEL])
                .expect("rate-limited")
                .is_empty()
        );
        assert!(rec.lock().expect("lock").take_ops().is_empty());
    }

    #[test]
    fn closed_device_refuses_operations_and_sends_nothing() {
        let rec = script([model_reply(MODEL_AULA_F75)]);
        let mut dev = open_fresh(&rec);
        rec.lock().expect("lock").clear();

        dev.close().expect("close");
        dev.close().expect("close again");
        assert!(dev.set_mode(0, &ModeSettings::default()).is_err());
        assert!(
            dev.write_frame(Frame::Rgb(&vec![Rgb::BLACK; F75_KEY_COUNT]))
                .is_err()
        );
        assert!(dev.read_properties(&[ids::BATTERY_LEVEL]).is_err());
        assert!(rec.lock().expect("lock").take_ops().is_empty());
    }

    #[test]
    fn battery_answer_without_model_answer_opens_as_unverified_f75() {
        // Presence answered (100 % on battery), both model query forms silent.
        let rec = script([Vec::new(), Vec::new()]);
        let mut dev =
            ByRelayDevice::open_with(Box::new(Shared(rec.clone())), &meta(), Duration::ZERO)
                .expect("open");
        let info = dev.info();
        assert_eq!(info.name, "Aula F75");
        assert_eq!(info.model.as_deref(), Some(MODEL_UNVERIFIED));
        assert_eq!(info.zones[0].len(), F75_KEY_COUNT);
        assert!(info.caps.direct);
        assert!(
            dev.status_hint()
                .is_some_and(|h| h.contains("model query") && h.contains("Aula F75"))
        );
        let sent = writes(&rec.lock().expect("lock").take_ops());
        assert_eq!(
            sent.iter().map(|w| (w[1], w[2])).collect::<Vec<_>>(),
            vec![(0x4A, 0x01), (0x05, 0x01), (0x05, 0x00)]
        );

        // The open-time battery answer is reused: no second query within the rate limit.
        let values = dev
            .read_properties(&[ids::BATTERY_LEVEL, ids::BATTERY_CHARGING])
            .expect("cached");
        assert_eq!(
            values,
            vec![
                (ids::BATTERY_LEVEL.to_owned(), ParamValue::Number(100.0)),
                (ids::BATTERY_CHARGING.to_owned(), ParamValue::Bool(false)),
            ]
        );
        assert!(rec.lock().expect("lock").take_ops().is_empty());

        // Lighting works with the assumed layout and stays within the allow-list.
        dev.write_frame(Frame::Rgb(&vec![Rgb::new(1, 2, 3); F75_KEY_COUNT]))
            .expect("frame");
        assert_all_ops_allowed(&rec.lock().expect("lock").take_ops());
    }
}
