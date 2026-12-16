// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Wire types of the SDK bridge methods (`bridge.config`, `bridge.attach`, `bridge.poll`,
//! `bridge.status`; openspec change add-sdk-bridges, design D2).

use orlum_core::{DeviceId, Error, Result, Rgb};
use serde::{Deserialize, Serialize};

/// The only bridge protocol version (`protocol` in `bridge.config` and `bridge.attach`).
pub const BRIDGE_PROTOCOL: u32 = 1;

/// Longest `wait_ms` a `bridge.poll` may ask for; larger values are clamped.
pub const POLL_WAIT_MAX_MS: u64 = 2000;

/// State of one bridge. The host reports `ok`, `app_missing`, `app_not_running`,
/// `sdk_disabled` or `error`; the daemon adds `disabled` and `no_host`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BridgeState {
    Disabled,
    NoHost,
    Ok,
    AppMissing,
    AppNotRunning,
    SdkDisabled,
    Error,
}

impl BridgeState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Disabled => "disabled",
            Self::NoHost => "no_host",
            Self::Ok => "ok",
            Self::AppMissing => "app_missing",
            Self::AppNotRunning => "app_not_running",
            Self::SdkDisabled => "sdk_disabled",
            Self::Error => "error",
        }
    }

    /// The state named by an error reason (`app_missing`, `app_not_running`,
    /// `sdk_disabled`); every other reason is `error`.
    pub fn from_reason(reason: Option<&str>) -> Self {
        match reason {
            Some(orlum_core::reason::APP_MISSING) => Self::AppMissing,
            Some(orlum_core::reason::APP_NOT_RUNNING) => Self::AppNotRunning,
            Some(orlum_core::reason::SDK_DISABLED) => Self::SdkDisabled,
            _ => Self::Error,
        }
    }
}

/// What the daemon did with one offered device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BridgeDeviceState {
    Published,
    Suppressed,
    Skipped,
}

/// Parameters of `bridge.config`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BridgeConfigParams {
    pub protocol: u32,
}

/// One bridge in `bridge.config`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BridgeConfigEntry {
    pub name: String,
    pub driver: String,
    pub enabled: bool,
    /// `[bridges.<name>] library`, when set (only `icue` and `mysticlight` have one).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub library: Option<String>,
}

/// Result of `bridge.config`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BridgeConfigResult {
    pub protocol: u32,
    pub bridges: Vec<BridgeConfigEntry>,
    pub poll_wait_ms: u64,
    pub stale_after_ms: u64,
}

/// The host's own description in `bridge.attach`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BridgeHostInfo {
    pub version: String,
}

/// USB ids of an offered device, when the SDK gives them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct UsbIds {
    pub vid: u16,
    pub pid: u16,
}

/// One zone of an offered device: `{name, leds}` (linear) or `{name, rows, cols}` (matrix,
/// LEDs row-major).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum BridgeZone {
    Linear { name: String, leds: u32 },
    Matrix { name: String, rows: u32, cols: u32 },
}

impl BridgeZone {
    pub fn name(&self) -> &str {
        match self {
            Self::Linear { name, .. } | Self::Matrix { name, .. } => name,
        }
    }

    /// LED count (`rows * cols` for a matrix), saturating.
    pub fn led_count(&self) -> u64 {
        match self {
            Self::Linear { leds, .. } => u64::from(*leds),
            Self::Matrix { rows, cols, .. } => u64::from(*rows) * u64::from(*cols),
        }
    }
}

/// One device a bridge offers (`BridgeDevice` in design D2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BridgeDevice {
    pub key: String,
    pub name: String,
    pub vendor: String,
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usb: Option<UsbIds>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub serial: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_frame_interval_ms: Option<u64>,
    pub zones: Vec<BridgeZone>,
}

impl BridgeDevice {
    /// Total LED count over every zone, saturating.
    pub fn led_count(&self) -> u64 {
        self.zones
            .iter()
            .fold(0u64, |n, z| n.saturating_add(z.led_count()))
    }
}

/// One bridge as offered in `bridge.attach`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BridgeOffer {
    pub name: String,
    pub state: BridgeState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    #[serde(default)]
    pub devices: Vec<BridgeDevice>,
}

/// What the pipe server knows about the caller of `bridge.attach`. Never read from the
/// request: the daemon fills it after decoding (design D2, "the host's pid and user come
/// from the pipe").
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BridgeCaller {
    pub pid: Option<u32>,
    /// Windows session id of the client process.
    pub session: Option<u32>,
    /// `DOMAIN\user` of the client process.
    pub user: Option<String>,
}

/// Parameters of `bridge.attach`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BridgeAttachParams {
    pub protocol: u32,
    #[serde(default)]
    pub host: BridgeHostInfo,
    #[serde(default)]
    pub bridges: Vec<BridgeOffer>,
    /// Filled by the pipe server; skipped on the wire so a client cannot set it.
    #[serde(skip)]
    pub caller: Option<BridgeCaller>,
}

/// One device in the result of `bridge.attach`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BridgeAttachDevice {
    pub bridge: String,
    pub key: String,
    pub id: DeviceId,
    pub state: BridgeDeviceState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// Result of `bridge.attach`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BridgeAttachResult {
    pub devices: Vec<BridgeAttachDevice>,
}

/// The host's outcome of one command, sent with the next `bridge.poll`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BridgeResult {
    pub bridge: String,
    pub key: String,
    pub seq: u64,
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// Parameters of `bridge.poll`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BridgePollParams {
    #[serde(default)]
    pub wait_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub results: Option<Vec<BridgeResult>>,
}

/// Kind of a [`BridgeCommand`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BridgeCommandKind {
    Frame,
    Release,
}

/// One command for the host. `colors` (frames only) is lowercase hex, 6 characters per LED,
/// LEDs in the order of the offered zones (matrix zones row-major).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BridgeCommand {
    pub bridge: String,
    pub key: String,
    pub seq: u64,
    pub kind: BridgeCommandKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colors: Option<String>,
}

/// Result of `bridge.poll`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BridgePollResult {
    pub commands: Vec<BridgeCommand>,
}

/// Parameters of `bridge.status`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BridgeStatusParams {}

/// The host part of `bridge.status`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BridgeHostStatus {
    pub attached: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// RFC 3339 time of the attach.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<String>,
}

/// One device in `bridge.status`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BridgeStatusDevice {
    pub key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<DeviceId>,
    pub name: String,
    pub kind: String,
    pub led_count: u64,
    pub state: BridgeDeviceState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// One bridge in `bridge.status`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BridgeStatusEntry {
    pub name: String,
    pub driver: String,
    pub enabled: bool,
    pub prefer: String,
    pub state: BridgeState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    #[serde(default)]
    pub devices: Vec<BridgeStatusDevice>,
}

/// Result of `bridge.status`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BridgeStatusResult {
    pub host: BridgeHostStatus,
    pub bridges: Vec<BridgeStatusEntry>,
}

/// Encode colours as lowercase hex, 6 characters per LED.
pub fn colors_to_hex(colors: &[Rgb]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(colors.len() * 6);
    for c in colors {
        for b in c.to_array() {
            out.push(char::from(HEX[usize::from(b >> 4)]));
            out.push(char::from(HEX[usize::from(b & 0x0f)]));
        }
    }
    out
}

/// Decode a `colors` string (6 hex characters per LED, either case).
pub fn colors_from_hex(s: &str) -> Result<Vec<Rgb>> {
    let bytes = s.as_bytes();
    if !bytes.len().is_multiple_of(6) {
        return Err(Error::invalid_params(
            "colors must have 6 hex characters per LED",
        ));
    }
    let nibble = |b: u8| -> Result<u8> {
        match b {
            b'0'..=b'9' => Ok(b - b'0'),
            b'a'..=b'f' => Ok(b - b'a' + 10),
            b'A'..=b'F' => Ok(b - b'A' + 10),
            _ => Err(Error::invalid_params(
                "colors must contain only hex characters",
            )),
        }
    };
    let byte = |i: usize| -> Result<u8> { Ok((nibble(bytes[i])? << 4) | nibble(bytes[i + 1])?) };
    let mut out = Vec::with_capacity(bytes.len() / 6);
    for i in (0..bytes.len()).step_by(6) {
        out.push(Rgb::new(byte(i)?, byte(i + 2)?, byte(i + 4)?));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rpc::decode_request;
    use crate::types::Request;
    use serde_json::json;

    fn decode(method: &str, params: serde_json::Value) -> Request {
        let bytes = serde_json::to_vec(&json!({
            "jsonrpc": "2.0", "id": 1, "method": method, "params": params
        }))
        .expect("encode");
        decode_request(&bytes).expect("decode").1
    }

    fn round_trip<T>(value: &T)
    where
        T: Serialize + for<'de> Deserialize<'de> + PartialEq + std::fmt::Debug,
    {
        let text = serde_json::to_string(value).expect("serialize");
        let back: T = serde_json::from_str(&text).expect("deserialize");
        assert_eq!(&back, value, "{text}");
    }

    #[test]
    fn config_round_trip() {
        let r = decode("bridge.config", json!({"protocol": 1}));
        assert_eq!(r, Request::BridgeConfig(BridgeConfigParams { protocol: 1 }));
        assert_eq!(r.method(), "bridge.config");
        round_trip(&BridgeConfigResult {
            protocol: 1,
            bridges: vec![BridgeConfigEntry {
                name: "chroma".into(),
                driver: "sdk_chroma".into(),
                enabled: true,
                library: None,
            }],
            poll_wait_ms: 2000,
            stale_after_ms: 10_000,
        });
    }

    #[test]
    fn attach_round_trip_and_caller_is_not_on_the_wire() {
        let r = decode(
            "bridge.attach",
            json!({
                "protocol": 1,
                "host": {"version": "0.1.0"},
                "caller": {"pid": 4},
                "bridges": [{
                    "name": "icue", "state": "ok",
                    "devices": [{
                        "key": "dev-1", "name": "K100", "vendor": "Corsair", "kind": "keyboard",
                        "usb": {"vid": 6940, "pid": 6957},
                        "zones": [{"name": "Keys", "leds": 110}, {"name": "Grid", "rows": 2, "cols": 3}]
                    }]
                }, {"name": "chroma", "state": "app_not_running", "hint": "start Synapse"}]
            }),
        );
        let Request::BridgeAttach(p) = &r else {
            panic!("not an attach: {r:?}");
        };
        assert_eq!(p.caller, None);
        assert_eq!(p.bridges[0].devices[0].led_count(), 116);
        assert_eq!(
            p.bridges[0].devices[0].zones[1],
            BridgeZone::Matrix {
                name: "Grid".into(),
                rows: 2,
                cols: 3
            }
        );
        assert_eq!(p.bridges[1].state, BridgeState::AppNotRunning);
        round_trip(p);
        round_trip(&BridgeAttachResult {
            devices: vec![BridgeAttachDevice {
                bridge: "icue".into(),
                key: "dev-1".into(),
                id: "sdk:0000:0000:icue-0123456789ab".parse().expect("id"),
                state: BridgeDeviceState::Suppressed,
                reason: Some("native: hid:1b1c:1b2d:x".into()),
            }],
        });
    }

    #[test]
    fn poll_round_trip() {
        let r = decode(
            "bridge.poll",
            json!({"wait_ms": 500, "results": [{"bridge": "icue", "key": "k", "seq": 3, "ok": false, "message": "x"}]}),
        );
        let Request::BridgePoll(p) = &r else {
            panic!("not a poll");
        };
        assert_eq!(p.wait_ms, 500);
        round_trip(p);
        let r = decode("bridge.poll", json!({}));
        assert_eq!(r, Request::BridgePoll(BridgePollParams::default()));
        let cmd = BridgeCommand {
            bridge: "icue".into(),
            key: "k".into(),
            seq: 4,
            kind: BridgeCommandKind::Frame,
            colors: Some("ff0000".into()),
        };
        let text = serde_json::to_value(&cmd).expect("json");
        assert_eq!(text["kind"], "frame");
        round_trip(&BridgePollResult {
            commands: vec![
                cmd,
                BridgeCommand {
                    bridge: "icue".into(),
                    key: "k".into(),
                    seq: 5,
                    kind: BridgeCommandKind::Release,
                    colors: None,
                },
            ],
        });
    }

    #[test]
    fn status_round_trip() {
        let r = decode("bridge.status", json!({}));
        assert_eq!(r, Request::BridgeStatus(BridgeStatusParams {}));
        round_trip(&BridgeStatusResult {
            host: BridgeHostStatus {
                attached: true,
                pid: Some(42),
                user: Some("PC\\user".into()),
                version: Some("0.1.0".into()),
                since: Some("2026-12-13T00:00:00Z".into()),
            },
            bridges: vec![BridgeStatusEntry {
                name: "icue".into(),
                driver: "sdk_icue".into(),
                enabled: true,
                prefer: "native".into(),
                state: BridgeState::NoHost,
                message: None,
                hint: Some("run `orlum bridge run`".into()),
                devices: vec![BridgeStatusDevice {
                    key: "k".into(),
                    id: None,
                    name: "K100".into(),
                    kind: "keyboard".into(),
                    led_count: 110,
                    state: BridgeDeviceState::Skipped,
                    reason: None,
                }],
            }],
        });
    }

    #[test]
    fn hex_colors() {
        let colors = [Rgb::new(255, 0, 16), Rgb::new(1, 2, 171)];
        let hex = colors_to_hex(&colors);
        assert_eq!(hex, "ff00100102ab");
        assert_eq!(colors_from_hex(&hex).expect("decode"), colors);
        assert_eq!(colors_from_hex("FF0010").expect("upper"), [colors[0]]);
        assert!(colors_from_hex("ff00").is_err());
        assert!(colors_from_hex("gg0000").is_err());
        assert!(colors_from_hex("").expect("empty").is_empty());
    }

    #[test]
    fn state_from_reason() {
        assert_eq!(
            BridgeState::from_reason(Some("app_missing")),
            BridgeState::AppMissing
        );
        assert_eq!(BridgeState::from_reason(Some("other")), BridgeState::Error);
        assert_eq!(BridgeState::from_reason(None), BridgeState::Error);
    }
}
