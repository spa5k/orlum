// SPDX-License-Identifier: GPL-3.0-or-later
// Ported from OpenRGB: Controllers/CorsairICueLinkController/CorsairICueLinkController.cpp @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Ported from OpenRGB: Controllers/CorsairICueLinkController/CorsairICueLinkProtocol.h @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Ported from OpenRGB: Controllers/CorsairICueLinkController/RGBController_CorsairICueLink.cpp @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Ported from OpenRGB: Controllers/CorsairICueLinkController/CorsairICueLinkControllerDetect.cpp @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Upstream copyright: Aiden Vigue (acvigue), 2025; Adam Honse <calcprogrammer1@gmail.com>, 2025;
// Nikola Jurkovic (jurkovic.nikola), 2025; part of the OpenRGB project.
// Copyright (C) 2026 Lightsmith contributors
//! `corsair_icue_link`: the iCUE LINK System Hub (`1b1c:0c3f`). Experimental.
//!
//! Writes are 513 bytes (report id 0, `0x00`, `0x01`, command from byte 3), replies 512
//! bytes. The hub is in software mode while open:
//!
//! - open: firmware `02 13`; software mode `01 03 00 02`; children: close endpoint
//!   `05 01 01 36`, open endpoint `0D 01 36`, read `08 01` until the reply carries data type
//!   `21 00`, close endpoint. The reply has the channel count at byte 6 and, from byte 7,
//!   one 8-byte record per channel (type at 2, model at 3, id length at 7) followed by the
//!   child's id string.
//! - frame: close endpoint `05 01 01 22`, open the colour endpoint `0D 00 22`, then the
//!   payload (length + 2 LE, two zero bytes, data type `12 00`, RGB triplets) in chunks of
//!   at most 508 bytes, the first with `06 00`, the rest with `07 00`; close endpoint.
//! - close: hardware mode `01 03 00 01`, also when the device is dropped.
//!
//! The colours of all children go back to back in zone order. A child type the driver does
//! not know has an unknown LED count, so it and every child after it on the chain are left
//! out (each logged at debug) rather than guessed. Fan and pump speed endpoints are never
//! touched.

use std::time::Duration;

use lightsmith_core::{
    DeviceId, DeviceInfo, DeviceKind, Error, ModeInfo, ModeParams, ModeSettings, Result, Rgb, Zone,
};

use super::{VID, direct_caps, find_interface, hid, traffic_lock, unsupported, with_device};
use crate::hid::{HidCandidate, HidInterface};
use crate::transport::Transport;
use crate::{Candidate, Detector, Device, Frame, Stability, check_frame_len};

/// Driver name.
pub const DRIVER: &str = "corsair_icue_link";
/// iCUE LINK System Hub PID.
pub const PID: u16 = 0x0C3F;
/// USB interface of the vendor collection.
pub const INTERFACE: i32 = 0;
/// Vendor usage page.
pub const USAGE_PAGE: u16 = 0xFF42;
/// Vendor usage.
pub const USAGE: u16 = 0x0001;

/// Output report length (report id included).
pub const WRITE_LEN: usize = 513;
/// Input report length.
pub const READ_LEN: usize = 512;
/// Largest payload chunk per write command.
pub const MAX_CHUNK: usize = 508;

pub const CMD_OPEN_ENDPOINT: [u8; 2] = [0x0D, 0x01];
pub const CMD_OPEN_COLOR_ENDPOINT: [u8; 2] = [0x0D, 0x00];
pub const CMD_CLOSE_ENDPOINT: [u8; 3] = [0x05, 0x01, 0x01];
pub const CMD_FIRMWARE: [u8; 2] = [0x02, 0x13];
pub const CMD_SOFTWARE_MODE: [u8; 4] = [0x01, 0x03, 0x00, 0x02];
pub const CMD_HARDWARE_MODE: [u8; 4] = [0x01, 0x03, 0x00, 0x01];
pub const CMD_WRITE_COLOR: [u8; 2] = [0x06, 0x00];
pub const CMD_WRITE_COLOR_NEXT: [u8; 2] = [0x07, 0x00];
pub const CMD_READ: [u8; 2] = [0x08, 0x01];

/// Child enumeration endpoint and its data type.
pub const ENDPOINT_DEVICES: u8 = 0x36;
pub const DATA_TYPE_DEVICES: [u8; 2] = [0x21, 0x00];
/// Colour endpoint and its data type.
pub const ENDPOINT_COLORS: u8 = 0x22;
pub const DATA_TYPE_COLORS: [u8; 2] = [0x12, 0x00];

/// Child type of the pump LCD ring, placed after its AIO's zone.
const TYPE_PUMP_LCD: u8 = 0x06;
/// AIO child types (iCUE LINK H-series, TITAN).
const AIO_TYPES: [u8; 2] = [0x07, 0x11];

const REPLY_TIMEOUT: Duration = Duration::from_millis(1000);
const READ_RETRIES: usize = 5;

/// Several 513-byte reports with replies per frame.
pub const MIN_FRAME_INTERVAL: Duration = Duration::from_millis(50);
/// Upstream re-sends colours after 5 s without a frame.
pub const KEEPALIVE: Duration = Duration::from_secs(3);

/// One known child type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChildType {
    pub kind: u8,
    pub model: u8,
    pub name: &'static str,
    /// LEDs on the colour chain (0: none).
    pub leds: u16,
    /// Reported twice (as itself and as part of its pump); never gets LEDs of its own.
    pub internal: bool,
}

const fn child(kind: u8, model: u8, name: &'static str, leds: u16) -> ChildType {
    ChildType {
        kind,
        model,
        name,
        leds,
        internal: false,
    }
}

/// Child types and their LED counts. From OpenRGB's table, except: the XG3 HYBRID is left
/// out (OpenRGB says 0 LEDs and asks for reports, OpenLinkHub says 22), and the XC7 ELITE
/// model 1, the Commander DUO and the HX PSUs are added from OpenLinkHub's device database
/// (protocol facts only).
pub static CHILD_TYPES: &[ChildType] = &[
    child(0x05, 0x02, "iCUE LINK 5000T RGB", 160),
    child(0x05, 0x01, "iCUE LINK 9000D RGB AIRFLOW", 22),
    child(0x05, 0x00, "iCUE LINK ADAPTER", 0),
    child(0x06, 0x00, "iCUE LINK COOLER PUMP LCD", 24),
    child(0x11, 0x00, "iCUE LINK TITAN 240", 20),
    child(0x11, 0x04, "iCUE LINK TITAN 240", 20),
    child(0x07, 0x00, "iCUE LINK H100i RGB", 20),
    child(0x07, 0x04, "iCUE LINK H100i RGB", 20),
    child(0x11, 0x01, "iCUE LINK TITAN 280", 20),
    child(0x07, 0x01, "iCUE LINK H115i RGB", 20),
    child(0x11, 0x02, "iCUE LINK TITAN 360", 20),
    child(0x11, 0x05, "iCUE LINK TITAN 360", 20),
    child(0x07, 0x02, "iCUE LINK H150i RGB", 20),
    child(0x07, 0x05, "iCUE LINK H150i RGB", 20),
    child(0x11, 0x03, "iCUE LINK TITAN 420", 20),
    child(0x07, 0x03, "iCUE LINK H170i RGB", 20),
    child(0x10, 0x00, "VRM COOLER MODULE", 0),
    child(0x02, 0x00, "iCUE LINK LX RGB", 18),
    child(0x14, 0x00, "ORIGIN OA", 0),
    child(0x01, 0x00, "iCUE LINK QX RGB", 34),
    child(0x13, 0x00, "iCUE LINK RX", 0),
    child(0x04, 0x00, "iCUE LINK RX MAX", 0),
    child(0x0F, 0x00, "iCUE LINK RX RGB", 8),
    child(0x03, 0x00, "iCUE LINK RX RGB MAX", 8),
    child(0x09, 0x00, "iCUE LINK XC7 ELITE", 24),
    child(0x09, 0x01, "iCUE LINK XC7 ELITE", 24),
    child(0x0C, 0x00, "iCUE LINK XD5 ELITE", 22),
    ChildType {
        internal: true,
        ..child(0x0E, 0x00, "iCUE LINK XD5 ELITE LCD", 22)
    },
    child(0x19, 0x00, "iCUE LINK XD6 ELITE", 22),
    child(0x0D, 0x00, "iCUE LINK XG7 RGB", 16),
    child(0x1B, 0x00, "iCUE LINK COMMANDER DUO", 0),
    child(0x0B, 0x00, "HX1000i", 0),
    child(0x0B, 0x01, "HX1200i", 0),
    child(0x0B, 0x02, "HX1500i", 0),
];

/// The known type for a child, if any.
pub fn child_type(kind: u8, model: u8) -> Option<&'static ChildType> {
    CHILD_TYPES
        .iter()
        .find(|c| c.kind == kind && c.model == model)
}

/// One child the hub reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Child {
    /// Channel on the hub, from 1.
    pub channel: usize,
    pub kind: u8,
    pub model: u8,
}

/// Parse the reply to a read of the device endpoint (the whole 512-byte input report).
pub fn parse_children(reply: &[u8]) -> Result<Vec<Child>> {
    if reply.len() < 7 || reply[4..6] != DATA_TYPE_DEVICES {
        return Err(Error::device_io(
            "the iCUE LINK hub did not answer the device list request",
        ));
    }
    let count = usize::from(reply[6]);
    let records = &reply[7..];
    let mut children = Vec::new();
    let mut pos = 0usize;
    for channel in 1..=count {
        let Some(rec) = records.get(pos..pos + 8) else {
            tracing::debug!(
                bus = "hid",
                driver = DRIVER,
                channel,
                "device list truncated; later channels left out"
            );
            break;
        };
        let id_len = usize::from(rec[7]);
        if id_len == 0 {
            pos += 8;
            continue;
        }
        children.push(Child {
            channel,
            kind: rec[2],
            model: rec[3],
        });
        pos += 8 + id_len;
    }
    Ok(children)
}

/// One zone of the hub: name and LED count, in wire order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZonePlan {
    pub name: String,
    pub leds: u16,
}

/// Zones for `children` in wire order. Children without LEDs get none; a pump LCD follows
/// the first AIO's zone (and gets none without an AIO); an unknown type ends the plan.
pub fn plan_zones(children: &[Child]) -> Vec<ZonePlan> {
    let zone = |c: &Child, t: &ChildType| ZonePlan {
        name: format!("{} #{}", t.name, c.channel),
        leds: t.leds,
    };
    let lcds: Vec<ZonePlan> = children
        .iter()
        .filter(|c| c.kind == TYPE_PUMP_LCD)
        .filter_map(|c| child_type(c.kind, c.model).map(|t| zone(c, t)))
        .collect();
    let mut lcds_placed = false;
    let mut plan = Vec::new();
    for (i, c) in children.iter().enumerate() {
        let Some(t) = child_type(c.kind, c.model) else {
            tracing::debug!(
                bus = "hid",
                driver = DRIVER,
                channel = c.channel,
                child_type = format_args!("{:#04x}", c.kind),
                model = format_args!("{:#04x}", c.model),
                "unknown iCUE LINK child type: no zone"
            );
            for later in &children[i + 1..] {
                tracing::debug!(
                    bus = "hid",
                    driver = DRIVER,
                    channel = later.channel,
                    child_type = format_args!("{:#04x}", later.kind),
                    "child after an unknown type: no zone (its LED offset is unknown)"
                );
            }
            break;
        };
        if t.internal || t.leds == 0 || t.kind == TYPE_PUMP_LCD {
            continue;
        }
        plan.push(zone(c, t));
        if AIO_TYPES.contains(&t.kind) && !lcds_placed {
            plan.extend(lcds.iter().cloned());
            lcds_placed = true;
        }
    }
    plan
}

/// Colour payload: length + 2 (LE), two zero bytes, data type, RGB triplets.
pub fn color_payload(colors: &[Rgb]) -> Result<Vec<u8>> {
    let len = u16::try_from(colors.len() * 3 + 2)
        .map_err(|_| Error::invalid_params("iCUE LINK colour payload too long"))?;
    let mut out = Vec::with_capacity(6 + colors.len() * 3);
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(&[0x00, 0x00]);
    out.extend_from_slice(&DATA_TYPE_COLORS);
    out.extend(colors.iter().flat_map(|c| [c.r, c.g, c.b]));
    Ok(out)
}

/// Protocol state of an opened hub.
#[derive(Debug, Default)]
pub struct Session {
    pub firmware: (u8, u8, u16),
    pub children: Vec<Child>,
}

/// Send `command` + `data`; return the reply (zeros when none came).
fn command(t: &mut dyn Transport, cmd: &[u8], data: &[u8]) -> Result<Vec<u8>> {
    let mut buf = vec![0u8; WRITE_LEN];
    buf[2] = 0x01;
    buf[3..3 + cmd.len()].copy_from_slice(cmd);
    let at = 3 + cmd.len();
    buf[at..at + data.len()].copy_from_slice(data);
    t.write(&buf)?;
    let mut reply = vec![0u8; READ_LEN];
    t.read_timeout(&mut reply, REPLY_TIMEOUT)?;
    Ok(reply)
}

/// Read an endpoint: close, open, read until the data type matches, close.
fn read_endpoint(t: &mut dyn Transport, endpoint: u8, data_type: [u8; 2]) -> Result<Vec<u8>> {
    command(t, &CMD_CLOSE_ENDPOINT, &[endpoint])?;
    command(t, &CMD_OPEN_ENDPOINT, &[endpoint])?;
    let mut reply = command(t, &CMD_READ, &[])?;
    let mut tries = 0;
    while reply[4] != data_type[0] && tries < READ_RETRIES {
        reply.fill(0);
        t.read_timeout(&mut reply, REPLY_TIMEOUT)?;
        tries += 1;
    }
    command(t, &CMD_CLOSE_ENDPOINT, &[endpoint])?;
    Ok(reply)
}

impl Session {
    /// Run the open sequence: firmware, software mode, child list.
    pub fn open(t: &mut dyn Transport) -> Result<Self> {
        let _guard = traffic_lock();
        let fw = command(t, &CMD_FIRMWARE, &[])?;
        let mut session = Self {
            firmware: (fw[4], fw[5], u16::from_le_bytes([fw[6], fw[7]])),
            children: Vec::new(),
        };
        command(t, &CMD_SOFTWARE_MODE, &[])?;
        let reply = read_endpoint(t, ENDPOINT_DEVICES, DATA_TYPE_DEVICES)?;
        session.children = parse_children(&reply)?;
        Ok(session)
    }

    /// Send one frame of colours in zone order.
    pub fn write_colors(&self, t: &mut dyn Transport, colors: &[Rgb]) -> Result<()> {
        let payload = color_payload(colors)?;
        let _guard = traffic_lock();
        command(t, &CMD_CLOSE_ENDPOINT, &[ENDPOINT_COLORS])?;
        command(t, &CMD_OPEN_COLOR_ENDPOINT, &[ENDPOINT_COLORS])?;
        for (i, chunk) in payload.chunks(MAX_CHUNK).enumerate() {
            let cmd = if i == 0 {
                CMD_WRITE_COLOR
            } else {
                CMD_WRITE_COLOR_NEXT
            };
            command(t, &cmd, chunk)?;
        }
        command(t, &CMD_CLOSE_ENDPOINT, &[ENDPOINT_COLORS])?;
        Ok(())
    }

    /// Hand lighting back to the hub.
    pub fn close(t: &mut dyn Transport) -> Result<()> {
        let _guard = traffic_lock();
        command(t, &CMD_HARDWARE_MODE, &[])?;
        Ok(())
    }
}

/// The iCUE LINK detector.
pub static DETECTOR: ICueLinkDetector = ICueLinkDetector;

/// Claims `1b1c:0c3f` on interface 0, usage page `0xFF42` usage 1.
pub struct ICueLinkDetector;

/// The vendor collection of `h`, if any.
pub fn vendor_interface(h: &HidCandidate) -> Option<&HidInterface> {
    find_interface(h, INTERFACE, USAGE_PAGE, Some(USAGE))
}

impl Detector for ICueLinkDetector {
    fn name(&self) -> &'static str {
        DRIVER
    }

    fn stability(&self) -> Stability {
        Stability::Experimental
    }

    fn matches(&self, c: &Candidate) -> bool {
        hid(c).is_some_and(|h| h.vid == VID && h.pid == PID && vendor_interface(h).is_some())
    }

    fn identify(&self, c: &Candidate) -> Option<DeviceId> {
        hid(c).map(|h| h.id.clone())
    }

    fn open(&self, c: &Candidate) -> Result<Box<dyn Device>> {
        let h = hid(c).ok_or_else(|| Error::internal("corsair_icue_link: not a HID candidate"))?;
        open_hid(h)
    }
}

#[cfg(windows)]
fn open_hid(h: &HidCandidate) -> Result<Box<dyn Device>> {
    let iface = vendor_interface(h).ok_or_else(|| {
        unsupported(
            format!("{} has no iCUE LINK vendor collection", h.id),
            "expected HID interface 0, usage page 0xFF42 usage 1",
        )
    })?;
    let transport = super::open_transport(iface, &format!("iCUE LINK interface of {}", h.id))?;
    Ok(Box::new(ICueLinkDevice::open(transport, h)?))
}

#[cfg(not(windows))]
fn open_hid(h: &HidCandidate) -> Result<Box<dyn Device>> {
    Err(unsupported(
        format!("HID devices are not supported on this OS ({})", h.id),
        "the Corsair iCUE LINK hub is only supported on Windows",
    ))
}

/// An opened iCUE LINK System Hub.
pub struct ICueLinkDevice {
    info: DeviceInfo,
    transport: Box<dyn Transport>,
    session: Session,
    closed: bool,
}

impl ICueLinkDevice {
    /// Run the open sequence on `transport` and build the device.
    pub fn open(mut transport: Box<dyn Transport>, h: &HidCandidate) -> Result<Self> {
        let opened = Session::open(transport.as_mut()).and_then(|session| {
            let zones = plan_zones(&session.children)
                .into_iter()
                .map(|z| Zone::linear(z.name, usize::from(z.leds), None))
                .collect::<Result<Vec<_>>>()?;
            Ok((session, zones))
        });
        let (session, zones) = match opened {
            Ok(v) => v,
            Err(e) => {
                // Software mode may already be on: hand the hub back before failing.
                let _ = Session::close(transport.as_mut());
                return Err(with_device(&h.id, &e));
            }
        };
        let (major, minor, patch) = session.firmware;
        let info = DeviceInfo {
            id: h.id.clone(),
            kind: DeviceKind::FanHub,
            vendor: "Corsair".into(),
            name: "Corsair iCUE LINK System Hub".into(),
            location: format!("HID: {}", h.location),
            serial: h.serial.clone(),
            zones,
            modes: vec![ModeInfo::new("Direct", ModeParams::default())],
            caps: direct_caps(),
            min_frame_interval: MIN_FRAME_INTERVAL,
            keepalive_interval: Some(KEEPALIVE),
            model: None,
            firmware_version: Some(format!("{major}.{minor}.{patch}")),
            properties: Vec::new(),
        };
        info.validate()?;
        tracing::info!(
            device_id = %h.id,
            bus = "hid",
            driver = DRIVER,
            children = session.children.len(),
            zones = info.zones.len(),
            "Corsair iCUE LINK hub opened in software mode"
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

impl Device for ICueLinkDevice {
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
            return Err(Error::invalid_params("the iCUE LINK hub takes RGB frames"));
        };
        if colors.is_empty() {
            return Ok(());
        }
        self.session.write_colors(self.transport.as_mut(), colors)
    }

    fn close(&mut self) -> Result<()> {
        if self.closed {
            return Ok(());
        }
        self.closed = true;
        let result = Session::close(self.transport.as_mut());
        if let Err(error) = &result {
            tracing::warn!(
                device_id = %self.info.id,
                bus = "hid",
                driver = DRIVER,
                %error,
                "could not switch the hub back to hardware lighting"
            );
        }
        tracing::info!(
            device_id = %self.info.id,
            bus = "hid",
            driver = DRIVER,
            "Corsair iCUE LINK hub released to hardware mode"
        );
        result
    }
}

impl Drop for ICueLinkDevice {
    fn drop(&mut self) {
        let _ = self.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hid::corsair::test_util::{Shared, candidate, hid as hid_of, report};

    fn out(bytes: &[u8]) -> Vec<u8> {
        let mut w = vec![0x00, 0x00, 0x01];
        w.extend_from_slice(bytes);
        report(WRITE_LEN, 0, &w)
    }

    fn ack() -> Vec<u8> {
        vec![0u8; READ_LEN]
    }

    /// Device list reply: data type at 4, channel count at 6, records from 7.
    fn device_list(records: &[(u8, u8, &[u8])]) -> Vec<u8> {
        let mut r = vec![0u8; READ_LEN];
        r[4] = 0x21;
        r[6] = u8::try_from(records.len()).expect("count");
        let mut at = 7;
        for (kind, model, id) in records {
            r[at + 2] = *kind;
            r[at + 3] = *model;
            r[at + 7] = u8::try_from(id.len()).expect("id");
            r[at + 8..at + 8 + id.len()].copy_from_slice(id);
            at += 8 + id.len();
        }
        r
    }

    #[test]
    fn unknown_device_is_not_claimed() {
        let iface = [(0, USAGE_PAGE, USAGE)];
        assert!(DETECTOR.matches(&candidate(VID, PID, &iface)));
        for pid in [0x0C1C, 0x0C2A, 0x0C40, 0x1B4B] {
            assert!(!DETECTOR.matches(&candidate(VID, pid, &iface)), "{pid:04x}");
        }
        assert!(!DETECTOR.matches(&candidate(VID, PID, &[(1, USAGE_PAGE, USAGE)])));
        assert!(!DETECTOR.matches(&candidate(VID, PID, &[(0, 0xFF00, USAGE)])));
        assert_eq!(DETECTOR.stability(), Stability::Experimental);
    }

    #[test]
    fn lcd_follows_aio_and_unknown_types_end_the_chain() {
        let children = [
            Child {
                channel: 1,
                kind: 0x06,
                model: 0x00,
            },
            Child {
                channel: 2,
                kind: 0x07,
                model: 0x02,
            },
            Child {
                channel: 3,
                kind: 0x05,
                model: 0x00,
            },
            Child {
                channel: 4,
                kind: 0x0E,
                model: 0x00,
            },
            Child {
                channel: 5,
                kind: 0x0F,
                model: 0x00,
            },
            Child {
                channel: 6,
                kind: 0x0A,
                model: 0x00,
            },
            Child {
                channel: 7,
                kind: 0x01,
                model: 0x00,
            },
        ];
        let plan: Vec<(String, u16)> = plan_zones(&children)
            .into_iter()
            .map(|z| (z.name, z.leds))
            .collect();
        assert_eq!(
            plan,
            vec![
                ("iCUE LINK H150i RGB #2".to_owned(), 20),
                ("iCUE LINK COOLER PUMP LCD #1".to_owned(), 24),
                ("iCUE LINK RX RGB #5".to_owned(), 8),
            ]
        );
    }

    /// Five QX fans (170 LEDs, a 516-byte payload in two chunks), then an unknown type and
    /// one more fan that get no zone.
    #[test]
    fn open_frame_close() {
        let c = candidate(VID, PID, &[(0, USAGE_PAGE, USAGE)]);
        let mut fw = ack();
        fw[4..8].copy_from_slice(&[2, 7, 0x2C, 0x01]);
        let qx: &[u8] = b"0100136E9A";
        let list = device_list(&[
            (0x01, 0x00, qx),
            (0x01, 0x00, qx),
            (0x00, 0x00, b""),
            (0x01, 0x00, qx),
            (0x01, 0x00, qx),
            (0x01, 0x00, qx),
            (0x42, 0x00, b"XYZ"),
            (0x01, 0x00, qx),
        ]);
        let mut stale = ack();
        stale[4] = 0x99;
        let t = Shared::new(vec![fw, ack(), ack(), ack(), stale, list, ack()]);
        let mut dev = ICueLinkDevice::open(Box::new(t.clone()), hid_of(&c)).expect("open");
        assert_eq!(
            t.take_writes(),
            vec![
                out(&[0x02, 0x13]),
                out(&[0x01, 0x03, 0x00, 0x02]),
                out(&[0x05, 0x01, 0x01, 0x36]),
                out(&[0x0D, 0x01, 0x36]),
                out(&[0x08, 0x01]),
                out(&[0x05, 0x01, 0x01, 0x36]),
            ]
        );
        assert_eq!(dev.info().firmware_version.as_deref(), Some("2.7.300"));
        let names: Vec<&str> = dev.info().zones.iter().map(|z| z.name()).collect();
        assert_eq!(
            names,
            [
                "iCUE LINK QX RGB #1",
                "iCUE LINK QX RGB #2",
                "iCUE LINK QX RGB #4",
                "iCUE LINK QX RGB #5",
                "iCUE LINK QX RGB #6",
            ]
        );
        assert_eq!(dev.info().led_count(), 170);

        for _ in 0..5 {
            t.push_read(ack());
        }
        let colors: Vec<Rgb> = (0..170u8)
            .map(|i| Rgb {
                r: i,
                g: 0xAA,
                b: 0x55,
            })
            .collect();
        dev.write_frame(Frame::Rgb(&colors)).expect("frame");
        // Payload: 0x0200 (510 colour bytes + 2) LE, 00 00, 12 00, colours (516 in all).
        let mut payload = vec![0x00, 0x02, 0x00, 0x00, 0x12, 0x00];
        payload.extend((0..170u8).flat_map(|i| [i, 0xAA, 0x55]));
        let mut first = vec![0x06, 0x00];
        first.extend_from_slice(&payload[..508]);
        let mut next = vec![0x07, 0x00];
        next.extend_from_slice(&payload[508..]);
        assert_eq!(
            t.take_writes(),
            vec![
                out(&[0x05, 0x01, 0x01, 0x22]),
                out(&[0x0D, 0x00, 0x22]),
                out(&first),
                out(&next),
                out(&[0x05, 0x01, 0x01, 0x22]),
            ]
        );

        t.push_read(ack());
        drop(dev);
        assert_eq!(t.take_writes(), vec![out(&[0x01, 0x03, 0x00, 0x01])]);
        assert_eq!(t.remaining_reads(), 0);
    }
}
