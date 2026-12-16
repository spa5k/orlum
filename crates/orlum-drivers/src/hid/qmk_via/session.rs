// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! VIA raw-HID session: command framing, reply matching, lighting channel probing and the
//! colour writes (openspec change add-broad-device-support, design D5). Pure protocol code
//! over `&mut dyn Transport`; builds on every OS.
//!
//! Protocol notes: docs/protocols/qmk-via.md

use std::time::{Duration, Instant};

use orlum_core::{Error, Result, Rgb};

use crate::transport::Transport;

/// VIA raw HID usage page.
pub(crate) const USAGE_PAGE: u16 = 0xFF60;
/// VIA raw HID usage.
pub(crate) const USAGE: u16 = 0x61;
/// Raw HID report payload length (the OS adds the leading report id `0`).
pub(crate) const REPORT_LEN: usize = 32;
/// How long one request waits for its echo.
pub(crate) const REPLY_TIMEOUT: Duration = Duration::from_millis(300);
/// Lowest protocol version with a known lighting command layout.
pub(crate) const MIN_VERSION: u16 = 9;
/// Newest protocol version whose layout has been checked (`VIA_PROTOCOL_VERSION` 0x000D).
pub(crate) const MAX_KNOWN_VERSION: u16 = 13;
/// Effect number of "solid colour" in both RGB matrix and RGBLIGHT (0 means "off").
pub(crate) const EFFECT_SOLID: u8 = 1;

/// VIA command ids (`via_command_id` in QMK `quantum/via.h`).
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "protocol table: the never-sent commands are checked by the tests"
    )
)]
pub(crate) mod cmd {
    pub(crate) const GET_PROTOCOL_VERSION: u8 = 0x01;
    pub(crate) const SET_KEYBOARD_VALUE: u8 = 0x03;
    pub(crate) const DYNAMIC_KEYMAP_SET_KEYCODE: u8 = 0x05;
    pub(crate) const DYNAMIC_KEYMAP_RESET: u8 = 0x06;
    /// `custom_set_value` (protocol 12+); `lighting_set_value` before the channel layout.
    pub(crate) const CUSTOM_SET_VALUE: u8 = 0x07;
    /// `custom_get_value` (protocol 12+); `lighting_get_value` before the channel layout.
    pub(crate) const CUSTOM_GET_VALUE: u8 = 0x08;
    /// `custom_save` / `lighting_save`: writes the lighting state to EEPROM. Never sent.
    pub(crate) const CUSTOM_SAVE: u8 = 0x09;
    pub(crate) const EEPROM_RESET: u8 = 0x0A;
    pub(crate) const BOOTLOADER_JUMP: u8 = 0x0B;
    pub(crate) const MACRO_SET_BUFFER: u8 = 0x0F;
    pub(crate) const MACRO_RESET: u8 = 0x10;
    pub(crate) const DYNAMIC_KEYMAP_SET_BUFFER: u8 = 0x13;
    pub(crate) const DYNAMIC_KEYMAP_SET_ENCODER: u8 = 0x15;
    /// First byte of the echo when the firmware did not handle a command.
    pub(crate) const UNHANDLED: u8 = 0xFF;
}

/// Commands this driver never sends (persistent writes, resets, bootloader).
#[cfg(test)]
pub(crate) const NEVER_SENT: [u8; 10] = [
    cmd::SET_KEYBOARD_VALUE,
    cmd::DYNAMIC_KEYMAP_SET_KEYCODE,
    cmd::DYNAMIC_KEYMAP_RESET,
    cmd::CUSTOM_SAVE,
    cmd::EEPROM_RESET,
    cmd::BOOTLOADER_JUMP,
    cmd::MACRO_SET_BUFFER,
    cmd::MACRO_RESET,
    cmd::DYNAMIC_KEYMAP_SET_BUFFER,
    cmd::DYNAMIC_KEYMAP_SET_ENCODER,
];

/// The only commands the driver sends.
const ALLOWED: [u8; 3] = [
    cmd::GET_PROTOCOL_VERSION,
    cmd::CUSTOM_SET_VALUE,
    cmd::CUSTOM_GET_VALUE,
];

/// Channel ids of the custom-value commands (`via_channel_id`).
const CHANNEL_RGBLIGHT: u8 = 2;
const CHANNEL_RGB_MATRIX: u8 = 3;

/// Which lighting subsystem the colour goes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Target {
    /// Protocol 12+: custom-value channel 3.
    RgbMatrix,
    /// Protocol 12+: custom-value channel 2.
    Rgblight,
    /// Protocol 9..11 before the channel layout: `lighting_*_value` with value ids
    /// `0x80..=0x83` (shared by RGBLIGHT and RGB matrix in core QMK).
    Legacy,
}

impl Target {
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::RgbMatrix => "rgb_matrix",
            Self::Rgblight => "rgblight",
            Self::Legacy => "legacy_lighting",
        }
    }

    const fn channel(self) -> Option<u8> {
        match self {
            Self::RgbMatrix => Some(CHANNEL_RGB_MATRIX),
            Self::Rgblight => Some(CHANNEL_RGBLIGHT),
            Self::Legacy => None,
        }
    }

    const fn value_id(self, value: Value) -> u8 {
        match (self, value) {
            (Self::Legacy, Value::Brightness) => 0x80,
            (Self::Legacy, Value::Effect) => 0x81,
            (Self::Legacy, Value::Color) => 0x83,
            (_, Value::Brightness) => 1,
            (_, Value::Effect) => 2,
            (_, Value::Color) => 4,
        }
    }

    /// Request header `[command, (channel,) value id]`.
    fn header(self, command: u8, value: Value) -> Vec<u8> {
        let mut h = vec![command];
        if let Some(ch) = self.channel() {
            h.push(ch);
        }
        h.push(self.value_id(value));
        h
    }
}

/// One lighting value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Value {
    Brightness,
    Effect,
    Color,
}

/// Effect, colour and brightness in QMK units (all 0..=255).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct LightState {
    pub effect: u8,
    pub hue: u8,
    pub sat: u8,
    pub val: u8,
}

/// Outcome of one request.
enum Reply {
    Handled(Vec<u8>),
    Unhandled,
    Timeout,
}

fn unsupported(message: impl Into<String>, hint: impl Into<String>) -> Error {
    Error::unsupported(message)
        .with_reason(orlum_core::reason::UNSUPPORTED)
        .with_hint(hint)
}

/// Strip the leading report id `0` when the backend leaves it in the input buffer.
fn payload(buf: &[u8]) -> &[u8] {
    if buf.len() == REPORT_LEN + 1 && buf[0] == 0 {
        &buf[1..]
    } else {
        buf
    }
}

/// Send `request` and wait for the echo whose first `header_len` bytes match (the first byte
/// may instead be [`cmd::UNHANDLED`]). Unrelated input reports are dropped.
fn exchange(t: &mut dyn Transport, request: &[u8], header_len: usize) -> Result<Reply> {
    let command = request.first().copied().unwrap_or(0);
    if !ALLOWED.contains(&command) || request.len() > REPORT_LEN || header_len > request.len() {
        return Err(Error::internal(format!(
            "qmk_via: refusing to send command 0x{command:02X}"
        )));
    }
    let mut out = [0u8; REPORT_LEN + 1];
    out[1..=request.len()].copy_from_slice(request);
    t.write(&out)?;

    let deadline = Instant::now() + REPLY_TIMEOUT;
    let mut buf = [0u8; REPORT_LEN + 1];
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Ok(Reply::Timeout);
        }
        let n = t.read_timeout(&mut buf, left)?;
        if n == 0 {
            return Ok(Reply::Timeout);
        }
        let data = payload(&buf[..n]);
        if data.len() < header_len.max(1) || data[1..header_len] != request[1..header_len] {
            continue;
        }
        if data[0] == command {
            return Ok(Reply::Handled(data.to_vec()));
        }
        if data[0] == cmd::UNHANDLED {
            return Ok(Reply::Unhandled);
        }
    }
}

fn timeout_error(what: &str) -> Error {
    Error::device_io(format!(
        "qmk_via: no reply to {what} within {} ms",
        REPLY_TIMEOUT.as_millis()
    ))
    .with_hint("the keyboard stopped answering VIA requests; replug it if this persists")
}

/// Read the VIA protocol version (command `0x01`).
pub(crate) fn protocol_version(t: &mut dyn Transport) -> Result<u16> {
    match exchange(t, &[cmd::GET_PROTOCOL_VERSION], 1)? {
        Reply::Handled(d) if d.len() >= 3 => Ok(u16::from_be_bytes([d[1], d[2]])),
        Reply::Handled(_) => Err(Error::device_io(
            "qmk_via: short reply to the protocol version request",
        )),
        Reply::Unhandled => Err(unsupported(
            "the keyboard does not answer the VIA protocol version request",
            "this raw HID interface does not speak VIA; nothing was changed",
        )),
        Reply::Timeout => Err(timeout_error("the VIA protocol version request")),
    }
}

/// Read one value; `None` when the firmware does not handle it.
fn get_value(t: &mut dyn Transport, target: Target, value: Value) -> Result<Option<[u8; 2]>> {
    let req = target.header(cmd::CUSTOM_GET_VALUE, value);
    let n = req.len();
    match exchange(t, &req, n)? {
        Reply::Handled(d) => Ok(Some([
            d.get(n).copied().unwrap_or(0),
            d.get(n + 1).copied().unwrap_or(0),
        ])),
        Reply::Unhandled => Ok(None),
        Reply::Timeout => Err(timeout_error("a VIA lighting value read")),
    }
}

/// An open VIA lighting session: what the keyboard had at open, and what it has now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Session {
    pub version: u16,
    pub target: Target,
    /// State read at open; [`Session::restore`] puts it back.
    pub found: LightState,
    /// State last written (or read).
    pub current: LightState,
}

impl Session {
    /// Read the protocol version, find the lighting subsystem and read its state. Sends only
    /// read requests.
    pub(crate) fn open(t: &mut dyn Transport) -> Result<Self> {
        let version = protocol_version(t)?;
        if version < MIN_VERSION {
            return Err(unsupported(
                format!("VIA protocol version {version} is not supported"),
                format!(
                    "this keyboard reports VIA protocol version {version}; Orlum knows versions {MIN_VERSION} and newer. Update the keyboard firmware to a current QMK release. Nothing was changed"
                ),
            ));
        }
        if version > MAX_KNOWN_VERSION {
            tracing::debug!(
                bus = "hid",
                driver = super::DRIVER,
                version,
                "VIA protocol newer than known; using the version {MAX_KNOWN_VERSION} layout"
            );
        }
        let (target, effect) = probe(t, version)?.ok_or_else(|| {
            unsupported(
                format!("VIA protocol {version} keyboard has no RGB matrix or RGBLIGHT lighting"),
                "the firmware answers neither the RGB matrix nor the RGBLIGHT lighting values (single-colour backlight and LED matrix keyboards are not supported); nothing was changed",
            )
        })?;
        let color = get_value(t, target, Value::Color)?;
        let brightness = get_value(t, target, Value::Brightness)?;
        let (Some([hue, sat]), Some([val, _])) = (color, brightness) else {
            return Err(unsupported(
                format!(
                    "VIA keyboard ({}) does not report its colour",
                    target.name()
                ),
                "the firmware answers the effect but not the colour or brightness value; nothing was changed",
            ));
        };
        let found = LightState {
            effect,
            hue,
            sat,
            val,
        };
        Ok(Self {
            version,
            target,
            found,
            current: found,
        })
    }

    /// Set one colour: effect "solid colour", then hue/saturation, then brightness, each
    /// only when it differs from what the keyboard has.
    pub(crate) fn apply(&mut self, t: &mut dyn Transport, color: Rgb) -> Result<()> {
        let (h, s, v) = rgb_to_qmk_hsv(color);
        let mut want = self.current;
        want.effect = EFFECT_SOLID;
        if v > 0 {
            // Hue is meaningless for greys and saturation for black: keep the old ones.
            if s > 0 {
                want.hue = h;
            }
            want.sat = s;
        }
        want.val = v;
        self.write_effect(t, want.effect)?;
        self.write_color(t, want.hue, want.sat)?;
        self.write_brightness(t, want.val)
    }

    /// Put back the colour, brightness and effect found at open (only what changed).
    pub(crate) fn restore(&mut self, t: &mut dyn Transport) -> Result<()> {
        let found = self.found;
        self.write_color(t, found.hue, found.sat)?;
        self.write_brightness(t, found.val)?;
        self.write_effect(t, found.effect)
    }

    fn write_effect(&mut self, t: &mut dyn Transport, effect: u8) -> Result<()> {
        if self.current.effect != effect {
            set_value(t, self.target, Value::Effect, &[effect])?;
            self.current.effect = effect;
        }
        Ok(())
    }

    fn write_color(&mut self, t: &mut dyn Transport, hue: u8, sat: u8) -> Result<()> {
        if (self.current.hue, self.current.sat) != (hue, sat) {
            set_value(t, self.target, Value::Color, &[hue, sat])?;
            self.current.hue = hue;
            self.current.sat = sat;
        }
        Ok(())
    }

    fn write_brightness(&mut self, t: &mut dyn Transport, val: u8) -> Result<()> {
        if self.current.val != val {
            set_value(t, self.target, Value::Brightness, &[val])?;
            self.current.val = val;
        }
        Ok(())
    }
}

/// Find the lighting subsystem; returns it with the current effect.
fn probe(t: &mut dyn Transport, version: u16) -> Result<Option<(Target, u8)>> {
    // Protocol 11 was released with both layouts (QMK changed the command layout in
    // November 2022 without bumping the version): a legacy value id is not a valid channel
    // in the new layout, so the legacy read is tried first and is unhandled on new firmware.
    if version <= 11 {
        if let Some([effect, _]) = get_value(t, Target::Legacy, Value::Effect)? {
            return Ok(Some((Target::Legacy, effect)));
        }
        if version < 11 {
            return Ok(None);
        }
    }
    for target in [Target::RgbMatrix, Target::Rgblight] {
        if let Some([effect, _]) = get_value(t, target, Value::Effect)? {
            return Ok(Some((target, effect)));
        }
    }
    Ok(None)
}

/// Write one value (`custom_set_value`, volatile `*_noeeprom` in the firmware) and wait for
/// the echo.
fn set_value(t: &mut dyn Transport, target: Target, value: Value, data: &[u8]) -> Result<()> {
    let mut req = target.header(cmd::CUSTOM_SET_VALUE, value);
    let n = req.len();
    req.extend_from_slice(data);
    match exchange(t, &req, n)? {
        Reply::Handled(_) => Ok(()),
        Reply::Unhandled => Err(Error::device_io(format!(
            "qmk_via: the keyboard rejected the {} {value:?} write",
            target.name()
        ))),
        Reply::Timeout => Err(timeout_error("a VIA lighting value write")),
    }
}

/// RGB to QMK HSV: hue 0..=255 for 0..360 degrees, saturation and value 0..=255.
pub(crate) fn rgb_to_qmk_hsv(c: Rgb) -> (u8, u8, u8) {
    let max = c.r.max(c.g).max(c.b);
    let min = c.r.min(c.g).min(c.b);
    if max == 0 {
        return (0, 0, 0);
    }
    let delta = max - min;
    let sat = (u32::from(delta) * 255 + u32::from(max) / 2) / u32::from(max);
    let sat = u8::try_from(sat).unwrap_or(u8::MAX);
    if delta == 0 {
        return (0, 0, max);
    }
    let (r, g, b, d) = (
        f32::from(c.r),
        f32::from(c.g),
        f32::from(c.b),
        f32::from(delta),
    );
    let sector = if max == c.r {
        ((g - b) / d).rem_euclid(6.0)
    } else if max == c.g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    // 6 sectors of 60 degrees; 360 degrees map onto 255 (QMK: green 85, blue 170).
    let hue = (sector * 255.0 / 6.0).round();
    let hue = if hue >= 255.0 { 0 } else { hue as u8 };
    (hue, sat, max)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::{RecordingTransport, TransportOp};

    fn report(bytes: &[u8]) -> Vec<u8> {
        let mut r = vec![0u8; REPORT_LEN];
        r[..bytes.len()].copy_from_slice(bytes);
        r
    }

    fn out(bytes: &[u8]) -> TransportOp {
        let mut r = vec![0u8; REPORT_LEN + 1];
        r[1..=bytes.len()].copy_from_slice(bytes);
        TransportOp::Write(r)
    }

    fn writes(t: &RecordingTransport) -> Vec<TransportOp> {
        t.ops()
            .iter()
            .filter(|op| matches!(op, TransportOp::Write(_)))
            .cloned()
            .collect()
    }

    /// Protocol 12 keyboard with RGB matrix: effect 5, hue 10, sat 200, brightness 128.
    fn open_v12() -> (Session, RecordingTransport) {
        let mut t = RecordingTransport::with_reads([
            report(&[0x01, 0x00, 0x0C]),
            report(&[0x08, 3, 2, 5]),
            report(&[0x08, 3, 4, 10, 200]),
            report(&[0x08, 3, 1, 128]),
        ]);
        let s = Session::open(&mut t).expect("open");
        (s, t)
    }

    #[test]
    fn open_protocol_12_rgb_matrix() {
        let (s, t) = open_v12();
        assert_eq!(s.version, 12);
        assert_eq!(s.target, Target::RgbMatrix);
        let found = LightState {
            effect: 5,
            hue: 10,
            sat: 200,
            val: 128,
        };
        assert_eq!(s.found, found);
        assert_eq!(
            writes(&t),
            vec![
                out(&[0x01]),
                out(&[0x08, 3, 2]),
                out(&[0x08, 3, 4]),
                out(&[0x08, 3, 1]),
            ]
        );
    }

    #[test]
    fn red_frame_then_unchanged_frame() {
        let (mut s, mut t) = open_v12();
        t.clear();
        t.push_read(report(&[0x07, 3, 2, 1]));
        t.push_read(report(&[0x07, 3, 4, 0, 255]));
        t.push_read(report(&[0x07, 3, 1, 255]));
        s.apply(&mut t, Rgb { r: 255, g: 0, b: 0 }).expect("red");
        assert_eq!(
            writes(&t),
            vec![
                out(&[0x07, 3, 2, 1]),
                out(&[0x07, 3, 4, 0, 255]),
                out(&[0x07, 3, 1, 255]),
            ]
        );
        t.clear();
        s.apply(&mut t, Rgb { r: 255, g: 0, b: 0 }).expect("again");
        assert!(t.ops().is_empty(), "unchanged frame sent {:?}", t.ops());
    }

    #[test]
    fn unrelated_reports_are_dropped() {
        let mut t = RecordingTransport::with_reads([
            report(&[0x42, 1, 2]),
            // 33-byte buffer with the report id left in.
            {
                let mut r = vec![0u8];
                r.extend(report(&[0x01, 0x00, 0x0D]));
                r
            },
        ]);
        assert_eq!(protocol_version(&mut t).expect("version"), 13);
    }

    #[test]
    fn rgblight_fallback_and_restore() {
        let mut t = RecordingTransport::with_reads([
            report(&[0x01, 0x00, 0x0C]),
            report(&[0xFF, 3, 2]),
            report(&[0x08, 2, 2, 7]),
            report(&[0x08, 2, 4, 1, 2]),
            report(&[0x08, 2, 1, 3]),
        ]);
        let mut s = Session::open(&mut t).expect("open");
        assert_eq!(s.target, Target::Rgblight);
        t.clear();
        for r in [
            &[0x07, 2, 2, 1][..],
            &[0x07, 2, 4, 85, 255],
            &[0x07, 2, 1, 255],
        ] {
            t.push_read(report(r));
        }
        s.apply(&mut t, Rgb { r: 0, g: 255, b: 0 }).expect("green");
        t.clear();
        for r in [&[0x07, 2, 4, 1, 2][..], &[0x07, 2, 1, 3], &[0x07, 2, 2, 7]] {
            t.push_read(report(r));
        }
        s.restore(&mut t).expect("restore");
        assert_eq!(
            writes(&t),
            vec![
                out(&[0x07, 2, 4, 1, 2]),
                out(&[0x07, 2, 1, 3]),
                out(&[0x07, 2, 2, 7]),
            ]
        );
    }

    #[test]
    fn legacy_protocol_9() {
        let mut t = RecordingTransport::with_reads([
            report(&[0x01, 0x00, 0x09]),
            report(&[0x08, 0x81, 4]),
            report(&[0x08, 0x83, 0, 0]),
            report(&[0x08, 0x80, 255]),
        ]);
        let mut s = Session::open(&mut t).expect("open");
        assert_eq!(s.target, Target::Legacy);
        t.clear();
        t.push_read(report(&[0x07, 0x81, 1]));
        t.push_read(report(&[0x07, 0x83, 170, 255]));
        s.apply(&mut t, Rgb { r: 0, g: 0, b: 255 }).expect("blue");
        assert_eq!(
            writes(&t),
            vec![out(&[0x07, 0x81, 1]), out(&[0x07, 0x83, 170, 255])]
        );
    }

    #[test]
    fn protocol_11_tries_legacy_then_channels() {
        let mut t = RecordingTransport::with_reads([
            report(&[0x01, 0x00, 0x0B]),
            report(&[0xFF, 0x81]),
            report(&[0x08, 3, 2, 1]),
            report(&[0x08, 3, 4, 0, 0]),
            report(&[0x08, 3, 1, 9]),
        ]);
        let s = Session::open(&mut t).expect("open");
        assert_eq!(s.target, Target::RgbMatrix);
        assert_eq!(writes(&t)[1], out(&[0x08, 0x81]));
    }

    #[test]
    fn old_protocol_is_unsupported() {
        let mut t = RecordingTransport::with_reads([report(&[0x01, 0x00, 0x08])]);
        let e = Session::open(&mut t).expect_err("old");
        assert_eq!(e.reason(), Some("unsupported"));
        assert!(e.hint().is_some_and(|h| h.contains("version 8")));
        assert_eq!(writes(&t), vec![out(&[0x01])]);
    }

    #[test]
    fn no_lighting_is_unsupported() {
        let mut t = RecordingTransport::with_reads([
            report(&[0x01, 0x00, 0x0C]),
            report(&[0xFF, 3, 2]),
            report(&[0xFF, 2, 2]),
        ]);
        let e = Session::open(&mut t).expect_err("no lighting");
        assert_eq!(e.reason(), Some("unsupported"));
    }

    #[test]
    fn never_sends_save_reset_or_bootloader() {
        assert_eq!(cmd::CUSTOM_SAVE, 0x09);
        assert_eq!(cmd::EEPROM_RESET, 0x0A);
        assert_eq!(cmd::BOOTLOADER_JUMP, 0x0B);
        let (mut s, mut t) = open_v12();
        for r in [
            &[0x07, 3, 2, 1][..],
            &[0x07, 3, 4, 0, 255],
            &[0x07, 3, 1, 255],
        ] {
            t.push_read(report(r));
        }
        s.apply(&mut t, Rgb { r: 255, g: 0, b: 0 }).expect("red");
        for r in [
            &[0x07, 3, 4, 10, 200][..],
            &[0x07, 3, 1, 128],
            &[0x07, 3, 2, 5],
        ] {
            t.push_read(report(r));
        }
        s.restore(&mut t).expect("restore");
        for op in writes(&t) {
            let TransportOp::Write(bytes) = op else {
                unreachable!()
            };
            assert_eq!(bytes.len(), REPORT_LEN + 1);
            assert_eq!(bytes[0], 0, "report id");
            assert!(ALLOWED.contains(&bytes[1]), "sent 0x{:02X}", bytes[1]);
            assert!(!NEVER_SENT.contains(&bytes[1]));
        }
        let mut t = RecordingTransport::new();
        assert!(exchange(&mut t, &[cmd::CUSTOM_SAVE], 1).is_err());
        assert!(t.ops().is_empty());
    }

    #[test]
    fn hsv_conversion() {
        let hsv = |r, g, b| rgb_to_qmk_hsv(Rgb { r, g, b });
        assert_eq!(hsv(255, 0, 0), (0, 255, 255));
        assert_eq!(hsv(0, 255, 0), (85, 255, 255));
        assert_eq!(hsv(0, 0, 255), (170, 255, 255));
        assert_eq!(hsv(0, 255, 255), (128, 255, 255));
        assert_eq!(hsv(0, 0, 0), (0, 0, 0));
        assert_eq!(hsv(128, 128, 128), (0, 0, 128));
        assert_eq!(hsv(255, 0, 1).0, 0);
    }
}
