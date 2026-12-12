// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! Network light tests: loopback UDP sockets and a fake HTTP client. Nothing leaves 127.0.0.1.

use std::collections::HashMap;
use std::net::UdpSocket;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use lightsmith_core::{DeviceKind, DeviceStatus, Rgb};
use serde_json::{Value, json};

use super::elgato::{self, ElgatoDevice, Family};
use super::govee::{self, GoveeDevice};
use super::http::{JsonHttp, authority};
use super::nanoleaf::{self, NanoleafDevice};
use super::*;
use crate::{Claim, Device, Frame, classify_open_error, find_claim};

fn candidate(vendor: Vendor, host: &str, token: Option<&str>) -> NetLightCandidate {
    let cfg = NetLightConfig {
        enabled: true,
        discovery: false,
        device: vec![NetLightDeviceConfig {
            host: host.to_owned(),
            name: None,
            token: token.map(str::to_owned),
        }],
    };
    LightTable::from_config(vendor, &cfg).snapshot().remove(0)
}

/// A loopback UDP socket. On Windows a socket that has never sent anything may drop the
/// first datagram it receives, so each one first sends a byte to itself and drains it.
fn loopback() -> UdpSocket {
    let s = UdpSocket::bind("127.0.0.1:0").expect("bind loopback");
    s.set_read_timeout(Some(Duration::from_millis(100)))
        .expect("timeout");
    s.send_to(b"p", s.local_addr().unwrap()).expect("prime");
    let _ = drain(&s);
    s.set_read_timeout(Some(Duration::from_millis(300)))
        .expect("timeout");
    s
}

/// Every datagram waiting on `s`, parsed as JSON.
fn drain_json(s: &UdpSocket) -> Vec<Value> {
    drain(s)
        .iter()
        .map(|b| serde_json::from_slice(b).expect("JSON datagram"))
        .collect()
}

fn drain(s: &UdpSocket) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    let mut buf = [0u8; 2048];
    while let Ok(n) = s.recv(&mut buf) {
        out.push(buf[..n].to_vec());
    }
    out
}

#[derive(Default)]
struct FakeHttp {
    gets: HashMap<String, Value>,
    calls: Mutex<Vec<(String, String, Option<Value>)>>,
}

impl FakeHttp {
    fn with(gets: &[(&str, Value)]) -> Arc<Self> {
        Arc::new(Self {
            gets: gets
                .iter()
                .map(|(p, v)| ((*p).to_owned(), v.clone()))
                .collect(),
            calls: Mutex::new(Vec::new()),
        })
    }

    fn calls(&self) -> Vec<(String, String, Option<Value>)> {
        self.calls.lock().unwrap().clone()
    }

    fn puts(&self) -> Vec<Value> {
        self.calls()
            .into_iter()
            .filter(|(m, _, _)| m == "PUT")
            .filter_map(|(_, _, b)| b)
            .collect()
    }
}

impl JsonHttp for FakeHttp {
    fn get(&self, _: Vendor, _: &str, _: u16, path: &str) -> lightsmith_core::Result<Value> {
        self.calls
            .lock()
            .unwrap()
            .push(("GET".into(), path.into(), None));
        self.gets
            .get(path)
            .cloned()
            .ok_or_else(|| lightsmith_core::Error::device_io(format!("no fake for {path}")))
    }

    fn put(
        &self,
        _: Vendor,
        _: &str,
        _: u16,
        path: &str,
        body: &Value,
    ) -> lightsmith_core::Result<Value> {
        self.calls
            .lock()
            .unwrap()
            .push(("PUT".into(), path.into(), Some(body.clone())));
        Ok(Value::Null)
    }
}

// ---- shared ----------------------------------------------------------------------------

#[test]
fn ids_and_authority() {
    let c = candidate(Vendor::Govee, "10.0.0.9", None);
    assert!(c.id.to_string().starts_with("net:0000:0000:h"));
    assert_eq!(c.id, host_id(Vendor::Govee, "10.0.0.9").unwrap());
    assert_ne!(c.id, host_id(Vendor::Elgato, "10.0.0.9").unwrap());
    assert_eq!(
        mac_id("AA:BB:CC:00:11:22").unwrap().to_string(),
        "net:0000:0000:aabbcc001122"
    );
    assert_eq!(authority("10.0.0.2", 9123), "10.0.0.2:9123");
    assert_eq!(authority("10.0.0.2:80", 9123), "10.0.0.2:80");
    assert_eq!(authority("fe80::1", 9123), "[fe80::1]:9123");
    assert_eq!(authority("[fe80::1]:5", 9123), "[fe80::1]:5");
}

#[test]
fn nothing_enabled_means_no_candidates() {
    let notifier: NotifierSlot = Arc::new(Mutex::new(None));
    let lights = Lights::new(
        &LightsConfig::default(),
        &DriverGate::allow_all(),
        &notifier,
    );
    assert!(lights.vendors.is_empty());
    assert!(lights.scan().is_empty());
}

#[test]
fn configured_light_is_gated_by_default() {
    let cfg = LightsConfig {
        govee: NetLightConfig {
            enabled: true,
            discovery: false,
            device: vec![NetLightDeviceConfig {
                host: "10.0.0.7".into(),
                name: None,
                token: None,
            }],
        },
        ..LightsConfig::default()
    };
    let bus = crate::net::bus_with_lights(None, &cfg, &DriverGate::default());
    let cands = bus.scan().unwrap();
    assert_eq!(cands.len(), 1);
    // The net bus has no gate of its own here; the default "verified only" gate applies.
    assert!(
        matches!(find_claim(bus.as_ref(), &cands[0]), Some(Claim::Gated(d)) if d.name() == "govee")
    );
}

#[test]
fn rate_limiter_window() {
    let mut r = RateLimiter::new(10, Duration::from_secs(1));
    let t0 = Instant::now();
    assert!(r.try_take(3, t0));
    assert!(r.try_take(7, t0 + Duration::from_millis(500)));
    assert!(!r.try_take(1, t0 + Duration::from_millis(900)));
    assert!(r.try_take(3, t0 + Duration::from_secs(1)));
    assert!(!r.try_take(1, t0 + Duration::from_millis(1100)));
}

// ---- govee -----------------------------------------------------------------------------

const GOVEE_REPLY: &str = r#"{"msg":{"cmd":"scan","data":{"ip":"192.168.1.23","device":"1F:80:A4:C1:38:E6:F2:5D","sku":"H6008","bleVersionHard":"3.01.01","bleVersionSoft":"1.03.01","wifiVersionHard":"1.00.10","wifiVersionSoft":"1.02.03"}}}"#;

#[test]
fn govee_scan_reply_parsing() {
    let f = govee::parse_scan_reply(GOVEE_REPLY.as_bytes()).expect("parsed");
    assert_eq!(f.host, "192.168.1.23");
    assert_eq!(f.mac, "a4c138e6f25d");
    assert_eq!(f.model.as_deref(), Some("H6008"));
    assert_eq!(
        govee::mac_of_device_id("AA:BB:CC:DD:EE:FF").as_deref(),
        Some("aabbccddeeff")
    );
    assert!(govee::parse_scan_reply(br#"{"msg":{"cmd":"devStatus","data":{}}}"#).is_none());
    assert!(govee::parse_scan_reply(b"not json").is_none());
}

#[test]
fn govee_scan_over_loopback() {
    let device = loopback();
    let target = device.local_addr().unwrap();
    let fake = std::thread::spawn(move || {
        let mut buf = [0u8; 512];
        let (n, from) = device.recv_from(&mut buf).expect("scan request");
        let req: Value = serde_json::from_slice(&buf[..n]).unwrap();
        device.send_to(GOVEE_REPLY.as_bytes(), from).unwrap();
        req
    });
    let scanner = loopback();
    let table = LightTable::from_config(Vendor::Govee, &NetLightConfig::default());
    assert!(govee::scan_once(
        &scanner,
        target,
        &table,
        Duration::from_millis(500)
    ));
    assert_eq!(
        fake.join().unwrap(),
        json!({"msg": {"cmd": "scan", "data": {"account_topic": "reserve"}}})
    );
    let found = table.snapshot();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].id.to_string(), "net:0000:0000:a4c138e6f25d");
    assert_eq!(found[0].host, "192.168.1.23");
    // A second reply for the same device changes nothing.
    assert!(!table.upsert(govee::parse_scan_reply(GOVEE_REPLY.as_bytes()).unwrap()));
}

#[test]
fn govee_colour_commands() {
    let device = loopback();
    let c = candidate(Vendor::Govee, "127.0.0.1", None);
    let mut dev = GoveeDevice::open_at(&c, device.local_addr().unwrap()).unwrap();
    assert_eq!(dev.info().kind, DeviceKind::Light);
    assert_eq!(dev.info().led_count(), 1);

    dev.write_frame(Frame::Rgb(&[Rgb::new(0, 0, 255)])).unwrap();
    let got = drain_json(&device);
    assert_eq!(
        got,
        vec![
            json!({"msg": {"cmd": "turn", "data": {"value": 1}}}),
            json!({"msg": {"cmd": "brightness", "data": {"value": 100}}}),
            json!({"msg": {"cmd": "colorwc", "data": {
                "color": {"r": 0, "g": 0, "b": 255},
                "colorTemInKelvin": 0
            }}}),
        ]
    );

    // Unchanged: nothing sent. A new colour: one colour command. Black: turn off.
    dev.write_frame(Frame::Rgb(&[Rgb::new(0, 0, 255)])).unwrap();
    assert!(drain(&device).is_empty());
    dev.write_frame(Frame::Rgb(&[Rgb::new(255, 0, 0)])).unwrap();
    assert_eq!(
        drain_json(&device),
        vec![govee::colorwc(Rgb::new(255, 0, 0))]
    );
    dev.write_frame(Frame::Rgb(&[Rgb::BLACK])).unwrap();
    assert_eq!(drain_json(&device), vec![govee::turn(false)]);
    dev.write_frame(Frame::Rgb(&[Rgb::new(1, 2, 3)])).unwrap();
    assert_eq!(
        drain_json(&device),
        vec![govee::turn(true), govee::colorwc(Rgb::new(1, 2, 3))]
    );
}

#[test]
fn govee_rate_limit() {
    let device = loopback();
    let c = candidate(Vendor::Govee, "127.0.0.1", None);
    let mut dev = GoveeDevice::open_at(&c, device.local_addr().unwrap()).unwrap();
    let t0 = Instant::now();
    // 3 commands, then one per new colour: 3 + 7 = 10 within the second.
    for i in 0..8u8 {
        dev.apply_at(
            Rgb::new(10 + i, 0, 0),
            t0 + Duration::from_millis(u64::from(i) * 10),
        )
        .unwrap();
    }
    assert_eq!(drain(&device).len(), 10);
    // The 11th command is held back...
    dev.apply_at(Rgb::new(99, 0, 0), t0 + Duration::from_millis(200))
        .unwrap();
    assert!(drain(&device).is_empty());
    // ...and sent by the next re-apply once the window has room.
    dev.apply_at(Rgb::new(99, 0, 0), t0 + Duration::from_millis(1100))
        .unwrap();
    assert_eq!(
        drain_json(&device),
        vec![govee::colorwc(Rgb::new(99, 0, 0))]
    );
}

// ---- elgato ----------------------------------------------------------------------------

fn key_light_http() -> Arc<FakeHttp> {
    FakeHttp::with(&[
        (
            "/elgato/accessory-info",
            json!({"productName": "Elgato Key Light", "hardwareBoardType": 53,
                   "firmwareVersion": "1.0.3", "serialNumber": "TESTSERIAL",
                   "displayName": "", "features": ["lights"]}),
        ),
        (
            "/elgato/lights",
            json!({"numberOfLights": 1, "lights": [{"on": 0, "brightness": 20, "temperature": 200}]}),
        ),
    ])
}

#[test]
fn elgato_key_light() {
    let http = key_light_http();
    let c = candidate(Vendor::Elgato, "10.0.0.3", None);
    let mut dev = ElgatoDevice::open(&c, http.clone()).unwrap();
    assert_eq!(dev.family(), Family::KeyLight);
    assert_eq!(dev.info().kind, DeviceKind::Light);
    assert_eq!(dev.info().name, "Elgato Key Light");
    assert!(http.puts().is_empty(), "open writes nothing");

    let t0 = Instant::now();
    dev.apply_at(Rgb::WHITE, t0).unwrap();
    let white_mired = elgato::nearest_mired(Rgb::WHITE);
    assert!(elgato::MIRED_RANGE.contains(&white_mired) && white_mired < 170);
    dev.apply_at(Rgb::WHITE, t0 + Duration::from_millis(100))
        .unwrap();
    // A dim warm orange: low brightness and the warm end of the range.
    dev.apply_at(Rgb::new(128, 64, 10), t0 + Duration::from_millis(200))
        .unwrap();
    dev.apply_at(Rgb::BLACK, t0 + Duration::from_millis(300))
        .unwrap();
    assert_eq!(
        http.puts(),
        vec![
            json!({"numberOfLights": 1, "lights": [{"on": 1, "brightness": 100, "temperature": white_mired}]}),
            json!({"numberOfLights": 1, "lights": [{"on": 1, "brightness": 50, "temperature": 344}]}),
            json!({"numberOfLights": 1, "lights": [{"on": 0}]}),
        ]
    );
    assert!(
        http.calls()
            .iter()
            .filter(|(m, _, _)| m == "PUT")
            .all(|(_, p, _)| p == "/elgato/lights")
    );
}

#[test]
fn elgato_light_strip() {
    let http = FakeHttp::with(&[
        (
            "/elgato/accessory-info",
            json!({"productName": "Elgato Light Strip", "hardwareBoardType": 70,
                   "displayName": "Desk strip", "macAddress": "3C:6A:9D:00:11:22"}),
        ),
        (
            "/elgato/lights",
            json!({"numberOfLights": 1, "lights": [{"on": 1, "hue": 40.0, "saturation": 70.0, "brightness": 50}]}),
        ),
    ]);
    let c = candidate(Vendor::Elgato, "10.0.0.4", None);
    let mut dev = ElgatoDevice::open(&c, http.clone()).unwrap();
    assert_eq!(dev.family(), Family::LightStrip);
    assert_eq!(dev.info().name, "Desk strip");
    dev.write_frame(Frame::Rgb(&[Rgb::new(0, 0, 255)])).unwrap();
    let t = Instant::now() + Duration::from_millis(150);
    dev.apply_at(Rgb::new(128, 64, 0), t).unwrap();
    dev.apply_at(Rgb::BLACK, t + Duration::from_millis(100))
        .unwrap();
    assert_eq!(
        http.puts(),
        vec![
            json!({"numberOfLights": 1, "lights": [{"on": 1, "hue": 240, "saturation": 100, "brightness": 100}]}),
            json!({"numberOfLights": 1, "lights": [{"on": 1, "hue": 30, "saturation": 100, "brightness": 50}]}),
            json!({"numberOfLights": 1, "lights": [{"on": 0}]}),
        ]
    );
}

// ---- nanoleaf --------------------------------------------------------------------------

#[test]
fn nanoleaf_without_token_is_access_denied() {
    let http = FakeHttp::with(&[]);
    let c = candidate(Vendor::Nanoleaf, "10.0.0.8", None);
    let err = match NanoleafDevice::open(&c, http.clone()) {
        Ok(_) => panic!("opened without a token"),
        Err(e) => e,
    };
    assert_eq!(err.reason(), Some("access_denied"));
    assert_eq!(classify_open_error(&err), Some(DeviceStatus::AccessDenied));
    let hint = err.hint().unwrap_or_default();
    assert!(hint.contains("5 to 7 seconds") && hint.contains("/api/v1/new"));
    assert!(http.calls().is_empty(), "nothing sent without a token");
}

fn nanoleaf_http() -> Arc<FakeHttp> {
    FakeHttp::with(&[
        (
            "/api/v1/tok/",
            json!({"name": "Shapes A1B2", "serialNo": "S0000", "model": "NL42",
                   "firmwareVersion": "9.0.0"}),
        ),
        (
            "/api/v1/tok/panelLayout/layout",
            json!({"numPanels": 4, "sideLength": 134, "positionData": [
                {"panelId": 0, "x": 0, "y": 0, "o": 0, "shapeType": 12},
                {"panelId": 101, "x": 100, "y": 50, "o": 0, "shapeType": 7},
                {"panelId": 202, "x": 216, "y": 50, "o": 60, "shapeType": 7},
                {"panelId": 303, "x": 158, "y": 150, "o": 0, "shapeType": 7}
            ]}),
        ),
    ])
}

#[test]
fn nanoleaf_layout_to_zone() {
    let http = nanoleaf_http();
    let c = candidate(Vendor::Nanoleaf, "127.0.0.1", Some("tok"));
    let sink = loopback();
    let dev =
        NanoleafDevice::open_with(&c, http.clone(), Some(sink.local_addr().unwrap())).unwrap();
    let info = dev.info();
    assert_eq!(info.kind, DeviceKind::Light);
    assert_eq!(info.name, "Shapes A1B2");
    assert_eq!(info.zones.len(), 1);
    let leds = info.zones[0].leds();
    assert_eq!(leds.len(), 3, "the controller is not a light");
    assert_eq!(leds[0].name, "Panel 101");
    assert_eq!((leds[0].local_pos.x, leds[0].local_pos.y), (100.0, 100.0));
    assert_eq!((leds[2].local_pos.x, leds[2].local_pos.y), (158.0, 0.0));
    assert!(http.puts().is_empty(), "open does not switch modes");
}

#[test]
fn nanoleaf_streams_v2_frames() {
    let http = nanoleaf_http();
    let c = candidate(Vendor::Nanoleaf, "127.0.0.1", Some("tok"));
    let sink = loopback();
    let mut dev =
        NanoleafDevice::open_with(&c, http.clone(), Some(sink.local_addr().unwrap())).unwrap();
    let frame = [Rgb::new(255, 0, 0), Rgb::new(0, 255, 0), Rgb::new(1, 2, 3)];
    dev.write_frame(Frame::Rgb(&frame)).unwrap();
    dev.write_frame(Frame::Rgb(&frame)).unwrap();
    let packets = drain(&sink);
    let expected: Vec<u8> = vec![
        0x00, 0x03, // panel count
        0x00, 0x65, 255, 0, 0, 0, 0x00, 0x00, // 101
        0x00, 0xCA, 0, 255, 0, 0, 0x00, 0x00, // 202
        0x01, 0x2F, 1, 2, 3, 0, 0x00, 0x00, // 303
    ];
    assert_eq!(packets, vec![expected.clone(), expected]);
    let puts: Vec<_> = http
        .calls()
        .into_iter()
        .filter(|(m, _, _)| m == "PUT")
        .collect();
    assert_eq!(puts.len(), 1, "extControl is enabled once");
    assert_eq!(puts[0].1, "/api/v1/tok/effects");
    assert_eq!(
        puts[0].2,
        Some(
            json!({"write": {"command": "display", "animType": "extControl", "extControlVersion": "v2"}})
        )
    );
    dev.close().unwrap();
    assert!(drain(&sink).is_empty());
    assert_eq!(http.calls().len(), 3, "close sends nothing");
}

#[test]
fn nanoleaf_encode_v2() {
    assert_eq!(
        nanoleaf::encode_v2(&[(0x1234, Rgb::new(9, 8, 7))], 5),
        vec![0, 1, 0x12, 0x34, 9, 8, 7, 0, 0, 5]
    );
}
