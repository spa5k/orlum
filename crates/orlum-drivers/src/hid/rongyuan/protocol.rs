// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Rongyuan / YZW 64-byte HID feature-report protocol (experimental, unverified on hardware).
//!
//! Pure, portable framing and validation over `&mut dyn Transport`:
//! - `0x8F` identify query (Bit7 checksum; required before any other command)
//! - `0x07` LEDPARAM hardware-mode write (Bit8 checksum; shared opcode across generations)
//! - `0x82` battery status query on gen2 wireless-capable keyboards (Bit7 checksum; strict reply check)
//!
//! Every outgoing feature report passes through [`send_feature`], which enforces exact length,
//! report id `0x00`, and the three-opcode allow-list [`ALLOWED_OPCODES`]. No bootloader,
//! reset, flash-erase, magnetism-calibration, key-matrix, macro, or USERPIC opcode can leave
//! this driver.
//!
//! Protocol notes: `docs/protocols/rongyuan.md`.

use std::time::Duration;

use orlum_core::{Direction, Error, ModeInfo, ModeParams, ModeSettings, Result, Rgb};

use crate::hid::descriptor::{ReportDescriptor, ReportKind};
use crate::transport::Transport;

/// Vendor configuration collection usage page.
pub(crate) const USAGE_PAGE: u16 = 0xFFFF;
/// Vendor configuration collection usage.
pub(crate) const USAGE: u16 = 0x0002;
/// Feature report id on the wire (numbered reports are not used).
pub(crate) const REPORT_ID: u8 = 0x00;
/// Feature report payload size in bytes (excluding the leading report id byte).
pub(crate) const PAYLOAD_LEN: usize = 64;
/// Total feature report size on the wire (report id + 64-byte payload).
pub(crate) const WIRE_LEN: usize = 1 + PAYLOAD_LEN;

/// Delay between `send_feature_report` and `get_feature_report`.
pub(crate) const REPLY_DELAY: Duration = Duration::from_millis(10);
/// Maximum `get_feature_report` reads to skip stale buffered replies.
pub(crate) const REPLY_RETRIES: usize = 4;

/// Maximum brightness value in LEDPARAM (`0..=4`).
pub(crate) const MAX_BRIGHTNESS: u8 = 4;
/// Maximum UI speed value (`0..=4`, inverted on the wire).
pub(crate) const MAX_UI_SPEED: u8 = 4;
/// Wire speed inversion base for Yichip (`yc500`/`yc3121`) keyboards (`wire = 5 - ui`).
pub(crate) const MAX_SPEED_YC500: u8 = 5;
/// Wire speed inversion base for gen2 (`ry5088`/`pan1086`) keyboards (`wire = 4 - ui`).
pub(crate) const MAX_SPEED_GEN2: u8 = 4;

/// Default options low nibble: fixed RGB colour.
pub(crate) const FLAG_FIXED_DEFAULT: u8 = 0x07;
/// Default options low nibble: rainbow / dazzle colour cycle.
pub(crate) const FLAG_RAINBOW_DEFAULT: u8 = 0x08;

/// Allowed Rongyuan command opcodes.
pub(crate) mod cmd {
    /// Identify query (Bit7 checksum). Reply: `[0x8F, model_id u32 LE, ...]`.
    pub(crate) const IDENTIFY: u8 = 0x8F;
    /// Main-key lighting parameters write (Bit8 checksum).
    pub(crate) const SET_LEDPARAM: u8 = 0x07;
    /// Gen2 battery status query (Bit7 checksum). Reply: `[0x82, percent, state, low_power, ...]`.
    pub(crate) const GET_BATTERY: u8 = 0x82;
}

/// The only opcodes this driver may ever transmit.
pub(crate) const ALLOWED_OPCODES: [u8; 3] = [cmd::IDENTIFY, cmd::SET_LEDPARAM, cmd::GET_BATTERY];

/// Bit7 checksum: `0xFF - (sum(payload[0..7]) & 0xFF)`, stored at `payload[7]`.
pub(crate) fn bit7_checksum(payload: &[u8; PAYLOAD_LEN]) -> u8 {
    let sum: u32 = payload[..7].iter().map(|&b| u32::from(b)).sum();
    0xFFu8.wrapping_sub((sum & 0xFF) as u8)
}

/// Bit8 checksum (LEDPARAM): `0xFF - (sum(payload[0..8]) & 0xFF)`, stored at `payload[8]`.
pub(crate) fn bit8_checksum(payload: &[u8; PAYLOAD_LEN]) -> u8 {
    let sum: u32 = payload[..8].iter().map(|&b| u32::from(b)).sum();
    0xFFu8.wrapping_sub((sum & 0xFF) as u8)
}

/// Wrap a 64-byte payload in a 65-byte wire buffer prefixed with report id `0x00`.
fn to_wire(payload: &[u8; PAYLOAD_LEN]) -> [u8; WIRE_LEN] {
    let mut wire = [0u8; WIRE_LEN];
    wire[0] = REPORT_ID;
    wire[1..].copy_from_slice(payload);
    wire
}

/// Strip the leading report id `0x00` if the transport includes it in a `get_feature_report` reply.
fn strip_report_id(raw: &[u8]) -> &[u8] {
    if raw.first() == Some(&REPORT_ID) && raw.len() > 1 {
        &raw[1..]
    } else {
        raw
    }
}

/// Whether `desc` declares a 64-byte feature report with report id `0`.
pub(crate) fn has_feature_64(desc: &ReportDescriptor) -> bool {
    desc.reports_of(ReportKind::Feature)
        .any(|r| r.id == REPORT_ID && r.byte_len() == PAYLOAD_LEN)
}

/// Validate and send one 65-byte HID feature report.
///
/// This is the sole `send_feature_report` call site in the driver. Any report whose length is
/// not [`WIRE_LEN`], whose report id is not `0x00`, or whose opcode byte (`report[1]`) is not
/// in [`ALLOWED_OPCODES`] is rejected with an internal error before touching `t`.
pub(crate) fn send_feature(t: &mut dyn Transport, report: &[u8]) -> Result<()> {
    if report.len() != WIRE_LEN || report[0] != REPORT_ID {
        return Err(Error::internal(format!(
            "rongyuan_keyboard: refusing to send malformed feature report (len {}, id {:?})",
            report.len(),
            report.first()
        )));
    }
    let opcode = report[1];
    if !ALLOWED_OPCODES.contains(&opcode) {
        return Err(Error::internal(format!(
            "rongyuan_keyboard: refusing to send disallowed opcode 0x{opcode:02X}"
        )));
    }
    t.send_feature_report(report)
}

/// Build the 65-byte wire frame for the `0x8F` identify query (Bit7 checksum).
pub(crate) fn identify_request() -> [u8; WIRE_LEN] {
    let mut payload = [0u8; PAYLOAD_LEN];
    payload[0] = cmd::IDENTIFY;
    payload[7] = bit7_checksum(&payload);
    to_wire(&payload)
}

/// Parse a `get_feature_report` reply to `0x8F` into a non-zero, non-`u32::MAX` model id.
///
/// Rejects replies that do not echo `0x8F` in payload byte 0, verbatim echoes of the request,
/// `0xFFFFFFFF`, and the known `[0x8F, 0x00, 0x00, 0xFF, 0x00, 0x00, 0x00, 0x70, 0...]` refusal
/// pattern observed on non-Rongyuan hardware.
pub(crate) fn parse_identify_reply(raw: &[u8]) -> Option<u32> {
    let data = strip_report_id(raw);
    if data.len() < 5 || data[0] != cmd::IDENTIFY {
        return None;
    }
    // Reject the known refusal echo (request with byte 3 set to 0xFF and byte 7 still 0x70).
    if data.len() >= 8
        && data[1] == 0x00
        && data[2] == 0x00
        && data[3] == 0xFF
        && data[4] == 0x00
        && data[5] == 0x00
        && data[6] == 0x00
        && data[7] == 0x70
        && data[8..].iter().all(|&b| b == 0)
    {
        return None;
    }
    let model_id = u32::from_le_bytes([data[1], data[2], data[3], data[4]]);
    if model_id == 0 || model_id == u32::MAX {
        return None;
    }
    Some(model_id)
}

/// Run the `0x8F` identify handshake: send one feature report, then poll up to
/// [`REPLY_RETRIES`] feature reads (separated by `delay`) for an echoed `0x8F` reply.
///
/// Fails with `unsupported` (`reason: "identify_failed"`) on any error or missing echo,
/// having sent nothing beyond the single `0x8F` query.
pub(crate) fn identify(t: &mut dyn Transport, delay: Duration) -> Result<u32> {
    let req = identify_request();
    if let Err(err) = send_feature(t, &req) {
        return Err(identify_failed(format!(
            "could not send 0x8F identify request: {}",
            err.message()
        )));
    }
    for _ in 0..REPLY_RETRIES {
        if !delay.is_zero() {
            std::thread::sleep(delay);
        }
        let mut buf = [0u8; WIRE_LEN];
        buf[0] = REPORT_ID;
        match t.get_feature_report(&mut buf) {
            Ok(n) if n > 0 => {
                if let Some(model_id) = parse_identify_reply(&buf[..n]) {
                    return Ok(model_id);
                }
            }
            Ok(_) => {}
            Err(err) => {
                return Err(identify_failed(format!(
                    "could not read 0x8F identify reply: {}",
                    err.message()
                )));
            }
        }
    }
    Err(identify_failed(
        "device did not echo a valid 0x8F identify reply",
    ))
}

fn identify_failed(detail: impl Into<String>) -> Error {
    Error::unsupported(format!("Rongyuan identify failed: {}", detail.into()))
        .with_reason(orlum_core::reason::IDENTIFY_FAILED)
        .with_hint(
            "the keyboard did not answer the Rongyuan 0x8F identify query; nothing else was sent",
        )
}

/// Colour argument rule for one hardware mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ColorSupport {
    /// Mode takes no colour (Off or fixed rainbow-only Spectrum).
    None,
    /// Mode requires one RGB colour (Static).
    Required,
    /// Mode takes 1 colour for fixed-colour mode, or 0 colours for rainbow/dazzle mode.
    Optional,
}

/// Static definition of one LEDPARAM hardware mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ModeDef {
    pub name: &'static str,
    pub wire_id: u8,
    pub has_speed: bool,
    pub has_brightness: bool,
    pub colors: ColorSupport,
    pub wave_directions: bool,
}

impl ModeDef {
    /// Convert this mode definition into an Orlum [`ModeInfo`].
    pub(crate) fn to_mode_info(self) -> ModeInfo {
        let params = ModeParams {
            speed: self.has_speed.then_some(0..=u32::from(MAX_UI_SPEED)),
            brightness: self.has_brightness.then_some(0..=u32::from(MAX_BRIGHTNESS)),
            colors: match self.colors {
                ColorSupport::None => 0..=0,
                ColorSupport::Required => 1..=1,
                ColorSupport::Optional => 0..=1,
            },
            directions: if self.wave_directions {
                vec![
                    Direction::Right,
                    Direction::Left,
                    Direction::Down,
                    Direction::Up,
                ]
            } else {
                Vec::new()
            },
        };
        ModeInfo::new(self.name, params)
    }
}

/// Supported LEDPARAM (`0x07`) hardware modes.
///
/// Wire mode `0x0D` (13) is User Picture (per-key stored custom profile) in the Rongyuan
/// firmware and is deliberately excluded; modes `0x0E` (Laser), `0x0F` (Circle Wave), and
/// `0x10` (Dazzle) follow it. Music-reactive and host-streamed modes are also excluded.
pub(crate) const MODES: &[ModeDef] = &[
    ModeDef {
        name: "Off",
        wire_id: 0x00,
        has_speed: false,
        has_brightness: false,
        colors: ColorSupport::None,
        wave_directions: false,
    },
    ModeDef {
        name: "Static",
        wire_id: 0x01,
        has_speed: false,
        has_brightness: true,
        colors: ColorSupport::Required,
        wave_directions: false,
    },
    ModeDef {
        name: "Breathing",
        wire_id: 0x02,
        has_speed: true,
        has_brightness: true,
        colors: ColorSupport::Optional,
        wave_directions: false,
    },
    ModeDef {
        name: "Spectrum",
        wire_id: 0x03,
        has_speed: true,
        has_brightness: true,
        colors: ColorSupport::None,
        wave_directions: false,
    },
    ModeDef {
        name: "Wave",
        wire_id: 0x04,
        has_speed: true,
        has_brightness: true,
        colors: ColorSupport::Optional,
        wave_directions: true,
    },
    ModeDef {
        name: "Ripple",
        wire_id: 0x05,
        has_speed: true,
        has_brightness: true,
        colors: ColorSupport::Optional,
        wave_directions: false,
    },
    ModeDef {
        name: "Raindrop",
        wire_id: 0x06,
        has_speed: true,
        has_brightness: true,
        colors: ColorSupport::Optional,
        wave_directions: false,
    },
    ModeDef {
        name: "Snake",
        wire_id: 0x07,
        has_speed: true,
        has_brightness: true,
        colors: ColorSupport::Optional,
        wave_directions: false,
    },
    ModeDef {
        name: "Reactive",
        wire_id: 0x08,
        has_speed: true,
        has_brightness: true,
        colors: ColorSupport::Optional,
        wave_directions: false,
    },
    ModeDef {
        name: "Converge",
        wire_id: 0x09,
        has_speed: true,
        has_brightness: true,
        colors: ColorSupport::Optional,
        wave_directions: false,
    },
    ModeDef {
        name: "Sine Wave",
        wire_id: 0x0A,
        has_speed: true,
        has_brightness: true,
        colors: ColorSupport::Optional,
        wave_directions: false,
    },
    ModeDef {
        name: "Kaleidoscope",
        wire_id: 0x0B,
        has_speed: true,
        has_brightness: true,
        colors: ColorSupport::Optional,
        wave_directions: false,
    },
    ModeDef {
        name: "Line Wave",
        wire_id: 0x0C,
        has_speed: true,
        has_brightness: true,
        colors: ColorSupport::Optional,
        wave_directions: false,
    },
    ModeDef {
        name: "Laser",
        wire_id: 0x0E,
        has_speed: true,
        has_brightness: true,
        colors: ColorSupport::Optional,
        wave_directions: false,
    },
    ModeDef {
        name: "Circle Wave",
        wire_id: 0x0F,
        has_speed: true,
        has_brightness: true,
        colors: ColorSupport::Optional,
        wave_directions: false,
    },
    ModeDef {
        name: "Dazzle",
        wire_id: 0x10,
        has_speed: true,
        has_brightness: true,
        colors: ColorSupport::Optional,
        wave_directions: false,
    },
];

/// Build the [`ModeInfo`] table advertised on [`orlum_core::DeviceInfo`].
pub(crate) fn mode_infos() -> Vec<ModeInfo> {
    MODES.iter().copied().map(ModeDef::to_mode_info).collect()
}

/// Per-device wire encoding parameters for LEDPARAM (`0x07`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LedConfig {
    /// Speed inversion base (`5` for yc500/yc3121, `4` for gen2).
    pub max_speed: u8,
    /// When `false` (default): `0x07` = fixed colour, `0x08` = rainbow.
    /// When `true` (configured via `[rongyuan] swap_color_flag`): `0x08` = fixed, `0x07` = rainbow.
    pub swap_color_flag: bool,
}

/// High nibble of the LEDPARAM options byte for Wave directions.
fn wave_direction_nibble(direction: Option<Direction>) -> u8 {
    match direction {
        None | Some(Direction::Right) => 0x00,
        Some(Direction::Left) => 0x10,
        Some(Direction::Down) => 0x20,
        Some(Direction::Up) => 0x30,
        Some(_) => 0x00,
    }
}

/// Encode one 65-byte LEDPARAM (`0x07`) feature report (Bit8 checksum).
///
/// Layout (payload indices `0..=8`, shifted by `+1` on the wire after report id `0x00`):
/// `[0x07, mode, max_speed - speed, brightness, (dir << 4) | color_flag, R, G, B, ck8]`.
pub(crate) fn encode_ledparam(
    mode: &ModeDef,
    settings: &ModeSettings,
    cfg: LedConfig,
) -> [u8; WIRE_LEN] {
    let ui_speed = if mode.has_speed {
        settings.speed.unwrap_or(0).min(u32::from(MAX_UI_SPEED)) as u8
    } else {
        0
    };
    let wire_speed = cfg.max_speed.saturating_sub(ui_speed);

    let brightness = if mode.has_brightness {
        settings
            .brightness
            .unwrap_or_else(|| u32::from(MAX_BRIGHTNESS))
            .min(u32::from(MAX_BRIGHTNESS)) as u8
    } else {
        0
    };

    let (fixed_flag, rainbow_flag) = if cfg.swap_color_flag {
        (FLAG_RAINBOW_DEFAULT, FLAG_FIXED_DEFAULT)
    } else {
        (FLAG_FIXED_DEFAULT, FLAG_RAINBOW_DEFAULT)
    };

    let (color_flag, rgb) = match mode.colors {
        ColorSupport::None if mode.wire_id == 0x00 => (fixed_flag, Rgb::BLACK),
        ColorSupport::None => (rainbow_flag, Rgb::BLACK),
        ColorSupport::Required | ColorSupport::Optional => match settings.colors.first().copied() {
            Some(c) => (fixed_flag, c),
            None => (rainbow_flag, Rgb::BLACK),
        },
    };

    let dir_nibble = if mode.wave_directions {
        wave_direction_nibble(settings.direction)
    } else {
        0x00
    };

    let mut payload = [0u8; PAYLOAD_LEN];
    payload[0] = cmd::SET_LEDPARAM;
    payload[1] = mode.wire_id;
    payload[2] = wire_speed;
    payload[3] = brightness;
    payload[4] = dir_nibble | color_flag;
    payload[5..8].copy_from_slice(&rgb.to_array());
    payload[8] = bit8_checksum(&payload);
    to_wire(&payload)
}

/// Encode and transmit one LEDPARAM (`0x07`) feature report.
pub(crate) fn send_ledparam(
    t: &mut dyn Transport,
    mode: &ModeDef,
    settings: &ModeSettings,
    cfg: LedConfig,
) -> Result<()> {
    let frame = encode_ledparam(mode, settings, cfg);
    send_feature(t, &frame)
}

/// Validated battery status from a gen2 `0x82` reply.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct BatteryReading {
    /// Charge level in `0..=100`.
    pub percent: u8,
    /// `true` when state is `1` (charging), `false` for `0` (discharging) or `2` (full).
    pub charging: bool,
}

/// Build the 65-byte wire frame for the gen2 `0x82` battery query (Bit7 checksum).
pub(crate) fn battery_request() -> [u8; WIRE_LEN] {
    let mut payload = [0u8; PAYLOAD_LEN];
    payload[0] = cmd::GET_BATTERY;
    payload[7] = bit7_checksum(&payload);
    to_wire(&payload)
}

/// Strictly validate a `0x82` battery reply: echoed opcode `0x82`, percent `0..=100`, state in
/// `{0 = discharging, 1 = charging, 2 = full}`, and not a verbatim echo of the request frame.
pub(crate) fn parse_battery_reply(raw: &[u8]) -> Option<BatteryReading> {
    let data = strip_report_id(raw);
    if data.len() < 4 || data[0] != cmd::GET_BATTERY {
        return None;
    }
    // Reject verbatim echo of the Bit7 request `[0x82, 0, 0, 0, 0, 0, 0, 0x7D, 0...]`.
    if data.len() >= 8
        && data[1..7].iter().all(|&b| b == 0)
        && data[7] == 0x7D
        && data[8..].iter().all(|&b| b == 0)
    {
        return None;
    }
    let percent = data[1];
    let state = data[2];
    if percent > 100 || state > 2 {
        return None;
    }
    Some(BatteryReading {
        percent,
        charging: state == 1,
    })
}

/// Query gen2 battery status (`0x82`). Returns `Ok(None)` when the reply is missing or fails
/// strict validation (the engine reports the properties as `unavailable`).
pub(crate) fn read_battery(
    t: &mut dyn Transport,
    delay: Duration,
) -> Result<Option<BatteryReading>> {
    let req = battery_request();
    send_feature(t, &req)?;
    for _ in 0..REPLY_RETRIES {
        if !delay.is_zero() {
            std::thread::sleep(delay);
        }
        let mut buf = [0u8; WIRE_LEN];
        buf[0] = REPORT_ID;
        match t.get_feature_report(&mut buf) {
            Ok(n) if n > 0 => {
                if let Some(reading) = parse_battery_reply(&buf[..n]) {
                    return Ok(Some(reading));
                }
            }
            Ok(_) | Err(_) => return Ok(None),
        }
    }
    Ok(None)
}
