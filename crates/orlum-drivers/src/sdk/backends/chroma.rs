// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! The Razer Chroma bridge (`sdk_chroma`): Razer's Chroma SDK REST service on this computer
//! (`docs/protocols/sdk-bridges.md`, section 2).
//!
//! The REST API cannot list devices: a client writes to device *classes* and Razer applies
//! the frame to every connected device of that class. The bridge therefore offers one
//! device per Chroma class (keyboard, mouse, mousepad, headset, keypad, chromalink), present
//! whenever the session is up, whether or not hardware of that class is connected. The
//! **device key is the class name**. Each class has the fixed grid of its `CHROMA_CUSTOM`
//! (mouse: `CHROMA_CUSTOM2`) effect.
//!
//! Session: `connect` posts the application description to
//! `http://localhost:54235/razer/chromasdk` and uses the `uri` of the answer (checked to be
//! on this computer) for everything else. `tick` sends the heartbeat every second (the
//! service drops a session after 15 s without one). A frame is one `PUT <uri>/<class>`.
//! `release` of one class starts a new session and sends the classes still held again,
//! because REST has no per-class release and a class the new session never wrote shows
//! Razer's own lighting. `disconnect` deletes the session.
//!
//! Colours are JSON numbers `red | green << 8 | blue << 16` (Windows `COLORREF`).

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use orlum_core::{Error, Result, Rgb};
use orlum_proto::bridge::{BridgeDevice, BridgeState, BridgeZone};
use serde_json::{Value, json};

use crate::sdk::backend::{BackendOptions, SdkBackend};
use crate::sdk::endpoint::{LocalHttp, Method, require_loopback};
use crate::sdk::spec;

/// The fixed address of the Chroma REST service ("http://localhost:54235/razer/chromasdk").
pub(super) const INIT_URL: &str = "http://localhost:54235/razer/chromasdk";

/// How long `connect` waits for a new session's own endpoint to answer its first
/// heartbeat (the service may start it after answering the init request).
const READY_BUDGET: Duration = Duration::from_secs(3);
/// Pause between heartbeats while a new session comes up.
const READY_PAUSE: Duration = Duration::from_millis(200);

/// `RZRESULT_SERVICE_NOT_ACTIVE`: "The service has not been started".
const RZ_SERVICE_NOT_ACTIVE: i64 = 1062;
/// `RZRESULT_RESOURCE_DISABLED`: "Resource not available or disabled".
const RZ_RESOURCE_DISABLED: i64 = 4309;

/// How a class lays out its LEDs in its custom effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shape {
    /// `param` is an array of `rows` arrays of `cols` numbers.
    Grid { rows: u32, cols: u32 },
    /// `param` is a flat array of numbers.
    Flat(u32),
}

impl Shape {
    fn leds(self) -> usize {
        match self {
            Self::Grid { rows, cols } => (rows * cols) as usize,
            Self::Flat(n) => n as usize,
        }
    }
}

/// One Chroma device class.
#[derive(Debug)]
struct Class {
    /// REST endpoint and device key.
    key: &'static str,
    name: &'static str,
    kind: &'static str,
    zone: &'static str,
    effect: &'static str,
    shape: Shape,
}

/// The six REST classes with the grids of `RzChromaSDKTypes.h` / the REST pages.
static CLASSES: [Class; 6] = [
    Class {
        key: "keyboard",
        name: "Razer Chroma keyboards",
        kind: "keyboard",
        zone: "Keys",
        effect: "CHROMA_CUSTOM",
        shape: Shape::Grid { rows: 6, cols: 22 },
    },
    Class {
        key: "mouse",
        name: "Razer Chroma mice",
        kind: "mouse",
        zone: "LEDs",
        effect: "CHROMA_CUSTOM2",
        shape: Shape::Grid { rows: 9, cols: 7 },
    },
    Class {
        key: "mousepad",
        name: "Razer Chroma mouse mats",
        kind: "mousepad",
        zone: "LEDs",
        effect: "CHROMA_CUSTOM",
        shape: Shape::Flat(20),
    },
    Class {
        key: "headset",
        name: "Razer Chroma headsets",
        kind: "headset",
        zone: "LEDs",
        effect: "CHROMA_CUSTOM",
        shape: Shape::Flat(5),
    },
    Class {
        key: "keypad",
        name: "Razer Chroma keypads",
        kind: "other",
        zone: "Keys",
        effect: "CHROMA_CUSTOM",
        shape: Shape::Grid { rows: 4, cols: 5 },
    },
    Class {
        key: "chromalink",
        name: "Razer Chroma Link",
        kind: "other",
        zone: "Chroma Link",
        effect: "CHROMA_CUSTOM",
        shape: Shape::Flat(5),
    },
];

fn class(key: &str) -> Option<&'static Class> {
    CLASSES.iter().find(|c| c.key == key)
}

/// The application description posted to start a session.
fn init_body() -> Value {
    json!({
        "title": "Orlum",
        "description": "Orlum RGB lighting controller",
        "author": {
            "name": "Orlum",
            "contact": "Orlum contributors",
        },
        "device_supported": CLASSES.iter().map(|c| c.key).collect::<Vec<_>>(),
        "category": "application",
    })
}

/// A colour as Chroma's `0x00BBGGRR` number.
fn color_value(c: Rgb) -> u32 {
    u32::from(c.r) | (u32::from(c.g) << 8) | (u32::from(c.b) << 16)
}

/// The custom effect of `class` for `colors` (exactly one per LED, rows first).
fn effect_body(class: &Class, colors: &[Rgb]) -> Value {
    let values: Vec<u32> = colors.iter().copied().map(color_value).collect();
    let param = match class.shape {
        Shape::Grid { cols, .. } => Value::from(
            values
                .chunks(cols as usize)
                .map(|row| Value::from(row.to_vec()))
                .collect::<Vec<_>>(),
        ),
        Shape::Flat(_) => Value::from(values),
    };
    json!({ "effect": class.effect, "param": param })
}

fn device(class: &Class) -> BridgeDevice {
    let zone = match class.shape {
        Shape::Grid { rows, cols } => BridgeZone::Matrix {
            name: class.zone.to_owned(),
            rows,
            cols,
        },
        Shape::Flat(leds) => BridgeZone::Linear {
            name: class.zone.to_owned(),
            leds,
        },
    };
    BridgeDevice {
        key: class.key.to_owned(),
        name: class.name.to_owned(),
        vendor: "Razer".to_owned(),
        kind: class.kind.to_owned(),
        model: None,
        usb: None,
        serial: None,
        min_frame_interval_ms: None,
        zones: vec![zone],
    }
}

fn hint(state: BridgeState) -> String {
    spec::spec("chroma", false)
        .and_then(|s| s.hint(state))
        .unwrap_or_default()
}

/// Symbolic name of an `RzErrors.h` code.
fn rz_name(code: i64) -> &'static str {
    match code {
        -1 => "RZRESULT_INVALID",
        0 => "RZRESULT_SUCCESS",
        5 => "RZRESULT_ACCESS_DENIED",
        6 => "RZRESULT_INVALID_HANDLE",
        50 => "RZRESULT_NOT_SUPPORTED",
        87 => "RZRESULT_INVALID_PARAMETER",
        259 => "RZRESULT_NO_MORE_ITEMS",
        1062 => "RZRESULT_SERVICE_NOT_ACTIVE",
        1152 => "RZRESULT_SINGLE_INSTANCE_APP",
        1167 => "RZRESULT_DEVICE_NOT_CONNECTED",
        1168 => "RZRESULT_NOT_FOUND",
        1235 => "RZRESULT_REQUEST_ABORTED",
        1247 => "RZRESULT_ALREADY_INITIALIZED",
        4309 => "RZRESULT_RESOURCE_DISABLED",
        4319 => "RZRESULT_DEVICE_NOT_AVAILABLE",
        5023 => "RZRESULT_NOT_VALID_STATE",
        2_147_500_037 => "RZRESULT_FAILED",
        _ => "unknown code",
    }
}

/// The `result` of an answer, when it has one.
fn result_code(v: &Value) -> Option<i64> {
    v.get("result").and_then(Value::as_i64)
}

/// The error for a failed session start with Chroma code `code`.
fn init_refused(code: i64) -> Error {
    let msg = format!(
        "the Razer Chroma SDK refused the session: {} ({code})",
        rz_name(code)
    );
    match code {
        RZ_SERVICE_NOT_ACTIVE => Error::device_io(msg)
            .with_reason(orlum_core::reason::APP_NOT_RUNNING)
            .with_hint(hint(BridgeState::AppNotRunning)),
        RZ_RESOURCE_DISABLED => Error::device_io(msg)
            .with_reason(orlum_core::reason::SDK_DISABLED)
            .with_hint(hint(BridgeState::SdkDisabled)),
        _ => {
            Error::device_io(msg).with_hint("Restart Razer Synapse; the bridge retries on its own.")
        }
    }
}

/// Read the session URI from the answer to the init request.
fn parse_init(status: u16, body: &Value) -> Result<String> {
    if let Some(code) = result_code(body)
        && code != 0
    {
        return Err(init_refused(code));
    }
    if status != 200 {
        return Err(Error::device_io(format!(
            "the Razer Chroma SDK answered the session request with HTTP {status}"
        ))
        .with_hint("Restart Razer Synapse; the bridge retries on its own."));
    }
    let uri = body.get("uri").and_then(Value::as_str).ok_or_else(|| {
        Error::device_io("the Razer Chroma SDK answered without a session URI")
            .with_hint("Restart Razer Synapse; the bridge retries on its own.")
    })?;
    require_loopback(uri)?;
    Ok(uri.trim_end_matches('/').to_owned())
}

/// Check the answer to a frame, heartbeat or delete.
fn check_reply(what: &str, status: u16, body: &Value) -> Result<()> {
    if let Some(code) = result_code(body)
        && code != 0
    {
        return Err(Error::device_io(format!(
            "the Razer Chroma SDK rejected the {what}: {} ({code})",
            rz_name(code)
        )));
    }
    if status != 200 {
        return Err(Error::device_io(format!(
            "the Razer Chroma SDK answered the {what} with HTTP {status}"
        )));
    }
    Ok(())
}

pub(super) fn make(_opts: &BackendOptions) -> Box<dyn SdkBackend> {
    Box::new(Chroma::new(INIT_URL))
}

struct Chroma {
    http: LocalHttp,
    init_url: String,
    /// URI of the open session.
    session: Option<String>,
    /// Last frame of every class this bridge holds, replayed when the session is renewed.
    held: BTreeMap<&'static str, Vec<Rgb>>,
}

impl Chroma {
    fn new(init_url: &str) -> Self {
        Self {
            http: LocalHttp::default(),
            init_url: init_url.to_owned(),
            session: None,
            held: BTreeMap::new(),
        }
    }

    fn call(&self, method: Method, url: &str, body: Option<&Value>) -> Result<(u16, Value)> {
        let reply = self.http.call(method, url, body)?;
        Ok((reply.status, reply.json()?))
    }

    /// Start a session and wait until its endpoint answers a heartbeat.
    fn open_session(&mut self) -> Result<()> {
        let start = Instant::now();
        let (status, body) = self
            .call(Method::Post, &self.init_url, Some(&init_body()))
            .map_err(|e| {
                if e.reason() == Some(orlum_core::reason::UNREACHABLE) {
                    Error::device_io(
                        "the Razer Chroma SDK service does not answer on localhost:54235",
                    )
                    .with_reason(orlum_core::reason::APP_NOT_RUNNING)
                    .with_hint(
                        "Start Razer Synapse with Chroma (install it from razer.com if it is missing) and keep it running; the bridge retries on its own.",
                    )
                } else {
                    e
                }
            })?;
        let uri = parse_init(status, &body)?;
        self.session = Some(uri);
        loop {
            match self.heartbeat() {
                Ok(()) => return Ok(()),
                Err(e) if start.elapsed() + READY_PAUSE < READY_BUDGET => {
                    tracing::debug!(error = %e, "Chroma session not ready yet");
                    std::thread::sleep(READY_PAUSE);
                }
                Err(e) => {
                    self.close_session();
                    return Err(Error::device_io(format!(
                        "the Razer Chroma SDK session did not come up: {}",
                        e.message()
                    ))
                    .with_hint("Restart Razer Synapse; the bridge retries on its own."));
                }
            }
        }
    }

    fn uri(&self) -> Result<&str> {
        self.session
            .as_deref()
            .ok_or_else(|| Error::device_io("the Razer Chroma session is not open"))
    }

    fn heartbeat(&self) -> Result<()> {
        let url = format!("{}/heartbeat", self.uri()?);
        let (status, body) = self.call(Method::Put, &url, None)?;
        check_reply("heartbeat", status, &body)
    }

    fn send(&self, class: &Class, colors: &[Rgb]) -> Result<()> {
        let url = format!("{}/{}", self.uri()?, class.key);
        let (status, body) = self.call(Method::Put, &url, Some(&effect_body(class, colors)))?;
        check_reply(&format!("{} frame", class.key), status, &body)
    }

    /// Delete the session (best effort).
    fn close_session(&mut self) {
        if let Some(uri) = self.session.take()
            && let Err(e) = self.http.call(Method::Delete, &uri, None)
        {
            tracing::debug!(error = %e, "Chroma session delete failed");
        }
    }
}

impl SdkBackend for Chroma {
    fn name(&self) -> &'static str {
        "chroma"
    }

    fn connect(&mut self) -> Result<()> {
        self.close_session();
        self.held.clear();
        self.open_session()
    }

    fn devices(&mut self) -> Result<Vec<BridgeDevice>> {
        Ok(CLASSES.iter().map(device).collect())
    }

    fn write(&mut self, key: &str, colors: &[Rgb]) -> Result<()> {
        let class =
            class(key).ok_or_else(|| Error::not_found(format!("no Razer Chroma class '{key}'")))?;
        if colors.len() != class.shape.leds() {
            return Err(Error::invalid_params(format!(
                "the Chroma {key} class takes {} colours, got {}",
                class.shape.leds(),
                colors.len()
            )));
        }
        self.send(class, colors)?;
        self.held.insert(class.key, colors.to_vec());
        Ok(())
    }

    fn tick(&mut self) -> Result<()> {
        self.heartbeat()
    }

    fn tick_interval(&self) -> Option<Duration> {
        Some(Duration::from_secs(1))
    }

    fn release(&mut self, key: &str) -> Result<()> {
        if self.held.remove(key).is_none() {
            return Ok(());
        }
        // A new session has never written the released class, so Razer's own lighting
        // shows there again; the classes still held get their last frame again.
        self.close_session();
        self.open_session()?;
        let held: Vec<(&'static str, Vec<Rgb>)> =
            self.held.iter().map(|(k, v)| (*k, v.clone())).collect();
        for (key, colors) in held {
            if let Some(class) = class(key) {
                self.send(class, &colors)?;
            }
        }
        Ok(())
    }

    fn disconnect(&mut self) {
        self.held.clear();
        self.close_session();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::sdk::device::{MAX_LEDS_PER_DEVICE, MAX_NAME_LEN, MAX_ZONE_NAME_LEN, valid_key};
    use crate::sdk::endpoint::fake::FakeServer;

    const RED: Rgb = Rgb::new(255, 0, 0);
    const GREEN: Rgb = Rgb::new(0, 255, 0);
    const BLUE: Rgb = Rgb::new(0, 0, 255);

    #[test]
    fn colours_are_bgr_numbers() {
        assert_eq!(color_value(RED), 255);
        assert_eq!(color_value(GREEN), 65280);
        assert_eq!(color_value(BLUE), 16_711_680);
        assert_eq!(color_value(Rgb::new(255, 255, 0)), 65535);
        assert_eq!(color_value(Rgb::new(255, 255, 255)), 16_777_215);
    }

    #[test]
    fn golden_init_body() {
        let expected: Value = serde_json::from_str(
            r#"{
                "title": "Orlum",
                "description": "Orlum RGB lighting controller",
                "author": { "name": "Orlum", "contact": "Orlum contributors" },
                "device_supported": ["keyboard", "mouse", "mousepad", "headset", "keypad", "chromalink"],
                "category": "application"
            }"#,
        )
        .expect("golden");
        assert_eq!(init_body(), expected);
    }

    #[test]
    fn golden_keyboard_frame() {
        // Rows red, green, blue, yellow, cyan, magenta: the documentation's own example.
        let row_colors = [
            RED,
            GREEN,
            BLUE,
            Rgb::new(255, 255, 0),
            Rgb::new(0, 255, 255),
            Rgb::new(255, 0, 255),
        ];
        let colors: Vec<Rgb> = row_colors
            .iter()
            .flat_map(|c| std::iter::repeat_n(*c, 22))
            .collect();
        let row = |v: u32| vec![v; 22];
        let expected = json!({
            "effect": "CHROMA_CUSTOM",
            "param": [row(255), row(65280), row(16_711_680), row(65535), row(16_776_960), row(16_711_935)],
        });
        assert_eq!(
            effect_body(class("keyboard").expect("kb"), &colors),
            expected
        );
    }

    #[test]
    fn golden_flat_and_mouse_frames() {
        let link: Vec<Rgb> = vec![
            RED,
            GREEN,
            BLUE,
            Rgb::new(255, 255, 0),
            Rgb::new(255, 0, 255),
        ];
        assert_eq!(
            effect_body(class("chromalink").expect("cl"), &link),
            serde_json::from_str::<Value>(
                r#"{ "effect":"CHROMA_CUSTOM", "param":[ 255, 65280, 16711680, 65535, 16711935 ] }"#
            )
            .expect("golden")
        );
        let mouse: Vec<Rgb> = (0..63).map(|i| Rgb::new(i, 0, 0)).collect();
        let body = effect_body(class("mouse").expect("mouse"), &mouse);
        assert_eq!(body["effect"], "CHROMA_CUSTOM2");
        let rows = body["param"].as_array().expect("rows");
        assert_eq!(rows.len(), 9);
        assert!(
            rows.iter()
                .all(|r| r.as_array().is_some_and(|r| r.len() == 7))
        );
        assert_eq!(rows[1][0], 7);
        assert_eq!(rows[8][6], 62);
    }

    #[test]
    fn devices_fit_the_attach_limits() {
        let devices: Vec<BridgeDevice> = CLASSES.iter().map(device).collect();
        let keys: Vec<&str> = devices.iter().map(|d| d.key.as_str()).collect();
        assert_eq!(
            keys,
            [
                "keyboard",
                "mouse",
                "mousepad",
                "headset",
                "keypad",
                "chromalink"
            ]
        );
        let leds: Vec<u64> = devices.iter().map(BridgeDevice::led_count).collect();
        assert_eq!(leds, [132, 63, 20, 5, 20, 5]);
        for d in &devices {
            assert!(valid_key(&d.key));
            assert!(d.name.chars().count() <= MAX_NAME_LEN);
            assert!(d.zones.iter().all(|z| z.name().len() <= MAX_ZONE_NAME_LEN));
            assert!(d.led_count() <= MAX_LEDS_PER_DEVICE);
            assert!(d.kind.parse::<orlum_core::DeviceKind>().is_ok());
        }
    }

    #[test]
    fn init_answers_are_classified() {
        let ok = json!({"sessionid": 1, "uri": "http://localhost:55000/chromasdk"});
        assert_eq!(
            parse_init(200, &ok).expect("ok"),
            "http://localhost:55000/chromasdk"
        );
        let e = parse_init(200, &json!({"result": 1062})).expect_err("not active");
        assert_eq!(e.reason(), Some("app_not_running"));
        assert!(e.message().contains("RZRESULT_SERVICE_NOT_ACTIVE"));
        let e = parse_init(200, &json!({"result": 4309})).expect_err("disabled");
        assert_eq!(e.reason(), Some("sdk_disabled"));
        assert!(e.hint().is_some_and(|h| h.contains("Synapse")));
        let e = parse_init(200, &json!({"result": 87})).expect_err("other");
        assert_eq!(BridgeState::from_reason(e.reason()), BridgeState::Error);
        assert!(parse_init(500, &Value::Null).is_err());
        assert!(parse_init(200, &json!({"sessionid": 1})).is_err());
        // The loopback rule: a session URI elsewhere is refused.
        for bad in [
            "http://192.168.1.2:55000/chromasdk",
            "https://chromasdk.io:54236/razer/chromasdk",
        ] {
            let e = parse_init(200, &json!({"uri": bad})).expect_err(bad);
            assert_eq!(e.reason(), Some("not_loopback"), "{bad}");
        }
    }

    #[test]
    fn missing_service_is_app_not_running_and_quick() {
        // A port nobody listens on, held for the test so no parallel test can take it.
        let closed = crate::test_net::ClosedPort::new();
        let port = closed.port();
        let mut b = Chroma::new(&format!("http://127.0.0.1:{port}/razer/chromasdk"));
        let start = Instant::now();
        let e = b.connect().expect_err("nobody listens");
        assert!(start.elapsed() < Duration::from_secs(5));
        assert_eq!(e.reason(), Some("app_not_running"));
        assert!(e.hint().is_some_and(|h| h.contains("Razer Synapse")));
        b.disconnect();
    }

    /// A fake Chroma service: init answers with a session URI on the same server.
    fn fake_chroma() -> (FakeServer, Arc<Mutex<u32>>) {
        let sessions = Arc::new(Mutex::new(0u32));
        let port = Arc::new(Mutex::new(0u16));
        let (s2, p2) = (Arc::clone(&sessions), Arc::clone(&port));
        let server = FakeServer::start(move |seen| {
            if seen.method == "POST" && seen.path == "/razer/chromasdk" {
                let mut n = s2.lock().expect("lock");
                *n += 1;
                let port = *p2.lock().expect("lock");
                return (
                    200,
                    format!(
                        r#"{{"sessionid": {n}, "uri": "http://localhost:{port}/s{n}/chromasdk"}}"#
                    ),
                );
            }
            if seen.path.ends_with("/heartbeat") {
                return (200, r#"{"tick": 1}"#.into());
            }
            (200, r#"{"result": 0}"#.into())
        });
        *port.lock().expect("lock") = server.port;
        (server, sessions)
    }

    #[test]
    fn session_life_cycle_against_a_fake_service() {
        let (server, sessions) = fake_chroma();
        let mut b = Chroma::new(&format!("{}/razer/chromasdk", server.base()));
        b.connect().expect("connect");
        assert_eq!(b.devices().expect("devices").len(), 6);
        b.write("headset", &[RED; 5]).expect("headset");
        b.write("chromalink", &[BLUE; 5]).expect("link");
        assert!(b.write("headset", &[RED; 4]).is_err());
        assert!(b.write("speaker", &[RED; 5]).is_err());
        b.tick().expect("tick");
        // Releasing one class renews the session and replays the other.
        b.release("headset").expect("release");
        assert_eq!(*sessions.lock().expect("lock"), 2);
        b.disconnect();

        let seen: Vec<(String, String)> = server
            .seen()
            .into_iter()
            .map(|s| (s.method, s.path))
            .collect();
        let expect = |m: &str, p: &str| (m.to_owned(), p.to_owned());
        assert_eq!(
            seen,
            vec![
                expect("POST", "/razer/chromasdk"),
                expect("PUT", "/s1/chromasdk/heartbeat"),
                expect("PUT", "/s1/chromasdk/headset"),
                expect("PUT", "/s1/chromasdk/chromalink"),
                expect("PUT", "/s1/chromasdk/heartbeat"),
                expect("DELETE", "/s1/chromasdk"),
                expect("POST", "/razer/chromasdk"),
                expect("PUT", "/s2/chromasdk/heartbeat"),
                expect("PUT", "/s2/chromasdk/chromalink"),
                expect("DELETE", "/s2/chromasdk"),
            ]
        );
        let all = server.seen();
        assert_eq!(all[0].body, init_body());
        assert_eq!(
            all[2].body,
            json!({"effect": "CHROMA_CUSTOM", "param": [255, 255, 255, 255, 255]})
        );
        assert_eq!(all[8].body, all[3].body);
    }

    #[test]
    fn refused_frame_is_an_error() {
        let port = Arc::new(Mutex::new(0u16));
        let p2 = Arc::clone(&port);
        let server = FakeServer::start(move |seen| {
            if seen.method == "POST" {
                let port = *p2.lock().expect("lock");
                return (
                    200,
                    format!(r#"{{"sessionid": 9, "uri": "http://127.0.0.1:{port}/s"}}"#),
                );
            }
            if seen.path.ends_with("/heartbeat") {
                return (200, r#"{"tick": 1}"#.into());
            }
            (200, r#"{"result": 1167}"#.into())
        });
        *port.lock().expect("lock") = server.port;
        let mut b = Chroma::new(&format!("{}/razer/chromasdk", server.base()));
        b.connect().expect("connect");
        let e = b.write("chromalink", &[RED; 5]).expect_err("refused");
        assert!(e.message().contains("RZRESULT_DEVICE_NOT_CONNECTED"));
        b.disconnect();
    }
}
