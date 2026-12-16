// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! The SteelSeries GameSense bridge (`sdk_gamesense`): the GameSense HTTP JSON API of
//! SteelSeries GG / Engine on this computer (`docs/protocols/sdk-bridges.md`, section 3).
//!
//! GameSense cannot list devices: a client binds handlers to *device types* and Engine
//! applies them to every matching device. The bridge offers one device per device type it
//! drives, present whenever Engine answers; the **device key is the GameSense device-type
//! string**:
//!
//! - `rgb-per-key-zones`: per-key keyboards, a 6 x 22 matrix sent as the `bitmap` frame
//!   (row-major from the top left);
//! - `mouse` (zones `wheel`, `logo`, `base`) and `headset` (zone `earcups`);
//! - `rgb-N-zone` for N = 1, 2, 3, 5, 8, 12, 17, 24, 103: one LED per numbered zone.
//!
//! Zoned devices use `context-color` handlers (Engine 3.18.0 and later): one event per
//! device whose `frame` carries one colour per zone.
//!
//! Session: `connect` reads the address from `coreProps.json` (checked to be on this
//! computer; read again on every connect because the port changes) and posts the game
//! metadata. An event is bound on the first frame of its device after each connect;
//! `release` removes that event (`remove_game_event`) so Engine's own lighting returns;
//! `disconnect` removes every bound event. The game registration itself is kept, so the
//! user's GameSense settings for it survive and re-registering cannot hit Engine's limit on
//! newly registered games. `tick` sends the heartbeat while a device is held; Engine drops
//! the game 10 s after the last event or heartbeat (`deinitialize_timer_length_ms`).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

use orlum_core::{Error, Result, Rgb};
use orlum_proto::bridge::{BridgeDevice, BridgeState, BridgeZone};
use serde_json::{Map, Value, json};

use crate::sdk::backend::{BackendOptions, SdkBackend};
use crate::sdk::endpoint::{LocalHttp, Method, require_loopback};
use crate::sdk::spec;

/// Game name registered with Engine (`A-Z`, `0-9`, `-`, `_` only).
pub(super) const GAME: &str = "ORLUM";
/// Engine drops the game this long after the last event or heartbeat.
const DEINIT_TIMER_MS: u64 = 10_000;
/// Heartbeat period while a device is held.
const HEARTBEAT: Duration = Duration::from_secs(2);
/// Engine documents update-rate problems for fast senders: at most 20 frames a second.
const MIN_FRAME_INTERVAL_MS: u64 = 50;
/// Rows and columns of the per-key bitmap ("a 22x6 grid").
const BITMAP_ROWS: u32 = 6;
const BITMAP_COLS: u32 = 22;
/// The `rgb-N-zone` device types of `standard-zones.md`.
const ZONE_COUNTS: [u32; 9] = [1, 2, 3, 5, 8, 12, 17, 24, 103];

/// One GameSense device type the bridge drives.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Target {
    /// GameSense `device-type`, also the device key.
    device_type: String,
    /// Event name (`A-Z0-9-_`).
    event: String,
    name: String,
    kind: &'static str,
    layout: Layout,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Layout {
    /// The per-key `bitmap` handler.
    Bitmap,
    /// `context-color` handlers, one per zone, in LED order.
    Zones(Vec<String>),
}

impl Target {
    fn leds(&self) -> usize {
        match &self.layout {
            Layout::Bitmap => (BITMAP_ROWS * BITMAP_COLS) as usize,
            Layout::Zones(z) => z.len(),
        }
    }
}

/// English number words as GameSense spells zone names (`one`, `twenty-one`,
/// `one-hundred-three`), for 1 to 199.
fn number_word(n: u32) -> String {
    const ONES: [&str; 20] = [
        "",
        "one",
        "two",
        "three",
        "four",
        "five",
        "six",
        "seven",
        "eight",
        "nine",
        "ten",
        "eleven",
        "twelve",
        "thirteen",
        "fourteen",
        "fifteen",
        "sixteen",
        "seventeen",
        "eighteen",
        "nineteen",
    ];
    const TENS: [&str; 10] = [
        "", "", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
    ];
    let below_100 = |n: u32| -> String {
        let n = n as usize;
        match n {
            0..20 => ONES[n].to_owned(),
            _ if n.is_multiple_of(10) => TENS[n / 10].to_owned(),
            _ => format!("{}-{}", TENS[n / 10], ONES[n % 10]),
        }
    };
    if n >= 100 {
        let rest = n % 100;
        if rest == 0 {
            "one-hundred".to_owned()
        } else {
            format!("one-hundred-{}", below_100(rest))
        }
    } else {
        below_100(n)
    }
}

/// Every device type the bridge offers, in offer order.
fn targets() -> Vec<Target> {
    let mut t = vec![
        Target {
            device_type: "rgb-per-key-zones".into(),
            event: "BITMAP".into(),
            name: "SteelSeries per-key keyboards".into(),
            kind: "keyboard",
            layout: Layout::Bitmap,
        },
        Target {
            device_type: "mouse".into(),
            event: "MOUSE".into(),
            name: "SteelSeries mice".into(),
            kind: "mouse",
            layout: Layout::Zones(vec!["wheel".into(), "logo".into(), "base".into()]),
        },
        Target {
            device_type: "headset".into(),
            event: "HEADSET".into(),
            name: "SteelSeries headsets".into(),
            kind: "headset",
            layout: Layout::Zones(vec!["earcups".into()]),
        },
    ];
    t.extend(ZONE_COUNTS.iter().map(|&n| Target {
        device_type: format!("rgb-{n}-zone"),
        event: format!("RGB-{n}-ZONE"),
        name: if n == 1 {
            "SteelSeries 1-zone devices".to_owned()
        } else {
            format!("SteelSeries {n}-zone devices")
        },
        kind: "other",
        layout: Layout::Zones((1..=n).map(number_word).collect()),
    }));
    t
}

fn device(t: &Target) -> BridgeDevice {
    let zone = match &t.layout {
        Layout::Bitmap => BridgeZone::Matrix {
            name: "Keys".into(),
            rows: BITMAP_ROWS,
            cols: BITMAP_COLS,
        },
        Layout::Zones(z) => BridgeZone::Linear {
            name: "Zones".into(),
            leds: z.len() as u32,
        },
    };
    BridgeDevice {
        key: t.device_type.clone(),
        name: t.name.clone(),
        vendor: "SteelSeries".to_owned(),
        kind: t.kind.to_owned(),
        model: None,
        usb: None,
        serial: None,
        min_frame_interval_ms: Some(MIN_FRAME_INTERVAL_MS),
        zones: vec![zone],
    }
}

/// `context-frame-key` of a zone.
fn frame_key(zone: &str) -> String {
    format!("c-{zone}")
}

fn metadata_body() -> Value {
    json!({
        "game": GAME,
        "game_display_name": "Orlum",
        "developer": "Orlum contributors",
        "deinitialize_timer_length_ms": DEINIT_TIMER_MS,
    })
}

fn bind_body(t: &Target) -> Value {
    let handlers: Vec<Value> = match &t.layout {
        Layout::Bitmap => vec![json!({"device-type": t.device_type, "mode": "bitmap"})],
        Layout::Zones(zones) => zones
            .iter()
            .map(|z| {
                json!({
                    "device-type": t.device_type,
                    "zone": z,
                    "mode": "context-color",
                    "context-frame-key": frame_key(z),
                })
            })
            .collect(),
    };
    json!({
        "game": GAME,
        "event": t.event,
        "value_optional": true,
        "handlers": handlers,
    })
}

fn event_body(t: &Target, colors: &[Rgb]) -> Value {
    let data = match &t.layout {
        Layout::Bitmap => {
            let bitmap: Vec<[u8; 3]> = colors.iter().map(|c| c.to_array()).collect();
            json!({ "frame": { "bitmap": bitmap } })
        }
        Layout::Zones(zones) => {
            let frame: Map<String, Value> = zones
                .iter()
                .zip(colors)
                .map(|(z, c)| (frame_key(z), json!({"red": c.r, "green": c.g, "blue": c.b})))
                .collect();
            json!({ "value": 100, "frame": frame })
        }
    };
    json!({ "game": GAME, "event": t.event, "data": data })
}

fn game_body() -> Value {
    json!({ "game": GAME })
}

fn remove_event_body(t: &Target) -> Value {
    json!({ "game": GAME, "event": t.event })
}

fn hint(state: BridgeState) -> String {
    spec::spec("gamesense", false)
        .and_then(|s| s.hint(state))
        .unwrap_or_default()
}

/// `%PROGRAMDATA%\SteelSeries\SteelSeries Engine 3\coreProps.json`.
fn default_core_props() -> Option<PathBuf> {
    let base = std::env::var_os("PROGRAMDATA").map(PathBuf::from);
    #[cfg(windows)]
    let base = base.or_else(|| Some(PathBuf::from(r"C:\ProgramData")));
    Some(
        base?
            .join("SteelSeries")
            .join("SteelSeries Engine 3")
            .join("coreProps.json"),
    )
}

/// Read Engine's address from `coreProps.json` and turn it into a base URL on this
/// computer.
fn read_core_props(path: Option<&Path>) -> Result<String> {
    let missing = || {
        Error::not_found("SteelSeries GG (Engine) is not installed")
            .with_reason(orlum_core::reason::APP_MISSING)
            .with_hint(
                "Install SteelSeries GG; the gamesense bridge talks to its GameSense service.",
            )
    };
    let path = path.ok_or_else(missing)?;
    if !path.parent().is_some_and(Path::is_dir) {
        return Err(missing());
    }
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(Error::device_io(format!(
                "SteelSeries GG (Engine) is not running ({} does not exist)",
                path.display()
            ))
            .with_reason(orlum_core::reason::APP_NOT_RUNNING)
            .with_hint(hint(BridgeState::AppNotRunning)));
        }
        Err(e) => {
            return Err(Error::device_io(format!(
                "cannot read {}: {e}",
                path.display()
            )));
        }
    };
    parse_core_props(&text)
}

/// The base URL from the text of `coreProps.json` (`{"address": "127.0.0.1:51248"}`).
fn parse_core_props(text: &str) -> Result<String> {
    let bad = |why: &str| {
        Error::device_io(format!("SteelSeries coreProps.json {why}"))
            .with_hint("Restart SteelSeries GG; the bridge retries on its own.")
    };
    let v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}'))
        .map_err(|_| bad("is not valid JSON"))?;
    let address = v
        .get("address")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|a| !a.is_empty())
        .ok_or_else(|| bad("has no address"))?;
    require_loopback(address)?;
    let base = if address.starts_with("http://") {
        address.to_owned()
    } else if address.contains("://") {
        return Err(bad("names an address that is not plain http"));
    } else {
        format!("http://{address}")
    };
    Ok(base.trim_end_matches('/').to_owned())
}

pub(super) fn make(_opts: &BackendOptions) -> Box<dyn SdkBackend> {
    Box::new(GameSense::new(default_core_props()))
}

struct GameSense {
    http: LocalHttp,
    core_props: Option<PathBuf>,
    targets: Vec<Target>,
    /// Engine's base URL while connected.
    base: Option<String>,
    /// Events bound since the last connect.
    bound: BTreeSet<String>,
    /// Devices this bridge holds (keys).
    held: BTreeSet<String>,
}

impl GameSense {
    fn new(core_props: Option<PathBuf>) -> Self {
        Self {
            http: LocalHttp::default(),
            core_props,
            targets: targets(),
            base: None,
            bound: BTreeSet::new(),
            held: BTreeSet::new(),
        }
    }

    fn target(&self, key: &str) -> Result<Target> {
        self.targets
            .iter()
            .find(|t| t.device_type == key)
            .cloned()
            .ok_or_else(|| Error::not_found(format!("no GameSense device type '{key}'")))
    }

    /// POST `body` to `path`; anything but HTTP 200 is an error carrying Engine's message.
    fn post(&self, path: &str, body: &Value) -> Result<()> {
        let base = self
            .base
            .as_deref()
            .ok_or_else(|| Error::device_io("not connected to SteelSeries GameSense"))?;
        let reply = self
            .http
            .call(Method::Post, &format!("{base}{path}"), Some(body))?;
        if reply.status == 200 {
            return Ok(());
        }
        let detail: String = reply
            .json()
            .ok()
            .and_then(|v| v.get("error").and_then(Value::as_str).map(str::to_owned))
            .unwrap_or(reply.body)
            .chars()
            .take(200)
            .collect();
        Err(Error::device_io(format!(
            "SteelSeries GameSense rejected {path} (HTTP {}): {}",
            reply.status,
            detail.trim()
        )))
    }
}

impl SdkBackend for GameSense {
    fn name(&self) -> &'static str {
        "gamesense"
    }

    fn connect(&mut self) -> Result<()> {
        self.base = None;
        self.bound.clear();
        self.held.clear();
        let base = read_core_props(self.core_props.as_deref())?;
        self.base = Some(base.clone());
        if let Err(e) = self.post("/game_metadata", &metadata_body()) {
            self.base = None;
            if e.reason() == Some(orlum_core::reason::UNREACHABLE) {
                return Err(Error::device_io(format!(
                    "SteelSeries GG (Engine) is not running ({base} does not answer)"
                ))
                .with_reason(orlum_core::reason::APP_NOT_RUNNING)
                .with_hint(hint(BridgeState::AppNotRunning)));
            }
            return Err(e.with_hint("Restart SteelSeries GG; the bridge retries on its own."));
        }
        Ok(())
    }

    fn devices(&mut self) -> Result<Vec<BridgeDevice>> {
        Ok(self.targets.iter().map(device).collect())
    }

    fn write(&mut self, key: &str, colors: &[Rgb]) -> Result<()> {
        let t = self.target(key)?;
        if colors.len() != t.leds() {
            return Err(Error::invalid_params(format!(
                "the GameSense {key} device takes {} colours, got {}",
                t.leds(),
                colors.len()
            )));
        }
        if !self.bound.contains(&t.event) {
            self.post("/bind_game_event", &bind_body(&t))?;
            self.bound.insert(t.event.clone());
        }
        self.post("/game_event", &event_body(&t, colors))?;
        self.held.insert(t.device_type);
        Ok(())
    }

    fn tick(&mut self) -> Result<()> {
        if self.held.is_empty() {
            return Ok(());
        }
        self.post("/game_heartbeat", &game_body())
    }

    fn tick_interval(&self) -> Option<Duration> {
        Some(HEARTBEAT)
    }

    fn release(&mut self, key: &str) -> Result<()> {
        self.held.remove(key);
        let t = self.target(key)?;
        if self.bound.remove(&t.event) {
            self.post("/remove_game_event", &remove_event_body(&t))?;
        }
        Ok(())
    }

    fn disconnect(&mut self) {
        self.held.clear();
        if self.base.is_some() {
            let events = std::mem::take(&mut self.bound);
            for t in self.targets.iter().filter(|t| events.contains(&t.event)) {
                if let Err(e) = self.post("/remove_game_event", &remove_event_body(t)) {
                    tracing::debug!(error = %e, "GameSense remove_game_event failed");
                    if e.reason() == Some(orlum_core::reason::UNREACHABLE) {
                        break;
                    }
                }
            }
        }
        self.bound.clear();
        self.base = None;
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;
    use crate::sdk::device::{
        MAX_DEVICES_PER_BRIDGE, MAX_LEDS_PER_ATTACH, MAX_LEDS_PER_DEVICE, MAX_NAME_LEN, valid_key,
    };
    use crate::sdk::endpoint::fake::FakeServer;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ls-gamesense-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dir");
        dir
    }

    fn by_key(key: &str) -> Target {
        targets()
            .into_iter()
            .find(|t| t.device_type == key)
            .expect(key)
    }

    #[test]
    fn number_words_match_the_zone_names() {
        let cases = [
            (1, "one"),
            (12, "twelve"),
            (17, "seventeen"),
            (20, "twenty"),
            (21, "twenty-one"),
            (24, "twenty-four"),
            (99, "ninety-nine"),
            (100, "one-hundred"),
            (101, "one-hundred-one"),
            (103, "one-hundred-three"),
        ];
        for (n, w) in cases {
            assert_eq!(number_word(n), w);
        }
    }

    #[test]
    fn devices_fit_the_attach_limits() {
        let devices: Vec<BridgeDevice> = targets().iter().map(device).collect();
        assert!(devices.len() <= MAX_DEVICES_PER_BRIDGE);
        let total: u64 = devices.iter().map(BridgeDevice::led_count).sum();
        assert!(total <= MAX_LEDS_PER_ATTACH);
        assert_eq!(devices[0].led_count(), 132);
        for d in &devices {
            assert!(valid_key(&d.key), "{}", d.key);
            assert!(d.name.chars().count() <= MAX_NAME_LEN);
            assert!(d.led_count() <= MAX_LEDS_PER_DEVICE && d.led_count() >= 1);
            assert!(d.kind.parse::<orlum_core::DeviceKind>().is_ok());
        }
        for t in targets() {
            assert!(
                t.event.bytes().all(|b| b.is_ascii_uppercase()
                    || b.is_ascii_digit()
                    || b == b'-'
                    || b == b'_')
            );
        }
        let keys: Vec<String> = devices.into_iter().map(|d| d.key).collect();
        assert_eq!(
            keys[..4],
            ["rgb-per-key-zones", "mouse", "headset", "rgb-1-zone"]
        );
        assert_eq!(keys.last().map(String::as_str), Some("rgb-103-zone"));
    }

    #[test]
    fn golden_metadata_and_binds() {
        assert_eq!(
            metadata_body(),
            serde_json::from_str::<Value>(
                r#"{"game": "ORLUM", "game_display_name": "Orlum",
                    "developer": "Orlum contributors", "deinitialize_timer_length_ms": 10000}"#
            )
            .expect("golden")
        );
        assert_eq!(
            bind_body(&by_key("rgb-per-key-zones")),
            serde_json::from_str::<Value>(
                r#"{"game": "ORLUM", "event": "BITMAP", "value_optional": true,
                    "handlers": [{"device-type": "rgb-per-key-zones", "mode": "bitmap"}]}"#
            )
            .expect("golden")
        );
        assert_eq!(
            bind_body(&by_key("rgb-2-zone")),
            serde_json::from_str::<Value>(
                r#"{"game": "ORLUM", "event": "RGB-2-ZONE", "value_optional": true,
                    "handlers": [
                      {"device-type": "rgb-2-zone", "zone": "one", "mode": "context-color", "context-frame-key": "c-one"},
                      {"device-type": "rgb-2-zone", "zone": "two", "mode": "context-color", "context-frame-key": "c-two"}
                    ]}"#
            )
            .expect("golden")
        );
        let big = bind_body(&by_key("rgb-103-zone"));
        assert_eq!(big["handlers"].as_array().map(Vec::len), Some(103));
        assert_eq!(big["handlers"][102]["zone"], "one-hundred-three");
    }

    #[test]
    fn golden_events() {
        let mouse = event_body(
            &by_key("mouse"),
            &[
                Rgb::new(255, 0, 0),
                Rgb::new(0, 255, 0),
                Rgb::new(0, 0, 255),
            ],
        );
        assert_eq!(
            mouse,
            serde_json::from_str::<Value>(
                r#"{"game": "ORLUM", "event": "MOUSE", "data": {"value": 100, "frame": {
                    "c-wheel": {"red": 255, "green": 0, "blue": 0},
                    "c-logo": {"red": 0, "green": 255, "blue": 0},
                    "c-base": {"red": 0, "green": 0, "blue": 255}}}}"#
            )
            .expect("golden")
        );
        // Bitmap: 132 [r, g, b] entries, row-major; the 23rd is the left of row two.
        let colors: Vec<Rgb> = (0..132u8).map(|i| Rgb::new(i, 1, 2)).collect();
        let body = event_body(&by_key("rgb-per-key-zones"), &colors);
        assert_eq!(body["game"], "ORLUM");
        assert_eq!(body["event"], "BITMAP");
        let bitmap = body["data"]["frame"]["bitmap"].as_array().expect("bitmap");
        assert_eq!(bitmap.len(), 132);
        assert_eq!(bitmap[0], json!([0, 1, 2]));
        assert_eq!(bitmap[22], json!([22, 1, 2]));
        assert_eq!(bitmap[131], json!([131, 1, 2]));
        assert!(body["data"].get("value").is_none());
        assert_eq!(game_body(), json!({"game": "ORLUM"}));
        assert_eq!(
            remove_event_body(&by_key("headset")),
            json!({"game": "ORLUM", "event": "HEADSET"})
        );
    }

    #[test]
    fn core_props_rules() {
        assert_eq!(
            parse_core_props(r#"{"address": "127.0.0.1:51248"}"#).expect("ok"),
            "http://127.0.0.1:51248"
        );
        assert_eq!(
            parse_core_props("\u{feff}{\"address\": \"localhost:3000\", \"other\": 1}")
                .expect("bom"),
            "http://localhost:3000"
        );
        let e = parse_core_props(r#"{"address": "10.0.0.5:51248"}"#).expect_err("remote");
        assert_eq!(e.reason(), Some("not_loopback"));
        assert_eq!(BridgeState::from_reason(e.reason()), BridgeState::Error);
        assert!(parse_core_props("{}").is_err());
        assert!(parse_core_props("not json").is_err());
        assert!(parse_core_props(r#"{"address": "https://127.0.0.1:1"}"#).is_err());

        let dir = temp_dir("props");
        let e = read_core_props(Some(&dir.join("missing").join("coreProps.json")))
            .expect_err("not installed");
        assert_eq!(e.reason(), Some("app_missing"));
        let e = read_core_props(Some(&dir.join("coreProps.json"))).expect_err("not running");
        assert_eq!(e.reason(), Some("app_not_running"));
        assert!(e.hint().is_some_and(|h| h.contains("SteelSeries GG")));
        assert_eq!(
            read_core_props(None).expect_err("none").reason(),
            Some("app_missing")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn stale_core_props_is_app_not_running_and_quick() {
        let dir = temp_dir("stale");
        // A port nobody listens on, held for the test so no parallel test can take it.
        let closed = crate::test_net::ClosedPort::new();
        let port = closed.port();
        let file = dir.join("coreProps.json");
        std::fs::write(&file, format!(r#"{{"address": "127.0.0.1:{port}"}}"#)).expect("write");
        let mut b = GameSense::new(Some(file));
        let start = Instant::now();
        let e = b.connect().expect_err("nobody listens");
        assert!(start.elapsed() < Duration::from_secs(5));
        assert_eq!(e.reason(), Some("app_not_running"));
        b.disconnect();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn session_life_cycle_against_a_fake_engine() {
        let server = FakeServer::start(|s| match s.path.as_str() {
            "/game_event" if s.body["event"] == "HEADSET" => {
                (400, r#"{"error": "That event is not registered"}"#.into())
            }
            _ => (200, "{}".into()),
        });
        let dir = temp_dir("life");
        let file = dir.join("coreProps.json");
        std::fs::write(
            &file,
            format!(r#"{{"address": "127.0.0.1:{}"}}"#, server.port),
        )
        .expect("write");
        let mut b = GameSense::new(Some(file));
        b.connect().expect("connect");
        assert_eq!(b.devices().expect("devices").len(), 3 + ZONE_COUNTS.len());
        // Nothing held: no heartbeat.
        b.tick().expect("idle tick");
        let red = Rgb::new(255, 0, 0);
        b.write("rgb-2-zone", &[red, red]).expect("first frame");
        b.write("rgb-2-zone", &[red, red]).expect("second frame");
        assert!(b.write("rgb-2-zone", &[red]).is_err());
        assert!(b.write("speaker", &[red]).is_err());
        let e = b.write("headset", &[red]).expect_err("rejected");
        assert!(e.message().contains("That event is not registered"), "{e}");
        b.tick().expect("tick");
        b.release("rgb-2-zone").expect("release");
        b.release("rgb-2-zone").expect("release twice");
        b.disconnect();

        let seen: Vec<(String, Value)> = server
            .seen()
            .into_iter()
            .map(|s| {
                assert_eq!(s.method, "POST");
                (s.path, s.body)
            })
            .collect();
        let paths: Vec<&str> = seen.iter().map(|(p, _)| p.as_str()).collect();
        assert_eq!(
            paths,
            [
                "/game_metadata",
                "/bind_game_event",
                "/game_event",
                "/game_event",
                "/bind_game_event",
                "/game_event",
                "/game_heartbeat",
                "/remove_game_event",
                // The headset event was bound before its frame failed.
                "/remove_game_event",
            ]
        );
        assert_eq!(seen[0].1, metadata_body());
        assert_eq!(seen[1].1, bind_body(&by_key("rgb-2-zone")));
        assert_eq!(seen[7].1, remove_event_body(&by_key("rgb-2-zone")));
        assert_eq!(seen[8].1, remove_event_body(&by_key("headset")));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
