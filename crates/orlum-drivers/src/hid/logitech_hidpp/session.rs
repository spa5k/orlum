// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! HID++ 2.0 session over the long-report collection: framing, reply matching, device
//! index probing, feature lookup, colour LED zones and battery (openspec change
//! add-broad-device-support, design D6). Pure protocol code over `&mut dyn Transport`;
//! builds on every OS.
//!
//! Protocol notes: docs/protocols/logitech.md

use std::time::{Duration, Instant};

use orlum_core::{Error, Result, Rgb};

use super::settings::feature::ADC_MEASUREMENT;
use crate::transport::Transport;

/// HID++ long report id.
pub(crate) const REPORT_LONG: u8 = 0x11;
/// HID++ short report id (only ever read, for error replies).
pub(crate) const REPORT_SHORT: u8 = 0x10;
/// Long report length including the report id.
pub(crate) const LONG_LEN: usize = 20;
/// Parameter bytes of a long report.
pub(crate) const PARAMS_LEN: usize = 16;
/// Software id nibble carried in every request (replies echo it).
pub(crate) const SW_ID: u8 = 0x0A;
/// How long one request waits for its reply. Wireless devices that wake up take a while.
pub(crate) const REPLY_TIMEOUT: Duration = Duration::from_secs(1);
/// How long a device index has to answer the first ping. Shorter: an empty receiver slot
/// never answers on this collection.
const PING_TIMEOUT: Duration = Duration::from_millis(500);
/// Device index of a wired or Bluetooth-direct device.
pub(crate) const INDEX_DIRECT: u8 = 0xFF;
/// Device index of the first device paired to a receiver.
pub(crate) const INDEX_RECEIVER_FIRST: u8 = 0x01;
/// Device index of the last slot of a receiver.
const INDEX_RECEIVER_LAST: u8 = 0x06;

/// Sub id of a HID++ 2.0 error reply.
const ERROR_20: u8 = 0xFF;
/// Sub id of a HID++ 1.0 error reply.
const ERROR_10: u8 = 0x8F;

/// HID++ 2.0 feature ids.
pub(crate) mod feature {
    #[expect(
        dead_code,
        reason = "protocol table: the root feature is always at index 0"
    )]
    pub(crate) const ROOT: u16 = 0x0000;
    pub(crate) const DEVICE_NAME: u16 = 0x0005;
    pub(crate) const BATTERY_LEVEL_STATUS: u16 = 0x1000;
    pub(crate) const BATTERY_VOLTAGE: u16 = 0x1001;
    pub(crate) const UNIFIED_BATTERY: u16 = 0x1004;
    pub(crate) const COLOR_LED_EFFECTS: u16 = 0x8070;
    pub(crate) const RGB_EFFECTS: u16 = 0x8071;
    pub(crate) const PER_KEY_LIGHTING: u16 = 0x8080;
}

/// Effect id of "fixed colour" in the 0x8070 / 0x8071 effect lists.
pub(crate) const EFFECT_FIXED: u16 = 0x0001;
/// Fixed-colour parameter byte after R, G, B: "no ramp" (change at once).
const FIXED_NO_RAMP: u8 = 0x02;
/// Persistence byte of 0x8070 set-effect requests: 0 = RAM only (volatile).
const VOLATILE: u8 = 0x00;
/// Persistence byte of 0x8071 set-effect requests. With 0 the device answers but may keep its
/// old colour; other software sends 1 for every colour (docs/protocols/logitech.md).
const APPLY: u8 = 0x01;

/// Outcome of one request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Reply {
    /// The 16 parameter bytes of the matching reply.
    Ok([u8; PARAMS_LEN]),
    /// HID++ 2.0 error code.
    Error20(u8),
    /// HID++ 1.0 error code (receivers, HID++ 1.0 devices).
    Error10(u8),
    Timeout,
}

/// Name of a HID++ 2.0 error code.
pub(crate) fn error20_name(code: u8) -> &'static str {
    match code {
        0x01 => "unknown",
        0x02 => "invalid argument",
        0x03 => "out of range",
        0x04 => "hardware error",
        0x05 => "internal error",
        0x06 => "invalid feature index",
        0x07 => "invalid function",
        0x08 => "busy",
        0x09 => "unsupported",
        _ => "undocumented",
    }
}

/// Name of a HID++ 1.0 error code.
pub(crate) fn error10_name(code: u8) -> &'static str {
    match code {
        0x01 => "invalid sub id",
        0x02 => "invalid address",
        0x03 => "invalid value",
        0x04 => "connect failed",
        0x07 => "busy",
        0x08 => "unknown device",
        0x09 => "resource error",
        0x0A => "request unavailable",
        _ => "undocumented",
    }
}

/// The long request bytes for `function` of the feature at `feature_index`.
pub(crate) fn encode(device: u8, feature_index: u8, function: u8, params: &[u8]) -> [u8; LONG_LEN] {
    let mut out = [0u8; LONG_LEN];
    out[0] = REPORT_LONG;
    out[1] = device;
    out[2] = feature_index;
    out[3] = (function << 4) | SW_ID;
    let n = params.len().min(PARAMS_LEN);
    out[4..4 + n].copy_from_slice(&params[..n]);
    out
}

/// Classify one input report against the request header; `None` when unrelated.
fn classify(report: &[u8], device: u8, feature_index: u8, fn_sw: u8) -> Option<Reply> {
    if report.len() < 7 || !matches!(report[0], REPORT_LONG | REPORT_SHORT) {
        return None;
    }
    // Some Bluetooth devices answer requests to 0xFF with index 0.
    let from = report[1];
    if from != device && (from, device) != (0, INDEX_DIRECT) {
        return None;
    }
    if report[2] == feature_index && report[3] == fn_sw {
        let mut params = [0u8; PARAMS_LEN];
        let body = &report[4..report.len().min(LONG_LEN)];
        params[..body.len()].copy_from_slice(body);
        return Some(Reply::Ok(params));
    }
    if report[3] == feature_index && report[4] == fn_sw {
        match report[2] {
            ERROR_20 => return Some(Reply::Error20(report[5])),
            ERROR_10 => return Some(Reply::Error10(report[5])),
            _ => {}
        }
    }
    None
}

/// Send one long request and wait up to [`REPLY_TIMEOUT`] for the reply with the same device
/// index, feature index and function / software id, dropping unrelated reports. `Err` only
/// for transport failures.
pub(crate) fn request(
    t: &mut dyn Transport,
    device: u8,
    feature_index: u8,
    function: u8,
    params: &[u8],
) -> Result<Reply> {
    request_within(t, REPLY_TIMEOUT, device, feature_index, function, params)
}

fn request_within(
    t: &mut dyn Transport,
    timeout: Duration,
    device: u8,
    feature_index: u8,
    function: u8,
    params: &[u8],
) -> Result<Reply> {
    let out = encode(device, feature_index, function, params);
    t.write(&out)?;
    let deadline = Instant::now() + timeout;
    let mut buf = [0u8; 64];
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Ok(Reply::Timeout);
        }
        let n = t.read_timeout(&mut buf, left)?;
        if n == 0 {
            return Ok(Reply::Timeout);
        }
        if let Some(reply) = classify(&buf[..n], device, feature_index, out[3]) {
            return Ok(reply);
        }
    }
}

/// [`request`] with HID++ errors and timeouts mapped to `device_io` errors.
pub(crate) fn call(
    t: &mut dyn Transport,
    device: u8,
    feature_index: u8,
    function: u8,
    params: &[u8],
) -> Result<[u8; PARAMS_LEN]> {
    match request(t, device, feature_index, function, params)? {
        Reply::Ok(p) => Ok(p),
        Reply::Error20(code) => Err(Error::device_io(format!(
            "HID++ error 0x{code:02X} ({}) from feature index 0x{feature_index:02X} function {function}",
            error20_name(code)
        ))),
        Reply::Error10(code) => Err(Error::device_io(format!(
            "HID++ 1.0 error 0x{code:02X} ({}) from feature index 0x{feature_index:02X} function {function}",
            error10_name(code)
        ))),
        Reply::Timeout => Err(Error::device_io(format!(
            "no HID++ reply from feature index 0x{feature_index:02X} function {function} within {} ms",
            REPLY_TIMEOUT.as_millis()
        ))),
    }
}

/// Receivers that several devices can be paired to (Unifying, Nano and Bolt). The others,
/// Lightspeed among them, have one device in slot 1.
const MULTI_DEVICE_RECEIVERS: [u16; 4] = [0xC52B, 0xC532, 0xC534, 0xC548];

/// Device indices to try for the USB product `pid`: the device itself, then receiver slots.
pub(crate) fn device_indices(pid: u16) -> impl Iterator<Item = u8> {
    let last = if MULTI_DEVICE_RECEIVERS.contains(&pid) {
        INDEX_RECEIVER_LAST
    } else {
        INDEX_RECEIVER_FIRST
    };
    std::iter::once(INDEX_DIRECT).chain(INDEX_RECEIVER_FIRST..=last)
}

/// Find the device index that answers the Root ping (getProtocolVersion), the first of
/// `indices`. No HID++ 2.0 answer from any is the `offline` error (a receiver with its
/// device off, asleep or not paired), so the device is retried later.
pub(crate) fn find_device_index(
    t: &mut dyn Transport,
    indices: impl Iterator<Item = u8>,
) -> Result<u8> {
    const PING: u8 = 0x5A;
    for index in indices {
        match request_within(t, PING_TIMEOUT, index, 0x00, 1, &[0, 0, PING])? {
            Reply::Ok(p) if p[0] >= 2 => return Ok(index),
            reply => tracing::debug!(
                bus = "hid",
                driver = super::DRIVER,
                index,
                ?reply,
                "no HID++ 2.0 answer at this device index"
            ),
        }
    }
    Err(
        Error::device_io("no HID++ 2.0 device answered")
            .with_reason(orlum_core::reason::OFFLINE)
            .with_hint(
                "if this is a receiver, its paired device is off, asleep or out of range; Orlum tries again later",
            ),
    )
}

/// Root `getFeature`: the feature's index, `None` when the device does not have it.
pub(crate) fn feature_index(t: &mut dyn Transport, device: u8, id: u16) -> Result<Option<u8>> {
    let p = call(t, device, 0x00, 0, &id.to_be_bytes())?;
    Ok((p[0] != 0).then_some(p[0]))
}

/// Indices of the features this driver uses (0 = absent).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Features {
    pub device_name: u8,
    pub battery_level: u8,
    pub battery_voltage: u8,
    pub unified_battery: u8,
    pub adc: u8,
    pub color_led: u8,
    pub rgb_effects: u8,
    pub per_key: u8,
}

impl Features {
    /// Look up every feature through the Root feature.
    pub(crate) fn lookup(t: &mut dyn Transport, device: u8) -> Result<Self> {
        let mut get = |id| feature_index(t, device, id).map(Option::unwrap_or_default);
        Ok(Self {
            device_name: get(feature::DEVICE_NAME)?,
            battery_level: get(feature::BATTERY_LEVEL_STATUS)?,
            battery_voltage: get(feature::BATTERY_VOLTAGE)?,
            unified_battery: get(feature::UNIFIED_BATTERY)?,
            adc: get(ADC_MEASUREMENT)?,
            color_led: get(feature::COLOR_LED_EFFECTS)?,
            rgb_effects: get(feature::RGB_EFFECTS)?,
            per_key: get(feature::PER_KEY_LIGHTING)?,
        })
    }
}

/// Which colour feature drives the zones.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LightingFeature {
    /// 0x8070 Color LED Effects: setZoneEffect (function 3).
    ColorLed,
    /// 0x8071 RGB Effects: setRgbClusterEffect (function 1).
    RgbEffects,
}

/// One colour zone (0x8070 zone or 0x8071 cluster).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LedZone {
    pub index: u8,
    /// Location code from the zone info (1 primary, 2 logo, ...).
    pub location: u16,
    /// Index of the "fixed colour" effect in this zone's effect list.
    pub fixed_effect: u8,
}

/// The colour LED zones of a device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Lighting {
    pub feature: LightingFeature,
    pub feature_index: u8,
    pub zones: Vec<LedZone>,
    /// Software has to take over the lights before its colours show.
    pub needs_claim: bool,
}

impl Lighting {
    /// Read the zones and their "fixed colour" effect index. 0x8070 is used when present,
    /// else 0x8071. Zones without a fixed-colour effect are left out.
    pub(crate) fn discover(t: &mut dyn Transport, device: u8, f: Features) -> Result<Option<Self>> {
        if f.color_led != 0 {
            let mut lighting = discover_8070(t, device, f.color_led)?;
            // Keyboards with per-key lights (0x8080) take zone colours as they are, and a
            // claim alone would stop their keys.
            lighting.needs_claim = f.per_key == 0;
            return Ok(Some(lighting));
        }
        if f.rgb_effects != 0 {
            return discover_8071(t, device, f.rgb_effects).map(Some);
        }
        Ok(None)
    }

    /// Take over the lights (`true`) or give them back to the device (`false`). Volatile.
    pub(crate) fn claim(&self, t: &mut dyn Transport, device: u8, on: bool) -> Result<()> {
        let flag = u8::from(on);
        match self.feature {
            LightingFeature::ColorLed => {
                call(t, device, self.feature_index, 8, &[flag, flag]).map(drop)
            }
            // [set, who renders (3 = software), flags: effects and stored settings].
            LightingFeature::RgbEffects => {
                let params = if on { [1, 3, 5] } else { [1, 0, 0] };
                call(t, device, self.feature_index, 5, &params).map(drop)
            }
        }
    }

    /// Set zone `zone` (position in [`Lighting::zones`]) to a fixed colour, volatile.
    pub(crate) fn set_color(
        &self,
        t: &mut dyn Transport,
        device: u8,
        zone: usize,
        c: Rgb,
    ) -> Result<()> {
        let z = self
            .zones
            .get(zone)
            .ok_or_else(|| Error::internal(format!("HID++ zone {zone} out of range")))?;
        let function = match self.feature {
            LightingFeature::ColorLed => 3,
            LightingFeature::RgbEffects => 1,
        };
        call(
            t,
            device,
            self.feature_index,
            function,
            &set_effect_params(self.feature, z, c),
        )
        .map(drop)
    }
}

/// `[zone, effect index, R, G, B, no-ramp, 0 x6, persistence]`.
pub(crate) fn set_effect_params(feature: LightingFeature, z: &LedZone, c: Rgb) -> [u8; 13] {
    let mut p = [0u8; 13];
    p[0] = z.index;
    p[1] = z.fixed_effect;
    p[2..5].copy_from_slice(&c.to_array());
    p[5] = FIXED_NO_RAMP;
    p[12] = match feature {
        LightingFeature::ColorLed => VOLATILE,
        LightingFeature::RgbEffects => APPLY,
    };
    p
}

fn discover_8070(t: &mut dyn Transport, device: u8, index: u8) -> Result<Lighting> {
    let info = call(t, device, index, 0, &[])?;
    let mut zones = Vec::new();
    for zone in 0..info[0] {
        let zi = call(t, device, index, 1, &[zone])?;
        let location = u16::from_be_bytes([zi[1], zi[2]]);
        let count = zi[3];
        let mut fixed = None;
        for effect in 0..count {
            let ei = call(t, device, index, 2, &[zone, effect])?;
            if u16::from_be_bytes([ei[2], ei[3]]) == EFFECT_FIXED {
                fixed = Some(effect);
                break;
            }
        }
        if let Some(fixed_effect) = fixed {
            zones.push(LedZone {
                index: zone,
                location,
                fixed_effect,
            });
        }
    }
    Ok(Lighting {
        feature: LightingFeature::ColorLed,
        feature_index: index,
        zones,
        needs_claim: true,
    })
}

fn discover_8071(t: &mut dyn Transport, device: u8, index: u8) -> Result<Lighting> {
    const ALL: u8 = 0xFF;
    let info = call(t, device, index, 0, &[ALL, ALL, 0])?;
    let mut zones = Vec::new();
    for cluster in 0..info[2] {
        let ci = call(t, device, index, 0, &[cluster, ALL, 0])?;
        let location = u16::from_be_bytes([ci[2], ci[3]]);
        let count = ci[4];
        let mut fixed = None;
        for effect in 0..count {
            let ei = call(t, device, index, 0, &[cluster, effect, 0])?;
            if u16::from_be_bytes([ei[2], ei[3]]) == EFFECT_FIXED {
                fixed = Some(effect);
                break;
            }
        }
        if let Some(fixed_effect) = fixed {
            zones.push(LedZone {
                index: cluster,
                location,
                fixed_effect,
            });
        }
    }
    Ok(Lighting {
        feature: LightingFeature::RgbEffects,
        feature_index: index,
        zones,
        needs_claim: true,
    })
}

/// Display name of a zone location code.
pub(crate) fn location_name(location: u16) -> Option<String> {
    Some(match location {
        1 => "Primary".to_owned(),
        2 => "Logo".to_owned(),
        3 => "Left".to_owned(),
        4 => "Right".to_owned(),
        5 => "Combined".to_owned(),
        6..=11 => format!("Primary {}", location - 5),
        _ => return None,
    })
}

/// Which battery feature answers, if any.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Battery {
    /// 0x1004; `soc` when the device reports a state of charge in percent.
    Unified { index: u8, soc: bool },
    /// 0x1000.
    LevelStatus { index: u8 },
    /// 0x1001, a voltage.
    Voltage { index: u8 },
    /// 0x1F20, a voltage.
    Adc { index: u8 },
}

/// (millivolts, percent) of a lithium-polymer cell while it discharges.
const DISCHARGE_CURVE: [(u16, u8); 13] = [
    (4186, 100),
    (4067, 90),
    (3989, 80),
    (3922, 70),
    (3859, 60),
    (3811, 50),
    (3778, 40),
    (3751, 30),
    (3717, 20),
    (3671, 10),
    (3646, 5),
    (3579, 2),
    (3500, 0),
];

/// Estimated charge for a battery voltage, between the points of [`DISCHARGE_CURVE`].
pub(crate) fn percent_from_millivolts(mv: u16) -> u8 {
    let mut above: Option<(u16, u8)> = None;
    for (v, percent) in DISCHARGE_CURVE {
        if mv >= v {
            let Some((v_high, p_high)) = above else {
                return percent;
            };
            let part = u32::from(mv - v) * u32::from(p_high - percent) / u32::from(v_high - v);
            return percent.saturating_add(u8::try_from(part).unwrap_or(0));
        }
        above = Some((v, percent));
    }
    0
}

/// One battery reading.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct BatteryReading {
    /// Percent, when the device reports one.
    pub level: Option<u8>,
    pub charging: bool,
}

impl Battery {
    /// Pick the battery feature: a real level (0x1004, 0x1000) before a voltage.
    pub(crate) fn detect(t: &mut dyn Transport, device: u8, f: Features) -> Result<Option<Self>> {
        if f.unified_battery != 0 {
            let caps = call(t, device, f.unified_battery, 0, &[])?;
            return Ok(Some(Self::Unified {
                index: f.unified_battery,
                soc: caps[1] & 0x02 != 0,
            }));
        }
        if f.battery_level != 0 {
            return Ok(Some(Self::LevelStatus {
                index: f.battery_level,
            }));
        }
        if f.battery_voltage != 0 {
            return Ok(Some(Self::Voltage {
                index: f.battery_voltage,
            }));
        }
        if f.adc != 0 {
            return Ok(Some(Self::Adc { index: f.adc }));
        }
        Ok(None)
    }

    /// Whether the level in percent is available.
    pub(crate) fn has_level(self) -> bool {
        match self {
            Self::Unified { soc, .. } => soc,
            Self::LevelStatus { .. } | Self::Voltage { .. } | Self::Adc { .. } => true,
        }
    }

    /// Read the battery. `Ok(None)` when the device did not answer or answered with an
    /// error (asleep, busy).
    pub(crate) fn read(self, t: &mut dyn Transport, device: u8) -> Result<Option<BatteryReading>> {
        let (index, function) = match self {
            Self::Unified { index, .. } => (index, 1),
            Self::LevelStatus { index } | Self::Voltage { index } | Self::Adc { index } => {
                (index, 0)
            }
        };
        let Reply::Ok(p) = request(t, device, index, function, &[])? else {
            return Ok(None);
        };
        let from_voltage = |charging| BatteryReading {
            level: Some(percent_from_millivolts(u16::from_be_bytes([p[0], p[1]]))),
            charging,
        };
        Ok(Some(match self {
            // [millivolts (BE16), flags: bit 7 charging].
            Self::Voltage { .. } => from_voltage(p[2] & 0x80 != 0),
            // [millivolts (BE16), flags: bit 0 headset is on, bit 1 charging].
            Self::Adc { .. } if p[2] & 0x01 == 0 => return Ok(None),
            Self::Adc { .. } => from_voltage(p[2] & 0x02 != 0),
            // GetStatus: [soc %, level flags, charging status, external power].
            Self::Unified { soc, .. } => BatteryReading {
                level: soc.then_some(p[0].min(100)),
                charging: matches!(p[2], 1 | 2),
            },
            // GetBatteryLevelStatus: [level %, next level %, status]. Level 0 is "not known",
            // mostly while charging.
            Self::LevelStatus { .. } => BatteryReading {
                level: (p[0] != 0).then_some(p[0].min(100)),
                charging: matches!(p[2], 1 | 2 | 4),
            },
        }))
    }
}

/// 0x0005 getDeviceNameCount + getDeviceName chunks.
pub(crate) fn read_name(t: &mut dyn Transport, device: u8, index: u8) -> Result<String> {
    let len = usize::from(call(t, device, index, 0, &[])?[0]);
    let mut bytes = Vec::with_capacity(len);
    while bytes.len() < len {
        let offset = u8::try_from(bytes.len()).unwrap_or(u8::MAX);
        let chunk = call(t, device, index, 1, &[offset])?;
        let take = (len - bytes.len()).min(PARAMS_LEN);
        bytes.extend_from_slice(&chunk[..take]);
    }
    let name = String::from_utf8_lossy(&bytes);
    Ok(name.trim_end_matches('\0').trim().to_owned())
}

/// 0x0005 getDeviceType (0 keyboard, 3 mouse, 4 trackpad, 5 trackball, 8 headset, ...).
pub(crate) fn read_device_type(t: &mut dyn Transport, device: u8, index: u8) -> Result<u8> {
    Ok(call(t, device, index, 2, &[])?[0])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::{RecordingTransport, TransportOp};

    /// A long reply to a request from this driver.
    fn reply(device: u8, index: u8, function: u8, params: &[u8]) -> Vec<u8> {
        encode(device, index, function, params).to_vec()
    }

    fn writes(t: &RecordingTransport) -> Vec<Vec<u8>> {
        t.ops()
            .iter()
            .filter_map(|op| match op {
                TransportOp::Write(b) => Some(b.clone()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn feature_lookup_drops_unrelated_reports() {
        let mut t = RecordingTransport::with_reads([
            // A notification from another feature, then the reply.
            reply(0xFF, 0x04, 0, &[1, 2, 3]),
            reply(0xFF, 0x00, 0, &[0x0B, 0x00, 0x04]),
            // Not present: index 0.
            reply(0xFF, 0x00, 0, &[0x00]),
        ]);
        let idx = feature_index(&mut t, 0xFF, feature::COLOR_LED_EFFECTS).expect("lookup");
        assert_eq!(idx, Some(0x0B));
        let none = feature_index(&mut t, 0xFF, feature::RGB_EFFECTS).expect("lookup");
        assert_eq!(none, None);
        let w = writes(&t);
        let mut want = vec![0u8; LONG_LEN];
        want[..6].copy_from_slice(&[0x11, 0xFF, 0x00, 0x0A, 0x80, 0x70]);
        assert_eq!(w[0], want);
        want[5] = 0x71;
        assert_eq!(w[1], want);
    }

    #[test]
    fn error_reply_maps_to_device_io() {
        let mut t = RecordingTransport::with_reads([vec![
            0x11, 0xFF, 0xFF, 0x0B, 0x3A, 0x02, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        ]]);
        let e = call(&mut t, 0xFF, 0x0B, 3, &[0]).expect_err("error");
        assert_eq!(e.code(), orlum_core::ErrorCode::DeviceIo);
        assert!(e.message().contains("0x02"), "{}", e.message());
    }

    #[test]
    fn zone_colour_set_exact_bytes() {
        let lighting = Lighting {
            feature: LightingFeature::ColorLed,
            feature_index: 0x0B,
            zones: vec![LedZone {
                index: 1,
                location: 2,
                fixed_effect: 1,
            }],
            needs_claim: false,
        };
        let mut t = RecordingTransport::with_reads([reply(0x01, 0x0B, 3, &[1])]);
        lighting
            .set_color(&mut t, 0x01, 0, Rgb { r: 255, g: 0, b: 0 })
            .expect("set");
        assert_eq!(
            writes(&t),
            vec![vec![
                0x11, 0x01, 0x0B, 0x3A, 0x01, 0x01, 0xFF, 0x00, 0x00, 0x02, 0, 0, 0, 0, 0, 0, 0x00,
                0, 0, 0,
            ]]
        );
    }

    #[test]
    fn rgb_effects_colour_is_applied() {
        let lighting = Lighting {
            feature: LightingFeature::RgbEffects,
            feature_index: 0x09,
            zones: vec![LedZone {
                index: 0,
                location: 1,
                fixed_effect: 1,
            }],
            needs_claim: true,
        };
        let mut t = RecordingTransport::with_reads([reply(0x01, 0x09, 1, &[0])]);
        lighting
            .set_color(&mut t, 0x01, 0, Rgb { r: 1, g: 2, b: 3 })
            .expect("set");
        assert_eq!(
            writes(&t),
            vec![vec![
                0x11, 0x01, 0x09, 0x1A, 0x00, 0x01, 1, 2, 3, 0x02, 0, 0, 0, 0, 0, 0, 0x01, 0, 0, 0,
            ]]
        );
    }

    #[test]
    fn bluetooth_reply_with_index_zero_counts() {
        let mut t = RecordingTransport::with_reads([reply(0x00, 0x00, 1, &[4, 5, 0x5A])]);
        let index = find_device_index(&mut t, device_indices(0xB023)).expect("index");
        assert_eq!(index, INDEX_DIRECT);
        // A receiver slot only takes its own replies.
        let other = reply(0x00, 0x05, 1, &[1]);
        assert_eq!(classify(&other, 0x01, 0x05, 0x1A), None);
    }

    #[test]
    fn discover_8070_finds_fixed_effect() {
        let mut t = RecordingTransport::with_reads([
            reply(0xFF, 0x0B, 0, &[2]),
            reply(0xFF, 0x0B, 1, &[0, 0x00, 0x01, 2]),
            reply(0xFF, 0x0B, 2, &[0, 0, 0x00, 0x00]),
            reply(0xFF, 0x0B, 2, &[0, 1, 0x00, 0x01]),
            reply(0xFF, 0x0B, 1, &[1, 0x00, 0x02, 1]),
            reply(0xFF, 0x0B, 2, &[1, 0, 0x00, 0x01]),
        ]);
        let f = Features {
            color_led: 0x0B,
            ..Features::default()
        };
        let l = Lighting::discover(&mut t, 0xFF, f)
            .expect("discover")
            .expect("lighting");
        assert_eq!(l.feature, LightingFeature::ColorLed);
        assert_eq!(
            l.zones,
            vec![
                LedZone {
                    index: 0,
                    location: 1,
                    fixed_effect: 1
                },
                LedZone {
                    index: 1,
                    location: 2,
                    fixed_effect: 0
                },
            ]
        );
    }

    #[test]
    fn unified_battery_read() {
        let mut t = RecordingTransport::with_reads([
            reply(0x01, 0x06, 0, &[0x0F, 0x03]),
            reply(0x01, 0x06, 1, &[73, 0x04, 1, 1]),
        ]);
        let f = Features {
            unified_battery: 0x06,
            battery_level: 0x05,
            ..Features::default()
        };
        let b = Battery::detect(&mut t, 0x01, f)
            .expect("detect")
            .expect("battery");
        assert_eq!(
            b,
            Battery::Unified {
                index: 0x06,
                soc: true
            }
        );
        let r = b.read(&mut t, 0x01).expect("read").expect("reading");
        assert_eq!(
            r,
            BatteryReading {
                level: Some(73),
                charging: true
            }
        );
        let w = writes(&t);
        assert_eq!(&w[1][..4], &[0x11, 0x01, 0x06, 0x1A]);
    }

    #[test]
    fn level_status_battery_read() {
        let mut t = RecordingTransport::with_reads([reply(0xFF, 0x05, 0, &[50, 30, 0])]);
        let b = Battery::LevelStatus { index: 0x05 };
        let r = b.read(&mut t, 0xFF).expect("read").expect("reading");
        assert_eq!(
            r,
            BatteryReading {
                level: Some(50),
                charging: false
            }
        );
        assert_eq!(&writes(&t)[0][..4], &[0x11, 0xFF, 0x05, 0x0A]);
        // Charging, level not known.
        let mut t = RecordingTransport::with_reads([reply(0xFF, 0x05, 0, &[0, 0, 1])]);
        let r = b.read(&mut t, 0xFF).expect("read").expect("reading");
        assert_eq!((r.level, r.charging), (None, true));
    }

    #[test]
    fn offline_when_nothing_answers() {
        let mut t = RecordingTransport::with_reads([
            Vec::new(),
            // HID++ 1.0 error from the receiver: unknown device.
            vec![0x10, 0x01, 0x8F, 0x00, 0x1A, 0x08, 0x00],
        ]);
        let e = find_device_index(&mut t, device_indices(0xC54D)).expect_err("offline");
        assert_eq!(e.reason(), Some("offline"));
        assert_eq!(
            orlum_core::DeviceStatus::Offline,
            crate::classify_open_error(&e).expect("status")
        );
    }

    #[test]
    fn receiver_slot_one_answers() {
        let mut t =
            RecordingTransport::with_reads([Vec::new(), reply(0x01, 0x00, 1, &[4, 2, 0x5A])]);
        let index = find_device_index(&mut t, device_indices(0xC54D)).expect("index");
        assert_eq!(index, 0x01);
        let w = writes(&t);
        assert_eq!(&w[0][..7], &[0x11, 0xFF, 0x00, 0x1A, 0, 0, 0x5A]);
        assert_eq!(&w[1][..4], &[0x11, 0x01, 0x00, 0x1A]);
    }

    #[test]
    fn only_shared_receivers_have_more_slots() {
        assert_eq!(device_indices(0xC54D).collect::<Vec<_>>(), [0xFF, 1]);
        assert_eq!(
            device_indices(0xC548).collect::<Vec<_>>(),
            [0xFF, 1, 2, 3, 4, 5, 6]
        );
    }

    #[test]
    fn voltage_becomes_a_percentage() {
        for (mv, percent) in [
            (4300, 100),
            (4186, 100),
            (4067, 90),
            (4028, 85),
            (3811, 50),
            (3500, 0),
            (3000, 0),
        ] {
            assert_eq!(percent_from_millivolts(mv), percent, "{mv} mV");
        }
        // 3.811 V, charging.
        let mut t = RecordingTransport::with_reads([reply(0xFF, 0x05, 0, &[0x0E, 0xE3, 0x80])]);
        let b = Battery::Voltage { index: 0x05 };
        let r = b.read(&mut t, 0xFF).expect("read").expect("reading");
        assert_eq!(r.level, Some(50));
        assert!(r.charging);
        // A headset that is switched off has no reading.
        let mut t = RecordingTransport::with_reads([reply(0xFF, 0x05, 0, &[0, 0, 0])]);
        let b = Battery::Adc { index: 0x05 };
        assert_eq!(b.read(&mut t, 0xFF).expect("read"), None);
    }

    #[test]
    fn device_name_chunks() {
        let mut t = RecordingTransport::with_reads([
            reply(0xFF, 0x03, 0, &[22]),
            reply(0xFF, 0x03, 1, b"G502 HERO Gaming"),
            reply(0xFF, 0x03, 1, b" Mouse"),
        ]);
        assert_eq!(
            read_name(&mut t, 0xFF, 0x03).expect("name"),
            "G502 HERO Gaming Mouse"
        );
        assert_eq!(&writes(&t)[2][..5], &[0x11, 0xFF, 0x03, 0x1A, 16]);
    }
}
