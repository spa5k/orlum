// SPDX-License-Identifier: GPL-3.0-or-later
// Ported from OpenRGB: Controllers/CorsairPeripheralController/CorsairPeripheralController.cpp @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Ported from OpenRGB: Controllers/CorsairPeripheralController/CorsairPeripheralController.h @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Ported from OpenRGB: Controllers/CorsairPeripheralController/CorsairPeripheralControllerDetect.cpp @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Ported from OpenRGB: Controllers/CorsairPeripheralController/RGBController_CorsairPeripheral.cpp @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Ported from OpenRGB: Controllers/CorsairPeripheralController/CorsairK55RGBPROXTController.cpp @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Upstream copyright: Adam Honse (CalcProgrammer1), 2020; part of the OpenRGB project.
// Copyright (C) 2026 Lightsmith contributors
//! `corsair_legacy`: the legacy Corsair peripheral protocol (K55/K65/K68/K70/K95/Strafe
//! keyboards and the wired legacy mice), plus the K55 RGB PRO XT. Experimental.
//!
//! Legacy devices: 65-byte output reports (report id 0) on USB interface 1, usage page
//! `0xFFC2`. Byte 1 is the command (`0x07` write, `0x0E` read, `0x7F` stream), byte 2 the
//! property.
//!
//! - open: READ firmware info `0E 01` (reply byte `0x14` = device type, `0x17` = physical
//!   layout, `0x09.0x08` = firmware; retried while a freshly booted keyboard answers zeros,
//!   falling back to a feature report when no input report comes). Mice: special function
//!   `07 04 02`, lighting control `07 05 02 00 01`. Keyboards: lighting control
//!   `07 05 02 00 03`; the K55, K68 RGB, K70 MK.2 family and K95 Platinum also need special
//!   function `07 04 02` first and, after it, `07 05 08 00 01` plus four key-input routing
//!   reports `07 40 1E` (30 `(key id, 0xC0)` pairs each, skipping layout-specific ids).
//! - frame: keyboards stream three colour planes (all R, all G, all B) of 144 bytes (168 on
//!   the K95 and K95 Platinum), each as `7F 01`, `7F 02`, `7F 03` (60, 60, 24 or 48 bytes from
//!   byte 5) followed by `07 28 <channel> 03 <finish>`; the K55 takes three zone colours in
//!   `07 25`; mice take 15 `<id, R, G, B>` tuples in `07 22 0F 00`.
//! - close: special function `07 04 01` (hardware lighting), also when the device is
//!   dropped. Mice get their hardware DPI and sniper buttons back with it.
//!
//! K55 RGB PRO XT (`1ba1`): a Bragi-framed keyboard on interface 1, usage page `0xFF42`
//! (write command `0x08`): open = SET render mode software `08 01 03 00 02`, GET `08 02 5F`,
//! START `08 0D 00 01`; frame = three 137-byte planes in one block write (`08 06 00 9B 01`,
//! data from byte 12, then six `08 07 00` reports with data from byte 4); close = SET render
//! mode hardware `08 01 03 00 01` (upstream sends this with byte 1 = 0, which looks like a
//! slip; Lightsmith uses the Bragi write command, as for every other Bragi device).
//!
//! Keyboards are published as one linear zone `Keys` whose LEDs are the plane slots in
//! order (the K95 Platinum's light bar is a second zone `Light Bar`); slots no key uses are
//! sent too. No hardware-mode (`07 17` file `lght_00.d`), profile (`0x13`), reset (`0x02`)
//! or brightness command is sent.

use std::time::Duration;

use lightsmith_core::{
    DeviceId, DeviceInfo, DeviceKind, Error, ModeInfo, ModeParams, ModeSettings, Result, Rgb, Zone,
};

use super::{VID, direct_caps, find_interface, hid, traffic_lock, unsupported, with_device};
use crate::hid::{HidCandidate, HidInterface};
use crate::transport::Transport;
use crate::{Candidate, Detector, Device, Frame, Stability, check_frame_len};

/// Driver name.
pub const DRIVER: &str = "corsair_legacy";
/// USB interface of the lighting collection.
pub const INTERFACE: i32 = 1;
/// Vendor usage page of the legacy lighting collection.
pub const USAGE_PAGE: u16 = 0xFFC2;
/// Vendor usage page of the K55 RGB PRO XT lighting collection.
pub const USAGE_PAGE_PRO_XT: u16 = 0xFF42;

/// Report size including the report id byte.
pub const REPORT_LEN: usize = 65;

/// Write a property.
pub const CMD_WRITE: u8 = 0x07;
/// Read a property.
pub const CMD_READ: u8 = 0x0E;
/// Stream a data packet.
pub const CMD_STREAM: u8 = 0x7F;

/// Firmware info (device type, layout, version).
pub const PROP_FIRMWARE: u8 = 0x01;
/// Special function control (software or hardware handling).
pub const PROP_SPECIAL_FUNCTION: u8 = 0x04;
/// Lighting control.
pub const PROP_LIGHTING_CONTROL: u8 = 0x05;
/// Mouse colours.
pub const PROP_MOUSE_COLOR: u8 = 0x22;
/// K55 three-zone colours.
pub const PROP_KB_ZONES_COLOR: u8 = 0x25;
/// Commit one streamed 24-bit keyboard colour plane.
pub const PROP_KB_COLOR_24: u8 = 0x28;
/// Key-input routing.
pub const PROP_KEY_INPUT: u8 = 0x40;

/// Software (host) control.
pub const CONTROL_SOFTWARE: u8 = 0x02;
/// Hardware (onboard) control.
pub const CONTROL_HARDWARE: u8 = 0x01;

/// Device type bytes of the firmware info reply.
pub const TYPE_KEYBOARD: u8 = 0xC0;
pub const TYPE_MOUSE: u8 = 0xC1;
pub const TYPE_PAD: u8 = 0xC2;
/// Physical layout byte of an ISO keyboard.
pub const LAYOUT_ISO: u8 = 0x01;

/// Mouse colour tuples per report.
pub const MOUSE_IDS: u8 = 15;
/// Keyboard plane slots published in `Keys`.
pub const KEY_SLOTS: usize = 144;

/// Bragi write command of the K55 RGB PRO XT.
const PRO_XT_WRITE: u8 = 0x08;
/// K55 RGB PRO XT colour bank (slots per plane).
pub const PRO_XT_SLOTS: usize = 137;
const PRO_XT_FIRST_DATA: usize = 12;
const PRO_XT_NEXT_DATA: usize = 4;
const PRO_XT_NEXT_REPORTS: usize = 6;

const FW_ATTEMPTS: u32 = 10;
const FW_TIMEOUT: Duration = Duration::from_millis(1000);
const FW_RETRY_DELAY: Duration = Duration::from_millis(200);

/// At most 30 frames per second; a keyboard frame is 12 reports.
pub const MIN_FRAME_INTERVAL: Duration = Duration::from_millis(33);
/// The K55 RGB PRO XT drops back to its own effect after about 50 s without a frame
/// (upstream keep-alive thread); the legacy devices keep their colours.
pub const PRO_XT_KEEPALIVE: Duration = Duration::from_secs(20);

/// Plane slots of the K95 Platinum light bar, left to right (upstream LED order).
pub const LIGHT_BAR_SLOTS: [u8; 19] = [
    144, 145, 146, 158, 160, 147, 148, 149, 150, 151, 152, 153, 154, 155, 159, 162, 161, 156, 157,
];

/// Key ids the key-input routing skips on ANSI (and every non-ISO) keyboards.
const SKIP_ANSI: &[u8] = &[
    0x31, 0x3f, 0x41, 0x42, 0x51, 0x53, 0x55, 0x6f, 0x7e, 0x7f, 0x80, 0x81,
];
/// Key ids the key-input routing skips on ISO keyboards.
const SKIP_ISO: &[u8] = &[
    0x3f, 0x41, 0x42, 0x50, 0x53, 0x55, 0x6f, 0x78, 0x7e, 0x7f, 0x80, 0x81,
];
/// Key ids the key-input routing skips on ISO K70 MK.2 keyboards.
const SKIP_ISO_K70_MK2: &[u8] = &[
    0x3f, 0x41, 0x42, 0x50, 0x53, 0x55, 0x6f, 0x78, 0x79, 0x7a, 0x7b, 0x7c, 0x7d, 0x7e, 0x7f, 0x80,
    0x81,
];

/// Keyboard family (upstream "logical layout").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Board {
    /// 144-slot planes, no extra set-up.
    Normal,
    /// Three zones, `07 25`.
    K55,
    /// K70 MK.2 family (also K70 RAPIDFIRE and Strafe MK.2).
    K70Mk2,
    /// K68 RGB.
    K68,
    /// K95 RGB: 168-slot planes.
    K95,
    /// K95 Platinum: 168-slot planes with the light bar.
    K95Platinum,
}

impl Board {
    /// Whether the open sequence needs special function control and key-input routing.
    pub fn needs_setup(self) -> bool {
        matches!(
            self,
            Self::K55 | Self::K70Mk2 | Self::K68 | Self::K95Platinum
        )
    }

    /// Bytes per colour plane.
    pub fn plane_len(self) -> usize {
        match self {
            Self::K95 | Self::K95Platinum => 168,
            _ => KEY_SLOTS,
        }
    }

    /// Plane slot of frame LED `i`.
    fn slot(self, i: usize) -> usize {
        match i.checked_sub(KEY_SLOTS) {
            Some(bar) if self == Self::K95Platinum => usize::from(LIGHT_BAR_SLOTS[bar]),
            _ => i,
        }
    }
}

/// One named LED of a legacy mouse: zone name and wire id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MouseLed {
    pub name: &'static str,
    pub id: u8,
}

const fn led(name: &'static str, id: u8) -> MouseLed {
    MouseLed { name, id }
}

/// What a device is and which protocol it speaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    Keyboard(Board),
    /// Named LEDs, or `None` for the 15 anonymous upstream LEDs.
    Mouse(Option<&'static [MouseLed]>),
    /// K55 RGB PRO XT (Bragi framing).
    K55ProXt,
}

/// One supported device.
#[derive(Debug, Clone, Copy)]
pub struct Row {
    pub pid: u16,
    pub name: &'static str,
    pub family: Family,
}

impl Row {
    /// Device kind.
    pub fn kind(&self) -> DeviceKind {
        match self.family {
            Family::Mouse(_) => DeviceKind::Mouse,
            _ => DeviceKind::Keyboard,
        }
    }

    /// Usage page of the lighting collection.
    pub fn usage_page(&self) -> u16 {
        match self.family {
            Family::K55ProXt => USAGE_PAGE_PRO_XT,
            _ => USAGE_PAGE,
        }
    }

    /// Zones in frame order.
    pub fn zones(&self) -> Result<Vec<Zone>> {
        match self.family {
            Family::Keyboard(Board::K55) => ["Left", "Middle", "Right"]
                .into_iter()
                .map(Zone::single)
                .collect(),
            Family::Keyboard(Board::K95Platinum) => Ok(vec![
                Zone::linear("Keys", KEY_SLOTS, None)?,
                Zone::linear("Light Bar", LIGHT_BAR_SLOTS.len(), None)?,
            ]),
            Family::Keyboard(_) => Ok(vec![Zone::linear("Keys", KEY_SLOTS, None)?]),
            Family::Mouse(Some(leds)) => leds.iter().map(|l| Zone::single(l.name)).collect(),
            Family::Mouse(None) => Ok(vec![Zone::linear("LEDs", usize::from(MOUSE_IDS), None)?]),
            Family::K55ProXt => Ok(vec![Zone::linear("Keys", PRO_XT_SLOTS, None)?]),
        }
    }
}

const fn kb(pid: u16, name: &'static str, board: Board) -> Row {
    Row {
        pid,
        name,
        family: Family::Keyboard(board),
    }
}

const fn mouse(pid: u16, name: &'static str, leds: Option<&'static [MouseLed]>) -> Row {
    Row {
        pid,
        name,
        family: Family::Mouse(leds),
    }
}

const M65_ELITE: &[MouseLed] = &[led("Logo", 2), led("DPI", 3), led("Scroll Wheel", 4)];
const SABRE: &[MouseLed] = &[
    led("Underglow", 1),
    led("Logo", 2),
    led("DPI", 3),
    led("Scroll Wheel", 4),
];
const HARPOON_PRO: &[MouseLed] = &[led("Logo", 3)];

use Board::{K55, K68, K70Mk2, K95, K95Platinum, Normal};

/// Every keyboard and mouse OpenRGB's legacy peripheral detector registers (the MM800
/// and ST100 are protocol packs), plus the K55 RGB PRO XT.
pub static DEVICES: &[Row] = &[
    kb(0x1B3D, "K55 RGB", K55),
    kb(0x1B17, "K65 RGB", Normal),
    kb(0x1B37, "K65 LUX RGB", Normal),
    kb(0x1B39, "K65 RGB RAPIDFIRE", Normal),
    kb(0x1B4F, "K68 RGB", K68),
    kb(0x1B3F, "K68 RED", Normal),
    kb(0x1BA5, "K68 RED SHADOW", Normal),
    kb(0x1B13, "K70 RGB", Normal),
    kb(0x1B36, "K70 LUX", Normal),
    kb(0x1B33, "K70 LUX RGB", Normal),
    kb(0x1B38, "K70 RGB RAPIDFIRE", K70Mk2),
    kb(0x1B49, "K70 RGB MK.2", K70Mk2),
    kb(0x1B6B, "K70 RGB MK.2 SE", K70Mk2),
    kb(0x1B55, "K70 RGB MK.2 Low Profile", K70Mk2),
    kb(0x1BC6, "K70 RGB PRO Optomechanical", Normal),
    kb(0x1B11, "K95 RGB", K95),
    kb(0x1B2D, "K95 RGB PLATINUM", K95Platinum),
    kb(0x1B82, "K95 RGB PLATINUM SE", K95Platinum),
    kb(0x1B20, "Strafe", Normal),
    kb(0x1B44, "Strafe Red", Normal),
    kb(0x1B48, "Strafe MK.2", K70Mk2),
    Row {
        pid: 0x1BA1,
        name: "K55 RGB PRO XT",
        family: Family::K55ProXt,
    },
    mouse(0x1B34, "Glaive RGB", None),
    mouse(0x1B74, "Glaive RGB PRO", None),
    mouse(0x1B3C, "Harpoon RGB", None),
    mouse(0x1B75, "Harpoon RGB PRO", Some(HARPOON_PRO)),
    mouse(0x1B5D, "Ironclaw RGB", Some(M65_ELITE)),
    mouse(0x1B12, "M65", None),
    mouse(0x1B2E, "M65 PRO", None),
    mouse(0x1B5A, "M65 RGB Elite", Some(M65_ELITE)),
    mouse(0x1B5C, "Nightsword", None),
    mouse(0x1B1E, "Scimitar RGB", None),
    mouse(0x1B3E, "Scimitar PRO RGB", None),
    mouse(0x1B8B, "Scimitar Elite RGB", None),
    mouse(0x1B2F, "Sabre RGB", Some(SABRE)),
    mouse(0x1B32, "Sabre RGB Optical", None),
];

/// The row for a PID.
pub fn device_row(pid: u16) -> Option<&'static Row> {
    DEVICES.iter().find(|r| r.pid == pid)
}

/// A zeroed report with `bytes` from byte 1 on.
fn report(bytes: &[u8]) -> Vec<u8> {
    let mut r = vec![0u8; REPORT_LEN];
    r[1..=bytes.len()].copy_from_slice(bytes);
    r
}

/// A stream report: packet id, length, data from byte 5.
fn stream(packet: u8, data: &[u8]) -> Vec<u8> {
    let len = u8::try_from(data.len()).unwrap_or(u8::MAX);
    let mut r = report(&[CMD_STREAM, packet, len]);
    r[5..5 + data.len()].copy_from_slice(data);
    r
}

/// The four key-input routing reports of the K55, K68, K70 MK.2 and K95 Platinum
/// families: 120 key ids in order, minus the ids the layout skips, each with `0xC0`.
pub fn key_input_reports(board: Board, layout: u8) -> Vec<Vec<u8>> {
    let skip = match (layout, board) {
        (LAYOUT_ISO, Board::K70Mk2) => SKIP_ISO_K70_MK2,
        (LAYOUT_ISO, _) => SKIP_ISO,
        _ => SKIP_ANSI,
    };
    let mut id: u8 = 0;
    (0..4)
        .map(|_| {
            let mut r = report(&[CMD_WRITE, PROP_KEY_INPUT, 0x1E]);
            for j in 0..30 {
                for &s in skip {
                    if id == s {
                        id += 1;
                    }
                }
                r[5 + 2 * j] = id;
                r[6 + 2 * j] = 0xC0;
                id += 1;
            }
            r
        })
        .collect()
}

/// The reports of one keyboard frame: per colour channel, three stream reports and a
/// commit.
pub fn keyboard_reports(board: Board, colors: &[Rgb]) -> Vec<Vec<u8>> {
    let len = board.plane_len();
    let mut planes = [vec![0u8; len], vec![0u8; len], vec![0u8; len]];
    for (i, c) in colors.iter().enumerate() {
        let slot = board.slot(i);
        if slot < len {
            planes[0][slot] = c.r;
            planes[1][slot] = c.g;
            planes[2][slot] = c.b;
        }
    }
    let mut out = Vec::with_capacity(12);
    for (channel, plane) in (1u8..).zip(&planes) {
        out.push(stream(1, &plane[0..60]));
        out.push(stream(2, &plane[60..120]));
        out.push(stream(3, &plane[120..]));
        let finish = if channel == 3 { 2 } else { 1 };
        out.push(report(&[CMD_WRITE, PROP_KB_COLOR_24, channel, 3, finish]));
    }
    out
}

/// The K55 zone report (left, middle, right).
pub fn k55_report(colors: &[Rgb]) -> Vec<u8> {
    let mut r = report(&[CMD_WRITE, PROP_KB_ZONES_COLOR, 0x00, 0x00]);
    for (i, c) in colors.iter().take(3).enumerate() {
        r[5 + 3 * i..8 + 3 * i].copy_from_slice(&[c.r, c.g, c.b]);
    }
    r
}

/// The mouse report: 15 `<id, R, G, B>` tuples; named LEDs take the frame colours, the
/// other ids are sent black.
pub fn mouse_report(leds: Option<&[MouseLed]>, colors: &[Rgb]) -> Vec<u8> {
    let mut wire = [Rgb { r: 0, g: 0, b: 0 }; MOUSE_IDS as usize];
    match leds {
        Some(leds) => {
            for (l, c) in leds.iter().zip(colors) {
                wire[usize::from(l.id)] = *c;
            }
        }
        None => {
            for (w, c) in wire.iter_mut().zip(colors) {
                *w = *c;
            }
        }
    }
    let mut r = report(&[CMD_WRITE, PROP_MOUSE_COLOR, MOUSE_IDS, 0x00]);
    for (id, c) in (0u8..).zip(&wire) {
        let at = 5 + 4 * usize::from(id);
        r[at..at + 4].copy_from_slice(&[id, c.r, c.g, c.b]);
    }
    r
}

/// The K55 RGB PRO XT block write: three 137-slot planes.
pub fn pro_xt_reports(colors: &[Rgb]) -> Vec<Vec<u8>> {
    let mut data = vec![0u8; 3 * PRO_XT_SLOTS];
    for (i, c) in colors.iter().take(PRO_XT_SLOTS).enumerate() {
        data[i] = c.r;
        data[PRO_XT_SLOTS + i] = c.g;
        data[2 * PRO_XT_SLOTS + i] = c.b;
    }
    let len = u16::try_from(data.len()).unwrap_or(u16::MAX).to_le_bytes();
    let mut first = report(&[PRO_XT_WRITE, 0x06, 0x00, len[0], len[1]]);
    let n = REPORT_LEN - PRO_XT_FIRST_DATA;
    first[PRO_XT_FIRST_DATA..].copy_from_slice(&data[..n]);
    let mut out = vec![first];
    let mut rest = data[n..].chunks(REPORT_LEN - PRO_XT_NEXT_DATA);
    for _ in 0..PRO_XT_NEXT_REPORTS {
        let mut r = report(&[PRO_XT_WRITE, 0x07, 0x00]);
        if let Some(chunk) = rest.next() {
            r[PRO_XT_NEXT_DATA..PRO_XT_NEXT_DATA + chunk.len()].copy_from_slice(chunk);
        }
        out.push(r);
    }
    out
}

/// What the firmware info reply said.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FirmwareInfo {
    pub device_type: u8,
    pub layout: u8,
    pub version: (u8, u8),
}

/// Ask for the firmware info until the device answers with a known device type.
fn read_firmware(t: &mut dyn Transport) -> Result<FirmwareInfo> {
    let query = report(&[CMD_READ, PROP_FIRMWARE]);
    for attempt in 1..=FW_ATTEMPTS {
        let mut buf = [0u8; REPORT_LEN];
        let offset = {
            let _guard = traffic_lock();
            t.write(&query)?;
            let n = t.read_timeout(&mut buf, FW_TIMEOUT)?;
            if n == 0 {
                // No input report: ask again and read the answer as a feature report.
                buf = [0u8; REPORT_LEN];
                t.send_feature_report(&query)?;
                t.get_feature_report(&mut buf)?;
                1
            } else {
                0
            }
        };
        let device_type = buf[0x14 + offset];
        tracing::debug!(
            bus = "hid",
            driver = DRIVER,
            attempt,
            device_type = format_args!("{device_type:02x}"),
            "legacy Corsair firmware info"
        );
        if matches!(device_type, TYPE_KEYBOARD | TYPE_MOUSE | TYPE_PAD) {
            return Ok(FirmwareInfo {
                device_type,
                layout: buf[0x17 + offset],
                version: (buf[0x09 + offset], buf[0x08 + offset]),
            });
        }
        if attempt < FW_ATTEMPTS {
            std::thread::sleep(FW_RETRY_DELAY);
        }
    }
    Err(Error::device_io(
        "the device did not answer the firmware info query with a device type",
    ))
}

/// Protocol state of one opened device.
#[derive(Debug)]
pub struct Session {
    pub row: &'static Row,
    pub firmware: Option<FirmwareInfo>,
}

impl Session {
    /// Run the open sequence: firmware info, then software lighting.
    pub fn open(t: &mut dyn Transport, row: &'static Row) -> Result<Self> {
        let mut session = Self {
            row,
            firmware: None,
        };
        let init = match row.family {
            Family::K55ProXt => vec![
                report(&[PRO_XT_WRITE, 0x01, 0x03, 0x00, 0x02]),
                report(&[PRO_XT_WRITE, 0x02, 0x5F]),
                report(&[PRO_XT_WRITE, 0x0D, 0x00, 0x01]),
            ],
            family => {
                let fw = read_firmware(t)?;
                session.firmware = Some(fw);
                let expected = match family {
                    Family::Mouse(_) => TYPE_MOUSE,
                    _ => TYPE_KEYBOARD,
                };
                if fw.device_type != expected {
                    return Err(unsupported(
                        format!(
                            "device type {:#04x} does not match the table ({expected:#04x})",
                            fw.device_type
                        ),
                        "this Corsair device is not supported by corsair_legacy",
                    ));
                }
                Self::init_reports(family, fw.layout)
            }
        };
        let _guard = traffic_lock();
        for r in &init {
            t.write(r)?;
        }
        Ok(session)
    }

    /// The software-lighting reports sent after the firmware info.
    fn init_reports(family: Family, layout: u8) -> Vec<Vec<u8>> {
        let special = report(&[CMD_WRITE, PROP_SPECIAL_FUNCTION, CONTROL_SOFTWARE]);
        let lighting = |byte5: u8| {
            report(&[
                CMD_WRITE,
                PROP_LIGHTING_CONTROL,
                CONTROL_SOFTWARE,
                0x00,
                byte5,
            ])
        };
        match family {
            Family::Mouse(_) => vec![special, lighting(0x01)],
            Family::Keyboard(board) if board.needs_setup() => {
                let mut out = vec![special, lighting(0x03)];
                out.push(report(&[
                    CMD_WRITE,
                    PROP_LIGHTING_CONTROL,
                    0x08,
                    0x00,
                    0x01,
                ]));
                out.extend(key_input_reports(board, layout));
                out
            }
            Family::Keyboard(_) => vec![lighting(0x03)],
            Family::K55ProXt => Vec::new(),
        }
    }

    /// The reports of one frame.
    pub fn frame_reports(&self, colors: &[Rgb]) -> Vec<Vec<u8>> {
        match self.row.family {
            Family::Keyboard(Board::K55) => vec![k55_report(colors)],
            Family::Keyboard(board) => keyboard_reports(board, colors),
            Family::Mouse(leds) => vec![mouse_report(leds, colors)],
            Family::K55ProXt => pro_xt_reports(colors),
        }
    }

    /// Send one frame.
    pub fn write_colors(&self, t: &mut dyn Transport, colors: &[Rgb]) -> Result<()> {
        let reports = self.frame_reports(colors);
        let _guard = traffic_lock();
        for r in &reports {
            t.write(r)?;
        }
        Ok(())
    }

    /// The report that hands lighting back to the device.
    pub fn hardware_report(family: Family) -> Vec<u8> {
        match family {
            Family::K55ProXt => report(&[PRO_XT_WRITE, 0x01, 0x03, 0x00, 0x01]),
            _ => report(&[CMD_WRITE, PROP_SPECIAL_FUNCTION, CONTROL_HARDWARE]),
        }
    }

    /// Hand lighting back to the device.
    pub fn close(&self, t: &mut dyn Transport) -> Result<()> {
        let _guard = traffic_lock();
        t.write(&Self::hardware_report(self.row.family))?;
        Ok(())
    }
}

/// The legacy Corsair peripheral detector.
pub static DETECTOR: LegacyDetector = LegacyDetector;

/// Claims table VID:PIDs on interface 1, usage page `0xFFC2` (`0xFF42` for the K55 RGB
/// PRO XT).
pub struct LegacyDetector;

/// The lighting collection of `h`, if any.
pub fn lighting_interface(h: &HidCandidate) -> Option<&HidInterface> {
    let row = device_row(h.pid)?;
    find_interface(h, INTERFACE, row.usage_page(), None)
}

impl Detector for LegacyDetector {
    fn name(&self) -> &'static str {
        DRIVER
    }

    fn stability(&self) -> Stability {
        Stability::Experimental
    }

    fn matches(&self, c: &Candidate) -> bool {
        hid(c).is_some_and(|h| h.vid == VID && lighting_interface(h).is_some())
    }

    fn identify(&self, c: &Candidate) -> Option<DeviceId> {
        hid(c).map(|h| h.id.clone())
    }

    fn open(&self, c: &Candidate) -> Result<Box<dyn Device>> {
        let h = hid(c).ok_or_else(|| Error::internal("corsair_legacy: not a HID candidate"))?;
        open_hid(h)
    }
}

#[cfg(windows)]
fn open_hid(h: &HidCandidate) -> Result<Box<dyn Device>> {
    let iface = lighting_interface(h).ok_or_else(|| {
        unsupported(
            format!("{} has no legacy Corsair lighting collection", h.id),
            "expected HID interface 1, usage page 0xFFC2 (0xFF42 on the K55 RGB PRO XT)",
        )
    })?;
    let transport =
        super::open_transport(iface, &format!("Corsair lighting interface of {}", h.id))?;
    Ok(Box::new(LegacyDevice::open(transport, h)?))
}

#[cfg(not(windows))]
fn open_hid(h: &HidCandidate) -> Result<Box<dyn Device>> {
    Err(unsupported(
        format!("HID devices are not supported on this OS ({})", h.id),
        "legacy Corsair peripherals are only supported on Windows",
    ))
}

/// An opened legacy Corsair keyboard or mouse (or K55 RGB PRO XT).
pub struct LegacyDevice {
    info: DeviceInfo,
    transport: Box<dyn Transport>,
    session: Session,
    closed: bool,
}

impl LegacyDevice {
    /// Run the open sequence on `transport` and build the device.
    pub fn open(mut transport: Box<dyn Transport>, h: &HidCandidate) -> Result<Self> {
        let row = device_row(h.pid).ok_or_else(|| {
            unsupported(
                format!("{} is not in the legacy Corsair table", h.id),
                "this Corsair device is not supported by corsair_legacy",
            )
        })?;
        let opened = Session::open(transport.as_mut(), row)
            .and_then(|session| Ok((session, row.zones()?)))
            .map_err(|e| with_device(&h.id, &e));
        let (session, zones) = match opened {
            Ok(v) => v,
            Err(e) => {
                // Software lighting may already be on: hand it back before failing.
                let _guard = traffic_lock();
                let _ = transport.write(&Session::hardware_report(row.family));
                return Err(e);
            }
        };
        let info = DeviceInfo {
            id: h.id.clone(),
            kind: row.kind(),
            vendor: "Corsair".into(),
            name: format!("Corsair {}", row.name),
            location: format!("HID: {}", h.location),
            serial: h.serial.clone(),
            zones,
            modes: vec![ModeInfo::new("Direct", ModeParams::default())],
            caps: direct_caps(),
            min_frame_interval: MIN_FRAME_INTERVAL,
            keepalive_interval: matches!(row.family, Family::K55ProXt).then_some(PRO_XT_KEEPALIVE),
            model: None,
            firmware_version: session
                .firmware
                .map(|f| format!("{}.{}", f.version.0, f.version.1)),
            properties: Vec::new(),
        };
        info.validate()?;
        tracing::info!(
            device_id = %h.id,
            bus = "hid",
            driver = DRIVER,
            pid = format_args!("{:04x}", row.pid),
            layout = session.firmware.map(|f| f.layout),
            "legacy Corsair device opened in software mode"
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

impl Device for LegacyDevice {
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
                "legacy Corsair devices take RGB frames",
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
            "legacy Corsair device released to hardware mode"
        );
        result
    }
}

impl Drop for LegacyDevice {
    fn drop(&mut self) {
        let _ = self.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hid::corsair::test_util::{Shared, candidate, hid as hid_of};

    fn rgb(r: u8, g: u8, b: u8) -> Rgb {
        Rgb { r, g, b }
    }

    /// A 64-byte firmware info reply (no report id): type, layout, firmware 3.20.
    fn fw_reply(device_type: u8, layout: u8) -> Vec<u8> {
        let mut r = vec![0u8; 64];
        r[0] = CMD_READ;
        r[1] = PROP_FIRMWARE;
        r[0x08] = 20;
        r[0x09] = 3;
        r[0x14] = device_type;
        r[0x17] = layout;
        r
    }

    fn out(bytes: &[u8]) -> Vec<u8> {
        let mut r = vec![0u8; REPORT_LEN];
        r[..bytes.len()].copy_from_slice(bytes);
        r
    }

    fn open(pid: u16, reads: Vec<Vec<u8>>) -> (LegacyDevice, Shared) {
        let page = device_row(pid).expect("row").usage_page();
        let c = candidate(VID, pid, &[(0, 0x0001, 0x06), (1, page, 0x0004)]);
        assert!(DETECTOR.matches(&c));
        let t = Shared::new(reads);
        let dev = LegacyDevice::open(Box::new(t.clone()), hid_of(&c)).expect("open");
        (dev, t)
    }

    #[test]
    fn table_is_consistent_and_claims_no_other_drivers_pids() {
        let keyboards = DEVICES
            .iter()
            .filter(|r| r.kind() == DeviceKind::Keyboard)
            .count();
        assert_eq!((DEVICES.len(), keyboards), (36, 22));
        let mut pids: Vec<u16> = DEVICES.iter().map(|r| r.pid).collect();
        pids.sort_unstable();
        pids.dedup();
        assert_eq!(pids.len(), DEVICES.len(), "PIDs are unique");
        for r in DEVICES {
            r.zones().expect("zones");
            assert!(
                super::super::bragi::target(r.pid).is_none(),
                "{:04x}",
                r.pid
            );
            // Every other detector (packs, bragi, ...) leaves the lighting collection alone.
            let c = candidate(VID, r.pid, &[(INTERFACE, r.usage_page(), 0x0004)]);
            for d in crate::hid::HID_DETECTORS.iter() {
                if d.name() != DRIVER {
                    assert!(!d.matches(&c), "{} also claims {:04x}", d.name(), r.pid);
                }
            }
        }
        // MM800 and ST100 are protocol packs; Dark Core wired is not in this protocol.
        for pid in [0x1B3B, 0x0A34, 0x1B35] {
            assert!(device_row(pid).is_none());
        }
    }

    #[test]
    fn unknown_device_or_interface_is_not_claimed() {
        // A Bragi keyboard and the Commander Core.
        for pid in [0x1BFD, 0x0C1C] {
            assert!(!DETECTOR.matches(&candidate(VID, pid, &[(1, USAGE_PAGE, 4)])));
        }
        assert!(!DETECTOR.matches(&candidate(VID, 0x1B49, &[(0, USAGE_PAGE, 4)])));
        assert!(!DETECTOR.matches(&candidate(VID, 0x1B49, &[(1, USAGE_PAGE_PRO_XT, 4)])));
        assert!(!DETECTOR.matches(&candidate(VID, 0x1BA1, &[(1, USAGE_PAGE, 4)])));
        assert!(!DETECTOR.matches(&candidate(0x046D, 0x1B49, &[(1, USAGE_PAGE, 4)])));
        assert!(DETECTOR.matches(&candidate(VID, 0x1BA1, &[(1, USAGE_PAGE_PRO_XT, 1)])));
        assert_eq!(DETECTOR.stability(), Stability::Experimental);
    }

    #[test]
    fn key_input_routing_skips_layout_ids() {
        let ansi = key_input_reports(Board::K95Platinum, 0x00);
        assert_eq!(ansi.len(), 4);
        assert_eq!(&ansi[0][..7], &[0x00, 0x07, 0x40, 0x1E, 0x00, 0x00, 0xC0]);
        let ids: Vec<u8> = ansi
            .iter()
            .flat_map(|r| (0..30).map(move |j| r[5 + 2 * j]))
            .collect();
        assert_eq!(ids.len(), 120);
        assert!(ids.iter().all(|id| !SKIP_ANSI.contains(id)));
        assert!(ids.windows(2).all(|w| w[0] < w[1]));
        assert_eq!(ids[48], 0x30);
        assert_eq!(ids[49], 0x32, "0x31 is skipped on ANSI");
        let iso = key_input_reports(Board::K70Mk2, LAYOUT_ISO);
        let iso_ids: Vec<u8> = iso
            .iter()
            .flat_map(|r| (0..30).map(move |j| r[5 + 2 * j]))
            .collect();
        assert!(iso_ids.contains(&0x31));
        assert!(iso_ids.iter().all(|id| !SKIP_ISO_K70_MK2.contains(id)));
        assert_eq!(*iso_ids.last().expect("ids"), 120 + 17 - 1);
    }

    /// K70 RGB MK.2, ISO: full set-up, 12-report frames, hardware mode on drop.
    #[test]
    fn k70_mk2_open_frame_close() {
        let (mut dev, t) = open(0x1B49, vec![fw_reply(TYPE_KEYBOARD, LAYOUT_ISO)]);
        let mut expected = vec![
            out(&[0x00, 0x0E, 0x01]),
            out(&[0x00, 0x07, 0x04, 0x02]),
            out(&[0x00, 0x07, 0x05, 0x02, 0x00, 0x03]),
            out(&[0x00, 0x07, 0x05, 0x08, 0x00, 0x01]),
        ];
        expected.extend(key_input_reports(Board::K70Mk2, LAYOUT_ISO));
        assert_eq!(t.take_writes(), expected);
        assert_eq!(dev.info().kind, DeviceKind::Keyboard);
        assert_eq!(dev.info().led_count(), 144);
        assert_eq!(dev.info().zones[0].name(), "Keys");
        assert_eq!(dev.info().firmware_version.as_deref(), Some("3.20"));
        assert_eq!(dev.info().keepalive_interval, None);

        let mut colors = vec![rgb(0, 0, 0); 144];
        colors[0] = rgb(0x11, 0x22, 0x33);
        colors[61] = rgb(0x44, 0x55, 0x66);
        colors[143] = rgb(0x77, 0x88, 0x99);
        dev.write_frame(Frame::Rgb(&colors)).expect("frame");
        let writes = t.take_writes();
        assert_eq!(writes.len(), 12);
        let mut red1 = out(&[0x00, 0x7F, 0x01, 60]);
        red1[5] = 0x11;
        let mut red2 = out(&[0x00, 0x7F, 0x02, 60]);
        red2[5 + 1] = 0x44;
        let mut red3 = out(&[0x00, 0x7F, 0x03, 24]);
        red3[5 + 23] = 0x77;
        assert_eq!(writes[0], red1);
        assert_eq!(writes[1], red2);
        assert_eq!(writes[2], red3);
        assert_eq!(writes[3], out(&[0x00, 0x07, 0x28, 0x01, 0x03, 0x01]));
        assert_eq!(writes[4][5], 0x22);
        assert_eq!(writes[7], out(&[0x00, 0x07, 0x28, 0x02, 0x03, 0x01]));
        assert_eq!(writes[10][5 + 23], 0x99);
        assert_eq!(writes[11], out(&[0x00, 0x07, 0x28, 0x03, 0x03, 0x02]));

        drop(dev);
        assert_eq!(
            t.take_writes(),
            vec![out(&[0x00, 0x07, 0x04, 0x01])],
            "the last report sets hardware mode"
        );
        assert_eq!(t.remaining_reads(), 0);
    }

    /// K95 Platinum: 168-byte planes, light bar in slots 144..163.
    #[test]
    fn k95_platinum_light_bar() {
        let (mut dev, t) = open(0x1B2D, vec![fw_reply(TYPE_KEYBOARD, 0x00)]);
        assert_eq!(t.take_writes().len(), 4 + 4);
        let names: Vec<&str> = dev.info().zones.iter().map(|z| z.name()).collect();
        assert_eq!(names, ["Keys", "Light Bar"]);
        assert_eq!(dev.info().led_count(), 163);
        let mut colors = vec![rgb(0, 0, 0); 163];
        colors[144] = rgb(0xA1, 0, 0); // light bar 1 = slot 144
        colors[147] = rgb(0xA4, 0, 0); // light bar 4 = slot 158
        dev.write_frame(Frame::Rgb(&colors)).expect("frame");
        let writes = t.take_writes();
        let mut red3 = out(&[0x00, 0x7F, 0x03, 48]);
        red3[5 + 24] = 0xA1;
        red3[5 + 38] = 0xA4;
        assert_eq!(writes[2], red3);
    }

    /// Normal keyboards only switch lighting control; the K55 sends zone colours.
    #[test]
    fn k70_and_k55() {
        let (dev, t) = open(0x1B13, vec![fw_reply(TYPE_KEYBOARD, 0x00)]);
        assert_eq!(
            t.take_writes(),
            vec![
                out(&[0x00, 0x0E, 0x01]),
                out(&[0x00, 0x07, 0x05, 0x02, 0x00, 0x03])
            ]
        );
        drop(dev);
        t.take_writes();

        let (mut dev, t) = open(0x1B3D, vec![fw_reply(TYPE_KEYBOARD, 0x00)]);
        assert_eq!(t.take_writes().len(), 4 + 4);
        let names: Vec<&str> = dev.info().zones.iter().map(|z| z.name()).collect();
        assert_eq!(names, ["Left", "Middle", "Right"]);
        dev.write_frame(Frame::Rgb(&[rgb(1, 2, 3), rgb(4, 5, 6), rgb(7, 8, 9)]))
            .expect("frame");
        assert_eq!(
            t.take_writes(),
            vec![out(&[
                0x00, 0x07, 0x25, 0x00, 0x00, 1, 2, 3, 4, 5, 6, 7, 8, 9
            ])]
        );
    }

    /// M65 RGB Elite: named LEDs on ids 2, 3, 4; the other ids go out black.
    #[test]
    fn mouse_open_frame_close() {
        let (mut dev, t) = open(0x1B5A, vec![fw_reply(TYPE_MOUSE, 0x00)]);
        assert_eq!(
            t.take_writes(),
            vec![
                out(&[0x00, 0x0E, 0x01]),
                out(&[0x00, 0x07, 0x04, 0x02]),
                out(&[0x00, 0x07, 0x05, 0x02, 0x00, 0x01]),
            ]
        );
        assert_eq!(dev.info().kind, DeviceKind::Mouse);
        let names: Vec<&str> = dev.info().zones.iter().map(|z| z.name()).collect();
        assert_eq!(names, ["Logo", "DPI", "Scroll Wheel"]);
        dev.write_frame(Frame::Rgb(&[rgb(1, 2, 3), rgb(4, 5, 6), rgb(7, 8, 9)]))
            .expect("frame");
        let mut expected = vec![0x00, 0x07, 0x22, 0x0F, 0x00];
        for id in 0..15u8 {
            let c = match id {
                2 => [1, 2, 3],
                3 => [4, 5, 6],
                4 => [7, 8, 9],
                _ => [0, 0, 0],
            };
            expected.extend([id, c[0], c[1], c[2]]);
        }
        assert_eq!(t.take_writes(), vec![out(&expected)]);
        drop(dev);
        assert_eq!(t.take_writes(), vec![out(&[0x00, 0x07, 0x04, 0x01])]);
    }

    /// A cold-booted keyboard answers zeros, then nothing (feature report fallback).
    #[test]
    fn firmware_query_retries_and_falls_back_to_a_feature_report() {
        let mut feature = vec![0u8; 65];
        feature[1 + 0x14] = TYPE_MOUSE;
        feature[1 + 0x08] = 7;
        feature[1 + 0x09] = 2;
        let (dev, t) = open(0x1B34, vec![vec![0u8; 64], Vec::new(), feature]);
        assert_eq!(dev.info().firmware_version.as_deref(), Some("2.7"));
        assert_eq!(dev.info().led_count(), 15);
        let writes = t.take_writes();
        assert_eq!(writes[0], writes[1], "query sent twice");
        assert_eq!(writes.len(), 2 + 2);
    }

    #[test]
    fn wrong_device_type_fails_open_and_releases() {
        let c = candidate(VID, 0x1B12, &[(1, USAGE_PAGE, 4)]);
        let t = Shared::new(vec![fw_reply(TYPE_KEYBOARD, 0x00)]);
        assert!(LegacyDevice::open(Box::new(t.clone()), hid_of(&c)).is_err());
        assert_eq!(
            t.take_writes(),
            vec![out(&[0x00, 0x0E, 0x01]), out(&[0x00, 0x07, 0x04, 0x01])]
        );
    }

    /// K55 RGB PRO XT: Bragi-framed software mode, one 411-byte block write per frame.
    #[test]
    fn k55_pro_xt_open_frame_close() {
        let (mut dev, t) = open(0x1BA1, Vec::new());
        assert_eq!(
            t.take_writes(),
            vec![
                out(&[0x00, 0x08, 0x01, 0x03, 0x00, 0x02]),
                out(&[0x00, 0x08, 0x02, 0x5F]),
                out(&[0x00, 0x08, 0x0D, 0x00, 0x01]),
            ]
        );
        assert_eq!(dev.info().led_count(), PRO_XT_SLOTS);
        assert_eq!(dev.info().keepalive_interval, Some(PRO_XT_KEEPALIVE));
        assert_eq!(dev.info().firmware_version, None);
        let colors: Vec<Rgb> = (0..137u8).map(|i| rgb(i, 0x40, 0x80)).collect();
        dev.write_frame(Frame::Rgb(&colors)).expect("frame");
        let writes = t.take_writes();
        assert_eq!(writes.len(), 7);
        let mut data: Vec<u8> = (0..137u8).collect();
        data.extend([0x40; 137]);
        data.extend([0x80; 137]);
        let mut first = vec![0x00, 0x08, 0x06, 0x00, 0x9B, 0x01, 0, 0, 0, 0, 0, 0];
        first.extend_from_slice(&data[..53]);
        assert_eq!(writes[0], out(&first));
        let mut next = vec![0x00, 0x08, 0x07, 0x00];
        next.extend_from_slice(&data[53..114]);
        assert_eq!(writes[1], out(&next));
        let mut last = vec![0x00, 0x08, 0x07, 0x00];
        last.extend_from_slice(&data[358..]);
        assert_eq!(writes[6], out(&last));
        drop(dev);
        assert_eq!(
            t.take_writes(),
            vec![out(&[0x00, 0x08, 0x01, 0x03, 0x00, 0x01])]
        );
    }
}
