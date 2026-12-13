// SPDX-License-Identifier: GPL-3.0-or-later
// Ported from OpenRGB: Controllers/CorsairPeripheralV2Controller/CorsairPeripheralV2Controller.cpp @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Ported from OpenRGB: Controllers/CorsairPeripheralV2Controller/CorsairPeripheralV2HardwareController.cpp @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Ported from OpenRGB: Controllers/CorsairPeripheralV2Controller/CorsairPeripheralV2SoftwareController.cpp @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Ported from OpenRGB: Controllers/CorsairPeripheralV2Controller/CorsairPeripheralV2Devices.cpp @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Ported from OpenRGB: Controllers/CorsairPeripheralV2Controller/CorsairPeripheralV2ControllerDetect.cpp @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Upstream copyright: Chris M (Dr_No), 2022; part of the OpenRGB project.
// Copyright (C) 2026 Lightsmith contributors
//! `corsair_bragi`: the Corsair Bragi ("V2") peripheral protocol for keyboards, mice,
//! mousepads and Slipstream wireless receivers. Experimental.
//!
//! Reports are `frame_len` bytes (65, 129 or 1025, report id 0 included) on the vendor
//! collection of USB interface 1, usage page `0xFF42`. Byte 1 is the write command (`0x08`
//! wired, `0x09` to the device paired with a receiver, `0x80` for the wired K57, which never
//! answers), byte 2 the command:
//!
//! - open: (receivers only) GET `0x12` for the paired device's PID; probe the lighting
//!   endpoint `0x22` with START `0x0D` and fall back to `0x01` when it fails (some devices
//!   are pinned to `0x22`); SET value 3 = 2 (software render mode); GET the lighting
//!   control register (`0x5F`, `0x6E` on the K65 Mini).
//! - frame: START transaction on the endpoint, block-write first `0x06` (payload length LE
//!   at 4..6, data from 8), block-write next `0x07` (data from 4), STOP transaction.
//!   The payload is plane-separated (all R, all G, all B) except for "hardware" devices on
//!   endpoint `0x22`, which take the direct-mode id `0x0012` LE and then RGB triplets.
//! - close: SET value 3 = 1 (hardware render mode), also when the device is dropped.
//!
//! Keyboards are published as one linear zone `Keys` whose LEDs are the wire slots in
//! order (upstream indexes the slots by HID key usage; slots no key uses are sent too).
//! Mice and mousepads get the upstream zones. No profile, hardware-effect or onboard-memory
//! command is sent.

use std::time::Duration;

use lightsmith_core::{
    DeviceId, DeviceInfo, DeviceKind, Error, ModeInfo, ModeParams, ModeSettings, Result, Rgb, Zone,
};

use super::{VID, direct_caps, find_interface, hid, traffic_lock, unsupported, with_device};
use crate::hid::{HidCandidate, HidInterface};
use crate::transport::Transport;
use crate::{Candidate, Detector, Device, Frame, Stability, check_frame_len};

/// Driver name.
pub const DRIVER: &str = "corsair_bragi";
/// USB interface of the lighting collection.
pub const INTERFACE: i32 = 1;
/// Vendor usage page of the lighting collection.
pub const USAGE_PAGE: u16 = 0xFF42;

/// Write command towards a wired device.
pub const WRITE_WIRED: u8 = 0x08;
/// Write command towards the device paired with a Slipstream receiver.
pub const WRITE_WIRELESS: u8 = 0x09;
/// Write command of the wired K57, which does not answer.
pub const WRITE_K57: u8 = 0x80;

/// SET a value.
pub const CMD_SET: u8 = 0x01;
/// GET a value.
pub const CMD_GET: u8 = 0x02;
/// Finish a transaction.
pub const CMD_STOP_TX: u8 = 0x05;
/// First block-write packet.
pub const CMD_BLOCK_FIRST: u8 = 0x06;
/// Following block-write packets.
pub const CMD_BLOCK_NEXT: u8 = 0x07;
/// Start a transaction.
pub const CMD_START_TX: u8 = 0x0D;

/// Value id of the render mode.
pub const VALUE_MODE: u8 = 0x03;
/// Render mode: onboard (hardware) lighting.
pub const MODE_HARDWARE: u8 = 0x01;
/// Render mode: host (software) lighting.
pub const MODE_SOFTWARE: u8 = 0x02;
/// Address of the paired device's PID (receivers).
pub const ADDR_PID: u8 = 0x12;

/// Lighting endpoint 1.
pub const LIGHT_CTRL1: u8 = 0x01;
/// Lighting endpoint 2.
pub const LIGHT_CTRL2: u8 = 0x22;
/// Direct-mode id leading a triplet payload.
pub const MODE_DIRECT: u16 = 0x0012;

/// Data offset of the first block-write packet.
const FIRST_DATA: usize = 8;
/// Data offset of the following block-write packets.
const NEXT_DATA: usize = 4;
/// Frame size of a receiver while the paired device is not known yet.
const RECEIVER_FRAME_LEN: usize = 65;

const TIMEOUT: Duration = Duration::from_millis(50);
const TIMEOUT_SHORT: Duration = Duration::from_millis(3);
const WRITE_PACE: Duration = Duration::from_millis(2);
const PID_RETRIES: u32 = 8;
const PID_RETRY_DELAY: Duration = Duration::from_millis(120);

/// At most 30 frames per second; a K100 frame is up to 11 reports.
pub const MIN_FRAME_INTERVAL: Duration = Duration::from_millis(33);
/// Upstream resends the last frame after 30 s without one (the K55 RGB PRO falls back to
/// its rainbow within a minute).
pub const KEEPALIVE: Duration = Duration::from_secs(20);

/// How the colour payload is laid out (which upstream controller class drives the device).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    /// Always plane-separated (upstream "software" controller).
    Software,
    /// Plane-separated on endpoint `0x01`, `0x0012` + RGB triplets on endpoint `0x22`
    /// (upstream "hardware" controller).
    Hardware,
}

/// How the device is reached when it is plugged in directly.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Link {
    /// Write command `0x08`; replies are read.
    Wired,
    /// The wired K57: write command `0x80`, endpoint `0x01`, no replies read.
    K57,
}

/// One zone of a mouse or mousepad, in wire order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZoneSpec {
    pub name: &'static str,
    pub leds: u16,
}

const fn z(name: &'static str, leds: u16) -> ZoneSpec {
    ZoneSpec { name, leds }
}

/// LED layout of a device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    /// Zones in wire order (a 1-LED zone is published as a single zone).
    Zones(&'static [ZoneSpec]),
    /// One linear zone `Keys` with this many wire slots (highest key value + 1 upstream).
    Keys(u16),
}

impl Layout {
    /// Number of LEDs (wire slots) in a frame.
    pub fn led_count(&self) -> usize {
        match self {
            Self::Zones(zones) => zones.iter().map(|z| usize::from(z.leds)).sum(),
            Self::Keys(n) => usize::from(*n),
        }
    }

    fn zones(&self) -> Result<Vec<Zone>> {
        match self {
            Self::Zones(zones) => zones
                .iter()
                .map(|z| {
                    if z.leds == 1 {
                        Zone::single(z.name)
                    } else {
                        Zone::linear(z.name, usize::from(z.leds), None)
                    }
                })
                .collect(),
            Self::Keys(n) => Ok(vec![Zone::linear("Keys", usize::from(*n), None)?]),
        }
    }
}

/// One Bragi device (wired PID; also the PID a receiver reports for its paired device).
#[derive(Debug, Clone, Copy)]
pub struct Row {
    pub pid: u16,
    pub name: &'static str,
    pub kind: DeviceKind,
    pub style: Style,
    pub link: Link,
    /// Report size including the report id byte.
    pub frame_len: u16,
    /// Register read after switching to software mode.
    pub light_ctrl_reg: u8,
    /// Lighting endpoint pinned to `0x22` (no probe).
    pub pinned: bool,
    pub layout: Layout,
}

/// A Slipstream receiver; the paired device's row is looked up by the PID it reports.
#[derive(Debug, Clone, Copy)]
pub struct Receiver {
    pub pid: u16,
    pub name: &'static str,
    pub style: Style,
}

const DARK_CORE: &[ZoneSpec] = &[
    z("Scroll Wheel", 1),
    z("Side Buttons", 4),
    z("Rear Left", 1),
    z("Logo", 1),
    z("Rear Right", 1),
    z("DPI & Indicator Zone", 4),
];
const HARPOON: &[ZoneSpec] = &[z("Indicator", 1), z("Logo", 1)];
const IRONCLAW: &[ZoneSpec] = &[
    z("Logo", 1),
    z("Scroll Wheel", 1),
    z("Buttons", 1),
    z("Side Zone", 3),
];
const KATAR: &[ZoneSpec] = &[z("Scroll Wheel", 1), z("DPI", 1)];
const M55: &[ZoneSpec] = &[z("Middle Button", 1), z("Logo", 1)];
const M65_ULTRA_WIRED: &[ZoneSpec] = &[z("Logo", 1), z("Scroll Wheel", 1), z("Indicator", 1)];
const M65_ULTRA_WIRELESS: &[ZoneSpec] = &[z("Logo", 1), z("DPI", 1)];
const M75: &[ZoneSpec] = &[z("Logo", 1), z("Scroll Wheel", 1)];
const M75_WIRELESS: &[ZoneSpec] = &[z("Logo", 1), z("Bottom", 1)];
const SCIMITAR_ELITE: &[ZoneSpec] = &[
    z("Logo", 1),
    z("Scroll Wheel", 1),
    z("Front Right", 1),
    z("Side Buttons", 1),
    z("Front Left", 1),
];
const MM700: &[ZoneSpec] = &[z("Left", 1), z("Right", 1), z("Logo", 1)];
const K55: &[ZoneSpec] = &[z("Keyboard", 6)];

/// Full-size, TKL and 60 % key tables: highest key value 122 (right Fn).
const KEYS_BASE: u16 = 123;
/// K57: G1..G6 up to 136.
const KEYS_K57: u16 = 137;
/// K70 RGB PRO, PRO V2, PRO OPX: spacebar LEDs up to 141.
const KEYS_K70_PRO: u16 = 142;
/// K70 RGB TKL (Champion Series): profile key 128.
const KEYS_K70_TKL: u16 = 129;
/// K95 Platinum XT: top bar up to 155.
const KEYS_K95: u16 = 156;
/// K100: underglow, wheel and logo up to 192.
const KEYS_K100: u16 = 193;

#[allow(clippy::too_many_arguments)]
const fn row(
    pid: u16,
    name: &'static str,
    kind: DeviceKind,
    style: Style,
    frame_len: u16,
    light_ctrl_reg: u8,
    pinned: bool,
    layout: Layout,
) -> Row {
    Row {
        pid,
        name,
        kind,
        style,
        link: Link::Wired,
        frame_len,
        light_ctrl_reg,
        pinned,
        layout,
    }
}

const fn kb(pid: u16, name: &'static str, style: Style, frame_len: u16, keys: u16) -> Row {
    row(
        pid,
        name,
        DeviceKind::Keyboard,
        style,
        frame_len,
        0x5F,
        false,
        Layout::Keys(keys),
    )
}

const fn kb_pinned(pid: u16, name: &'static str, frame_len: u16, reg: u8, keys: u16) -> Row {
    row(
        pid,
        name,
        DeviceKind::Keyboard,
        Style::Hardware,
        frame_len,
        reg,
        true,
        Layout::Keys(keys),
    )
}

const fn mouse(pid: u16, name: &'static str, style: Style, zones: &'static [ZoneSpec]) -> Row {
    row(
        pid,
        name,
        DeviceKind::Mouse,
        style,
        65,
        0x5F,
        false,
        Layout::Zones(zones),
    )
}

const fn pad(pid: u16, name: &'static str) -> Row {
    row(
        pid,
        name,
        DeviceKind::Mousepad,
        Style::Software,
        65,
        0x5F,
        false,
        Layout::Zones(MM700),
    )
}

use Style::{Hardware as HW, Software as SW};

/// Every device OpenRGB's Bragi detector registers (keyboards, mice, mousepads).
pub static DEVICES: &[Row] = &[
    row(
        0x1BA4,
        "K55 RGB PRO",
        DeviceKind::Keyboard,
        SW,
        65,
        0x5F,
        false,
        Layout::Zones(K55),
    ),
    Row {
        link: Link::K57,
        ..kb(0x1B6E, "K57 RGB (Wired)", SW, 65, KEYS_K57)
    },
    kb(0x1BA0, "K60 RGB PRO", SW, 65, KEYS_BASE),
    kb(0x1B8D, "K60 RGB PRO SE", SW, 65, KEYS_BASE),
    kb(0x1BAD, "K60 RGB PRO Low Profile", SW, 65, KEYS_BASE),
    kb(0x1BC7, "K60 RGB PRO TKL Black", HW, 65, KEYS_BASE),
    kb(0x1BED, "K60 RGB PRO TKL White", HW, 65, KEYS_BASE),
    kb_pinned(0x1BAF, "K65 Mini", 1025, 0x6E, KEYS_BASE),
    kb(0x1BFD, "K70 Core RGB", HW, 65, KEYS_BASE),
    kb(0x2B01, "K70 Core RGB TKL", HW, 65, KEYS_BASE),
    kb_pinned(0x1BB6, "K70 PRO MINI WIRELESS Black", 1025, 0x5F, KEYS_BASE),
    kb_pinned(0x1BD3, "K70 PRO MINI WIRELESS White", 1025, 0x5F, KEYS_BASE),
    kb(0x1BC4, "K70 RGB PRO", HW, 129, KEYS_K70_PRO),
    kb_pinned(0x1BB3, "K70 RGB PRO V2", 1025, 0x5F, KEYS_K70_PRO),
    kb_pinned(0x1BD4, "K70 PRO OPX White", 1025, 0x5F, KEYS_K70_PRO),
    kb(0x1B73, "K70 RGB TKL", HW, 65, KEYS_K70_TKL),
    kb(0x1BB9, "K70 RGB TKL Champion Series", HW, 65, KEYS_K70_TKL),
    kb(0x1B89, "K95 RGB PLATINUM XT", HW, 65, KEYS_K95),
    kb_pinned(0x1B7C, "K100 RGB Optical", 1025, 0x5F, KEYS_K100),
    kb_pinned(0x1BC5, "K100 RGB Optical V2", 65, 0x5F, KEYS_K100),
    kb_pinned(0x1B7D, "K100 MX Red", 65, 0x5F, KEYS_K100),
    mouse(0x1B4B, "Dark Core RGB SE", HW, DARK_CORE),
    mouse(0x1B7E, "Dark Core RGB Pro SE", HW, DARK_CORE),
    mouse(0x1B5E, "Harpoon RGB Wireless", SW, HARPOON),
    mouse(0x1B4C, "Ironclaw RGB Wireless", SW, IRONCLAW),
    mouse(0x2B32, "Ironclaw RGB Wireless SE", SW, IRONCLAW),
    mouse(0x1B93, "Katar Pro", HW, KATAR),
    mouse(0x1BBA, "Katar Pro V2", HW, KATAR),
    mouse(0x1BAC, "Katar Pro XT", HW, KATAR),
    mouse(0x1B70, "M55 RGB PRO", SW, M55),
    mouse(0x1B9E, "M65 RGB Ultra", SW, M65_ULTRA_WIRED),
    mouse(0x1BB5, "M65 RGB Ultra Wireless", HW, M65_ULTRA_WIRELESS),
    mouse(0x1BF0, "M75", HW, M75),
    mouse(0x1BF1, "M75 Wireless", HW, M75_WIRELESS),
    mouse(0x1BE3, "Scimitar Elite RGB", HW, SCIMITAR_ELITE),
    pad(0x1B9B, "MM700"),
    pad(0x1BC9, "MM700 3XL"),
];

/// The Slipstream receivers OpenRGB's Bragi detector registers.
pub static RECEIVERS: &[Receiver] = &[
    Receiver {
        pid: 0x1BA6,
        name: "Slipstream Wireless Receiver",
        style: HW,
    },
    Receiver {
        pid: 0x1B65,
        name: "Slipstream Wireless Receiver",
        style: SW,
    },
    Receiver {
        pid: 0x1B66,
        name: "Slipstream Wireless Receiver V2",
        style: SW,
    },
    Receiver {
        pid: 0x1BDC,
        name: "M75 Wireless Receiver",
        style: HW,
    },
    Receiver {
        pid: 0x2B00,
        name: "Ironclaw Wireless SE Receiver",
        style: SW,
    },
];

/// The device row for a PID.
pub fn device_row(pid: u16) -> Option<&'static Row> {
    DEVICES.iter().find(|r| r.pid == pid)
}

/// What a candidate PID is.
#[derive(Debug, Clone, Copy)]
pub enum Target {
    Wired(&'static Row),
    Receiver(&'static Receiver),
}

/// The table entry for a candidate PID, if any.
pub fn target(pid: u16) -> Option<Target> {
    device_row(pid).map(Target::Wired).or_else(|| {
        RECEIVERS
            .iter()
            .find(|r| r.pid == pid)
            .map(Target::Receiver)
    })
}

/// Colour payload for `colors` in wire order.
pub fn encode_payload(style: Style, endpoint: u8, colors: &[Rgb]) -> Vec<u8> {
    if style == Style::Hardware && endpoint == LIGHT_CTRL2 {
        let mut out = Vec::with_capacity(2 + colors.len() * 3);
        out.extend_from_slice(&MODE_DIRECT.to_le_bytes());
        for c in colors {
            out.extend_from_slice(&[c.r, c.g, c.b]);
        }
        out
    } else {
        let mut out = Vec::with_capacity(colors.len() * 3);
        out.extend(colors.iter().map(|c| c.r));
        out.extend(colors.iter().map(|c| c.g));
        out.extend(colors.iter().map(|c| c.b));
        out
    }
}

/// Block-write packets carrying `payload`: one first packet, then as many following
/// packets as needed, each zero-padded to `frame_len`.
pub fn block_packets(write_cmd: u8, frame_len: usize, payload: &[u8]) -> Result<Vec<Vec<u8>>> {
    let len = u16::try_from(payload.len())
        .map_err(|_| Error::invalid_params("Bragi colour payload longer than 65535 bytes"))?;
    let mut packets = Vec::new();
    let mut first = vec![0u8; frame_len];
    first[1] = write_cmd;
    first[2] = CMD_BLOCK_FIRST;
    first[3] = 0x01;
    first[4..6].copy_from_slice(&len.to_le_bytes());
    let n = payload.len().min(frame_len - FIRST_DATA);
    first[FIRST_DATA..FIRST_DATA + n].copy_from_slice(&payload[..n]);
    packets.push(first);
    for chunk in payload[n..].chunks(frame_len - NEXT_DATA) {
        let mut p = vec![0u8; frame_len];
        p[1] = write_cmd;
        p[2] = CMD_BLOCK_NEXT;
        p[3] = 0x01;
        p[NEXT_DATA..NEXT_DATA + chunk.len()].copy_from_slice(chunk);
        packets.push(p);
    }
    Ok(packets)
}

/// Protocol state of one opened Bragi device (or receiver).
#[derive(Debug)]
pub struct Session {
    pub write_cmd: u8,
    pub endpoint: u8,
    pub frame_len: usize,
    pub skip_reads: bool,
    pub style: Style,
    /// The device whose layout is driven (the paired device for a receiver).
    pub row: &'static Row,
}

fn packet(frame_len: usize, write_cmd: u8, bytes: &[(usize, u8)]) -> Vec<u8> {
    let mut p = vec![0u8; frame_len];
    p[1] = write_cmd;
    for &(i, b) in bytes {
        p[i] = b;
    }
    p
}

/// GET `address` and return `(status, value)`; `None` when nothing came back.
fn get_value(
    t: &mut dyn Transport,
    frame_len: usize,
    write_cmd: u8,
    address: u8,
) -> Result<Option<(u8, u32)>> {
    t.write(&packet(frame_len, write_cmd, &[(2, CMD_GET), (3, address)]))?;
    let mut buf = vec![0u8; frame_len];
    let n = t.read_timeout(&mut buf, TIMEOUT)?;
    if n < 7 {
        return Ok(None);
    }
    let value = u32::from_le_bytes([buf[3], buf[4], buf[5], buf[6]]);
    Ok(Some((buf[2], value)))
}

/// The PID of the device paired with a receiver. A receiver that has just enumerated
/// answers 0 or an error, so this retries.
fn paired_pid(t: &mut dyn Transport) -> Result<u16> {
    for attempt in 0..PID_RETRIES {
        if let Some((0, value)) = get_value(t, RECEIVER_FRAME_LEN, WRITE_WIRELESS, ADDR_PID)?
            && value != 0
        {
            return u16::try_from(value).map_err(|_| {
                Error::device_io(format!(
                    "receiver reported an invalid paired PID {value:#x}"
                ))
            });
        }
        if attempt + 1 < PID_RETRIES {
            std::thread::sleep(PID_RETRY_DELAY);
        }
    }
    Err(Error::device_io("the receiver reported no paired device")
        .with_reason("offline")
        .with_hint("switch the wireless device on and wait until it is paired"))
}

impl Session {
    /// Run the open sequence: paired PID (receivers), endpoint probe, software render
    /// mode, lighting register.
    pub fn open(t: &mut dyn Transport, target: Target) -> Result<Self> {
        let _guard = traffic_lock();
        let mut session = match target {
            Target::Wired(row) => {
                let k57 = row.link == Link::K57;
                Self {
                    write_cmd: if k57 { WRITE_K57 } else { WRITE_WIRED },
                    endpoint: if k57 { LIGHT_CTRL1 } else { LIGHT_CTRL2 },
                    frame_len: usize::from(row.frame_len),
                    skip_reads: k57,
                    style: row.style,
                    row,
                }
            }
            Target::Receiver(receiver) => {
                let pid = paired_pid(t)?;
                let row = device_row(pid).ok_or_else(|| {
                    unsupported(
                        format!(
                            "the {} reports a paired device {VID:04x}:{pid:04x} that is not in the Bragi table",
                            receiver.name
                        ),
                        "this wireless device is not supported yet; nothing was written to it",
                    )
                })?;
                Self {
                    write_cmd: WRITE_WIRELESS,
                    endpoint: LIGHT_CTRL2,
                    frame_len: usize::from(row.frame_len),
                    skip_reads: false,
                    style: receiver.style,
                    row,
                }
            }
        };
        if session.endpoint == LIGHT_CTRL2 && !session.row.pinned {
            if session.start_transaction(t, 0)? != 0 {
                session.endpoint = LIGHT_CTRL1;
                session.start_transaction(t, 0)?;
            }
            session.stop_transaction(t, 0)?;
        }
        session.set_render_mode(t, MODE_SOFTWARE)?;
        session.exchange(
            t,
            &[(2, CMD_GET), (3, session.row.light_ctrl_reg), (5, 0x00)],
            TIMEOUT,
        )?;
        Ok(session)
    }

    /// Write one report and, unless this device never answers, read its reply.
    fn exchange(
        &self,
        t: &mut dyn Transport,
        bytes: &[(usize, u8)],
        timeout: Duration,
    ) -> Result<Option<Vec<u8>>> {
        t.write(&packet(self.frame_len, self.write_cmd, bytes))?;
        if self.skip_reads {
            return Ok(None);
        }
        let mut buf = vec![0u8; self.frame_len];
        let n = t.read_timeout(&mut buf, timeout)?;
        buf.truncate(n);
        Ok(Some(buf))
    }

    /// START a transaction; returns the reply status (non-zero when nothing came back, as
    /// upstream then reads its own request's command byte).
    fn start_transaction(&self, t: &mut dyn Transport, opt: u8) -> Result<u8> {
        let reply = self.exchange(
            t,
            &[(2, CMD_START_TX), (3, opt), (4, self.endpoint)],
            TIMEOUT,
        )?;
        Ok(reply
            .and_then(|r| r.get(2).copied())
            .unwrap_or(CMD_START_TX))
    }

    fn stop_transaction(&self, t: &mut dyn Transport, opt: u8) -> Result<()> {
        self.exchange(t, &[(2, CMD_STOP_TX), (3, 0x01), (4, opt)], TIMEOUT)?;
        Ok(())
    }

    fn set_render_mode(&self, t: &mut dyn Transport, mode: u8) -> Result<()> {
        self.exchange(t, &[(2, CMD_SET), (3, VALUE_MODE), (5, mode)], TIMEOUT)?;
        Ok(())
    }

    /// Send one frame of colours in wire order.
    pub fn write_colors(&self, t: &mut dyn Transport, colors: &[Rgb]) -> Result<()> {
        let payload = encode_payload(self.style, self.endpoint, colors);
        let packets = block_packets(self.write_cmd, self.frame_len, &payload)?;
        let _guard = traffic_lock();
        self.start_transaction(t, 0x01)?;
        for (i, p) in packets.iter().enumerate() {
            t.write(p)?;
            if i == 0 {
                // Some devices (K100) drop packets that arrive back to back: wait for the
                // transaction response to the first one when replies are read.
                let answered = if self.skip_reads {
                    false
                } else {
                    let mut buf = vec![0u8; self.frame_len];
                    t.read_timeout(&mut buf, TIMEOUT_SHORT)? > 0
                };
                if !answered {
                    std::thread::sleep(WRITE_PACE);
                }
            } else {
                std::thread::sleep(WRITE_PACE);
            }
        }
        self.stop_transaction(t, 0x00)
    }

    /// Hand lighting back to the device's onboard effects.
    pub fn close(&self, t: &mut dyn Transport) -> Result<()> {
        let _guard = traffic_lock();
        self.set_render_mode(t, MODE_HARDWARE)
    }
}

/// The Bragi detector.
pub static DETECTOR: BragiDetector = BragiDetector;

/// Claims table VID:PIDs on interface 1, usage page `0xFF42`.
pub struct BragiDetector;

/// The lighting collection of `h`, if any.
pub fn lighting_interface(h: &HidCandidate) -> Option<&HidInterface> {
    find_interface(h, INTERFACE, USAGE_PAGE, None)
}

impl Detector for BragiDetector {
    fn name(&self) -> &'static str {
        DRIVER
    }

    fn stability(&self) -> Stability {
        Stability::Experimental
    }

    fn matches(&self, c: &Candidate) -> bool {
        hid(c).is_some_and(|h| {
            h.vid == VID && target(h.pid).is_some() && lighting_interface(h).is_some()
        })
    }

    fn identify(&self, c: &Candidate) -> Option<DeviceId> {
        hid(c).map(|h| h.id.clone())
    }

    fn open(&self, c: &Candidate) -> Result<Box<dyn Device>> {
        let h = hid(c).ok_or_else(|| Error::internal("corsair_bragi: not a HID candidate"))?;
        open_hid(h)
    }
}

#[cfg(windows)]
fn open_hid(h: &HidCandidate) -> Result<Box<dyn Device>> {
    let iface = lighting_interface(h).ok_or_else(|| {
        unsupported(
            format!("{} has no Bragi lighting collection", h.id),
            "expected HID interface 1, usage page 0xFF42",
        )
    })?;
    let transport = super::open_transport(iface, &format!("Bragi interface of {}", h.id))?;
    Ok(Box::new(BragiDevice::open(transport, h)?))
}

#[cfg(not(windows))]
fn open_hid(h: &HidCandidate) -> Result<Box<dyn Device>> {
    Err(unsupported(
        format!("HID devices are not supported on this OS ({})", h.id),
        "Corsair Bragi devices are only supported on Windows",
    ))
}

/// An opened Bragi device.
pub struct BragiDevice {
    info: DeviceInfo,
    transport: Box<dyn Transport>,
    session: Session,
    closed: bool,
}

impl BragiDevice {
    /// Run the open sequence on `transport` and build the device.
    pub fn open(mut transport: Box<dyn Transport>, h: &HidCandidate) -> Result<Self> {
        let target = target(h.pid).ok_or_else(|| {
            unsupported(
                format!("{} is not in the Bragi table", h.id),
                "this Corsair device is not supported by corsair_bragi",
            )
        })?;
        let session =
            Session::open(transport.as_mut(), target).map_err(|e| with_device(&h.id, &e))?;
        let row = session.row;
        let (name, model) = match target {
            Target::Wired(_) => (format!("Corsair {}", row.name), None),
            Target::Receiver(r) => (
                format!("Corsair {} (via {})", row.name, r.name),
                Some(row.name.to_owned()),
            ),
        };
        let info = DeviceInfo {
            id: h.id.clone(),
            kind: row.kind,
            vendor: "Corsair".into(),
            name,
            location: format!("HID: {}", h.location),
            serial: h.serial.clone(),
            zones: row.layout.zones()?,
            modes: vec![ModeInfo::new("Direct", ModeParams::default())],
            caps: direct_caps(),
            min_frame_interval: MIN_FRAME_INTERVAL,
            keepalive_interval: Some(KEEPALIVE),
            model,
            firmware_version: None,
            properties: Vec::new(),
        };
        info.validate()?;
        tracing::info!(
            device_id = %h.id,
            bus = "hid",
            driver = DRIVER,
            pid = format_args!("{:04x}", row.pid),
            endpoint = session.endpoint,
            "Corsair Bragi device opened in software mode"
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

impl Device for BragiDevice {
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
            return Err(Error::invalid_params(
                "Corsair Bragi devices take RGB frames",
            ));
        };
        self.session.write_colors(self.transport.as_mut(), colors)
    }

    fn close(&mut self) -> Result<()> {
        if self.closed {
            return Ok(());
        }
        self.closed = true;
        let result = self.session.close(self.transport.as_mut());
        if let Err(error) = &result {
            tracing::warn!(
                device_id = %self.info.id,
                bus = "hid",
                driver = DRIVER,
                %error,
                "could not switch the device back to hardware lighting"
            );
        }
        tracing::info!(
            device_id = %self.info.id,
            bus = "hid",
            driver = DRIVER,
            "Corsair Bragi device released to hardware mode"
        );
        result
    }
}

impl Drop for BragiDevice {
    fn drop(&mut self) {
        let _ = self.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hid::corsair::test_util::{Shared, candidate, hid as hid_of, report};

    fn rgb(r: u8, g: u8, b: u8) -> Rgb {
        Rgb { r, g, b }
    }

    /// A 65-byte reply with `status` at byte 2.
    fn reply(status: u8) -> Vec<u8> {
        report(64, 2, &[status])
    }

    fn out(len: usize, bytes: &[u8]) -> Vec<u8> {
        report(len, 0, bytes)
    }

    fn open(pid: u16, reads: Vec<Vec<u8>>) -> (BragiDevice, Shared) {
        let c = candidate(VID, pid, &[(0, 0x0001, 0x06), (1, USAGE_PAGE, 0x0001)]);
        assert!(DETECTOR.matches(&c));
        let t = Shared::new(reads);
        let dev = BragiDevice::open(Box::new(t.clone()), hid_of(&c)).expect("open");
        (dev, t)
    }

    #[test]
    fn table_is_consistent() {
        assert_eq!(DEVICES.len(), 37);
        assert_eq!(RECEIVERS.len(), 5);
        let mut pids: Vec<u16> = DEVICES
            .iter()
            .map(|r| r.pid)
            .chain(RECEIVERS.iter().map(|r| r.pid))
            .collect();
        pids.sort_unstable();
        pids.dedup();
        assert_eq!(pids.len(), 42, "PIDs are unique");
        for r in DEVICES {
            assert!(matches!(r.frame_len, 65 | 129 | 1025), "{}", r.name);
            assert!(r.layout.led_count() > 0);
            r.layout.zones().expect("zones");
        }
        assert_eq!(device_row(0x1B4B).map(|r| r.layout.led_count()), Some(12));
    }

    #[test]
    fn unknown_device_is_not_claimed() {
        let iface = [(1, USAGE_PAGE, 0x0001)];
        // K57 wireless (defined upstream but never registered) and a legacy K95.
        assert!(!DETECTOR.matches(&candidate(VID, 0x1B62, &iface)));
        assert!(!DETECTOR.matches(&candidate(VID, 0x1B11, &iface)));
        // Commander Core belongs to another driver.
        assert!(!DETECTOR.matches(&candidate(VID, 0x0C1C, &iface)));
        // Table PID on the wrong interface or another vendor.
        assert!(!DETECTOR.matches(&candidate(VID, 0x1BFD, &[(0, USAGE_PAGE, 1)])));
        assert!(!DETECTOR.matches(&candidate(VID, 0x1BFD, &[(1, 0xFFC2, 1)])));
        assert!(!DETECTOR.matches(&candidate(0x046D, 0x1BFD, &iface)));
        assert!(DETECTOR.matches(&candidate(VID, 0x1BFD, &iface)));
        assert_eq!(DETECTOR.stability(), Stability::Experimental);
    }

    /// Dark Core RGB SE: endpoint `0x22` answers, "hardware" style, so triplets.
    #[test]
    fn dark_core_open_frame_close() {
        let (mut dev, t) = open(0x1B4B, vec![reply(0), reply(0), reply(0), reply(0)]);
        assert_eq!(
            t.take_writes(),
            vec![
                out(65, &[0x00, 0x08, 0x0D, 0x00, 0x22]),
                out(65, &[0x00, 0x08, 0x05, 0x01, 0x00]),
                out(65, &[0x00, 0x08, 0x01, 0x03, 0x00, 0x02]),
                out(65, &[0x00, 0x08, 0x02, 0x5F, 0x00, 0x00]),
            ]
        );
        assert_eq!(dev.info().led_count(), 12);
        assert_eq!(dev.info().kind, DeviceKind::Mouse);

        for r in [reply(0), reply(0), reply(0)] {
            t.push_read(r);
        }
        let colors: Vec<Rgb> = (1..=12).map(|i| rgb(i, 0x10 + i, 0x20 + i)).collect();
        dev.write_frame(Frame::Rgb(&colors)).expect("frame");
        let mut block = vec![0x00, 0x08, 0x06, 0x01, 38, 0x00, 0x00, 0x00, 0x12, 0x00];
        for i in 1..=12u8 {
            block.extend_from_slice(&[i, 0x10 + i, 0x20 + i]);
        }
        assert_eq!(
            t.take_writes(),
            vec![
                out(65, &[0x00, 0x08, 0x0D, 0x01, 0x22]),
                out(65, &block),
                out(65, &[0x00, 0x08, 0x05, 0x01, 0x00]),
            ]
        );

        t.push_read(reply(0));
        dev.close().expect("close");
        assert_eq!(
            t.take_writes(),
            vec![out(65, &[0x00, 0x08, 0x01, 0x03, 0x00, 0x01])]
        );
        drop(dev);
        assert!(t.take_writes().is_empty(), "close runs once");
        assert_eq!(t.remaining_reads(), 0);
    }

    /// K60 RGB PRO: endpoint `0x22` refuses, falls back to `0x01`; a 123-slot planar
    /// payload (369 bytes) goes out as one first and six following packets.
    #[test]
    fn k60_fallback_endpoint_multi_packet_frame() {
        let (mut dev, t) = open(
            0x1BA0,
            vec![reply(5), reply(0), reply(0), reply(0), reply(0)],
        );
        assert_eq!(
            t.take_writes(),
            vec![
                out(65, &[0x00, 0x08, 0x0D, 0x00, 0x22]),
                out(65, &[0x00, 0x08, 0x0D, 0x00, 0x01]),
                out(65, &[0x00, 0x08, 0x05, 0x01, 0x00]),
                out(65, &[0x00, 0x08, 0x01, 0x03, 0x00, 0x02]),
                out(65, &[0x00, 0x08, 0x02, 0x5F, 0x00, 0x00]),
            ]
        );
        assert_eq!(dev.info().zones[0].name(), "Keys");
        assert_eq!(dev.info().led_count(), 123);

        // Start reply, first-packet reply, stop reply.
        for r in [reply(0), reply(0), reply(0)] {
            t.push_read(r);
        }
        let colors: Vec<Rgb> = (0..123u8).map(|i| rgb(i, 0x80, 0xFF)).collect();
        dev.write_frame(Frame::Rgb(&colors)).expect("frame");
        // Payload: R plane 0..=122, G plane 0x80, B plane 0xFF (369 = 0x0171 bytes).
        let mut payload: Vec<u8> = (0..123u8).collect();
        payload.extend([0x80; 123]);
        payload.extend([0xFF; 123]);
        let mut expected = vec![out(65, &[0x00, 0x08, 0x0D, 0x01, 0x01])];
        let mut first = vec![0x00, 0x08, 0x06, 0x01, 0x71, 0x01, 0x00, 0x00];
        first.extend_from_slice(&payload[0..57]);
        expected.push(first);
        for (start, end) in [
            (57, 118),
            (118, 179),
            (179, 240),
            (240, 301),
            (301, 362),
            (362, 369),
        ] {
            let mut p = vec![0x00, 0x08, 0x07, 0x01];
            p.extend_from_slice(&payload[start..end]);
            expected.push(out(65, &p));
        }
        expected.push(out(65, &[0x00, 0x08, 0x05, 0x01, 0x00]));
        assert_eq!(t.take_writes(), expected);

        t.push_read(reply(0));
        drop(dev);
        assert_eq!(
            t.take_writes(),
            vec![out(65, &[0x00, 0x08, 0x01, 0x03, 0x00, 0x01])],
            "dropping the device switches it back to hardware mode"
        );
    }

    /// K57 (wired): command `0x80`, endpoint 1, no probe and no reads.
    #[test]
    fn k57_never_reads() {
        let (mut dev, t) = open(0x1B6E, Vec::new());
        assert_eq!(
            t.take_writes(),
            vec![
                out(65, &[0x00, 0x80, 0x01, 0x03, 0x00, 0x02]),
                out(65, &[0x00, 0x80, 0x02, 0x5F, 0x00, 0x00]),
            ]
        );
        let colors = vec![rgb(1, 2, 3); 137];
        dev.write_frame(Frame::Rgb(&colors)).expect("frame");
        let writes = t.take_writes();
        assert_eq!(writes.len(), 1 + 7 + 1);
        assert_eq!(writes[0], out(65, &[0x00, 0x80, 0x0D, 0x01, 0x01]));
        assert_eq!(
            writes[1][..8],
            [0x00, 0x80, 0x06, 0x01, 0x9B, 0x01, 0x00, 0x00]
        );
        assert_eq!(writes[8], out(65, &[0x00, 0x80, 0x05, 0x01, 0x00]));
        dev.close().expect("close");
        assert_eq!(
            t.take_writes(),
            vec![out(65, &[0x00, 0x80, 0x01, 0x03, 0x00, 0x01])]
        );
    }

    /// M75 receiver: paired PID through GET 0x12 with command `0x09` (first answer is
    /// "not ready"), then the M75 Wireless layout.
    #[test]
    fn receiver_resolves_paired_device() {
        let mut pid_reply = report(64, 2, &[0x00, 0xF1, 0x1B, 0x00, 0x00]);
        pid_reply[1] = 0x09;
        let (dev, t) = open(
            0x1BDC,
            vec![reply(3), pid_reply, reply(0), reply(0), reply(0), reply(0)],
        );
        assert_eq!(
            t.take_writes(),
            vec![
                out(65, &[0x00, 0x09, 0x02, 0x12]),
                out(65, &[0x00, 0x09, 0x02, 0x12]),
                out(65, &[0x00, 0x09, 0x0D, 0x00, 0x22]),
                out(65, &[0x00, 0x09, 0x05, 0x01, 0x00]),
                out(65, &[0x00, 0x09, 0x01, 0x03, 0x00, 0x02]),
                out(65, &[0x00, 0x09, 0x02, 0x5F, 0x00, 0x00]),
            ]
        );
        assert_eq!(dev.info().zones.len(), 2);
        assert_eq!(dev.info().zones[1].name(), "Bottom");
        assert_eq!(dev.info().model.as_deref(), Some("M75 Wireless"));
        t.push_read(reply(0));
    }

    #[test]
    fn pinned_keyboard_skips_probe() {
        let reads = vec![report(1024, 2, &[0]), report(1024, 2, &[0])];
        let (dev, t) = open(0x1B7C, reads);
        let writes = t.take_writes();
        assert_eq!(
            writes,
            vec![
                out(1025, &[0x00, 0x08, 0x01, 0x03, 0x00, 0x02]),
                out(1025, &[0x00, 0x08, 0x02, 0x5F, 0x00, 0x00]),
            ]
        );
        assert_eq!(dev.session.endpoint, LIGHT_CTRL2);
        t.push_read(report(1024, 2, &[0]));
    }

    #[test]
    fn traffic_of_two_devices_is_not_interleaved() {
        use std::sync::{Arc, Mutex};
        use std::time::Duration;

        /// Logs which device each report came from into one shared wire log.
        struct Tagged(u8, Arc<Mutex<Vec<u8>>>);
        impl Transport for Tagged {
            fn write(&mut self, data: &[u8]) -> Result<usize> {
                self.1.lock().expect("log").push(self.0);
                Ok(data.len())
            }
            fn send_feature_report(&mut self, _: &[u8]) -> Result<()> {
                Ok(())
            }
            fn get_feature_report(&mut self, _: &mut [u8]) -> Result<usize> {
                Ok(0)
            }
            fn read_timeout(&mut self, _: &mut [u8], _: Duration) -> Result<usize> {
                Ok(0)
            }
        }

        let log = Arc::new(Mutex::new(Vec::new()));
        let row = device_row(0x1B6E).expect("K57");
        let threads: Vec<_> = (1..=2u8)
            .map(|tag| {
                let log = log.clone();
                std::thread::spawn(move || {
                    let mut t = Tagged(tag, log);
                    let s = Session::open(&mut t, Target::Wired(row)).expect("open");
                    for _ in 0..4 {
                        s.write_colors(&mut t, &[rgb(tag, 0, 0); 137])
                            .expect("frame");
                    }
                })
            })
            .collect();
        for th in threads {
            th.join().expect("thread");
        }
        let log = log.lock().expect("log");
        // Each open is 2 reports and each frame 9; a whole transaction is one run.
        let mut runs = Vec::new();
        for &tag in log.iter() {
            match runs.last_mut() {
                Some((t, n)) if *t == tag => *n += 1,
                _ => runs.push((tag, 1usize)),
            }
        }
        assert!(
            runs.iter().all(|(_, n)| n % 9 == 0 || n % 9 == 2),
            "interleaved: {runs:?}"
        );
    }
}
