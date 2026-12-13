// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! Tests of the round 3 network lights (LIFX, WiZ, Yeelight, Kasa, Twinkly): golden bytes and
//! JSON, and lifecycles against in-process fakes. Nothing leaves 127.0.0.1.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use lightsmith_core::{DeviceKind, DeviceStatus, Rgb, Rgbw};
use serde_json::{Value, json};

use super::kasa::{self, KasaDevice, Kind};
use super::lifx::{self, Hsbk, Layout, LifxDevice, msg};
use super::twinkly::{self, RtVersion, TwinklyDevice, TwinklyHttp};
use super::wiz::{self, WizDevice};
use super::yeelight::{self, YeelightDevice};
use super::*;
use crate::test_net::ClosedPort;
use crate::{Claim, Device, Frame, classify_open_error, find_claim};

fn candidate(vendor: Vendor, host: &str) -> NetLightCandidate {
    let cfg = NetLightConfig {
        enabled: true,
        discovery: false,
        device: vec![NetLightDeviceConfig {
            host: host.to_owned(),
            name: None,
            token: None,
        }],
    };
    LightTable::from_config(vendor, &cfg).snapshot().remove(0)
}

/// A loopback UDP socket, primed (Windows may drop the first datagram of a fresh socket).
fn loopback() -> UdpSocket {
    let s = UdpSocket::bind("127.0.0.1:0").expect("bind loopback");
    s.set_read_timeout(Some(Duration::from_secs(1)))
        .expect("timeout");
    s.send_to(b"p", s.local_addr().unwrap()).expect("prime");
    let mut buf = [0u8; 8];
    let _ = s.recv(&mut buf);
    s.set_read_timeout(Some(Duration::from_millis(300)))
        .expect("timeout");
    s
}

fn drain(s: &UdpSocket) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    let mut buf = [0u8; 4096];
    while let Ok(n) = s.recv(&mut buf) {
        out.push(buf[..n].to_vec());
    }
    out
}

/// A 127.0.0.1 UDP socket that never answers, like a host that is down. It stays bound for
/// the test, so no test running in parallel can take its port and see the datagrams.
fn dead_udp() -> UdpSocket {
    UdpSocket::bind("127.0.0.1:0").unwrap()
}

/// Serve UDP requests on `sock` with `reply` until `n` requests were answered or it idles.
fn udp_fake(
    sock: UdpSocket,
    n: usize,
    reply: impl Fn(&[u8]) -> Option<Vec<u8>> + Send + 'static,
) -> std::thread::JoinHandle<Vec<Vec<u8>>> {
    std::thread::spawn(move || {
        sock.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        let mut seen = Vec::new();
        let mut buf = [0u8; 4096];
        while seen.len() < n {
            let Ok((len, from)) = sock.recv_from(&mut buf) else {
                break;
            };
            let req = buf[..len].to_vec();
            if let Some(r) = reply(&req) {
                sock.send_to(&r, from).unwrap();
            }
            seen.push(req);
        }
        seen
    })
}

// ---- shared ----------------------------------------------------------------------------

#[test]
fn disabled_sections_open_nothing() {
    let notifier: NotifierSlot = Arc::new(Mutex::new(None));
    let section = NetLightConfig {
        enabled: false,
        discovery: true,
        device: vec![NetLightDeviceConfig {
            host: "10.0.0.9".into(),
            name: None,
            token: None,
        }],
    };
    let cfg = LightsConfig {
        lifx: section.clone(),
        wiz: section.clone(),
        yeelight: section.clone(),
        kasa: section.clone(),
        twinkly: section,
        ..LightsConfig::default()
    };
    assert!(!cfg.any_enabled());
    let lights = Lights::new(&cfg, &DriverGate::allow_all(), &notifier);
    assert!(lights.vendors.is_empty(), "no table, no discovery socket");
    assert!(lights.scan().is_empty());
}

#[test]
fn enabled_but_gated_is_listed_without_traffic() {
    let notifier: NotifierSlot = Arc::new(Mutex::new(None));
    let cfg = LightsConfig {
        wiz: NetLightConfig {
            enabled: true,
            discovery: true,
            device: vec![NetLightDeviceConfig {
                host: "10.0.0.8".into(),
                name: None,
                token: None,
            }],
        },
        ..LightsConfig::default()
    };
    let lights = Lights::new(&cfg, &DriverGate::default(), &notifier);
    assert_eq!(lights.vendors.len(), 1);
    assert!(
        lights.vendors[0]._discovery.is_none(),
        "gated: no discovery"
    );
    let bus = crate::net::bus_with_lights(None, &cfg, &DriverGate::default());
    let cands = bus.scan().unwrap();
    assert_eq!(cands.len(), 1);
    assert!(
        matches!(find_claim(bus.as_ref(), &cands[0]), Some(Claim::Gated(d)) if d.name() == "wiz")
    );
}

#[test]
fn section_names() {
    let mut cfg = LightsConfig::default();
    for name in LightsConfig::LAN_SECTIONS {
        cfg.section_mut(name).unwrap().enabled = true;
    }
    assert!(cfg.section_mut("hue-nope").is_none());
    let names: Vec<&str> = cfg
        .sections()
        .iter()
        .filter(|(_, c)| c.enabled)
        .map(|(v, _)| v.name())
        .collect();
    assert_eq!(names, LightsConfig::LAN_SECTIONS);
}

// ---- lifx ------------------------------------------------------------------------------

const MAC: [u8; 8] = [0xd0, 0x73, 0xd5, 0x01, 0x02, 0x03, 0, 0];

#[test]
fn lifx_set_color_golden() {
    let h = lifx::Header::to(MAC, msg::SET_COLOR, 5, false);
    let bytes = lifx::encode(
        &h,
        &lifx::set_color_payload(lifx::rgb_to_hsbk(Rgb::new(255, 0, 0)), 0),
    );
    #[rustfmt::skip]
    let expected: Vec<u8> = vec![
        0x31, 0x00,             // size 49
        0x00, 0x14,             // protocol 1024, addressable, not tagged
        0x01, 0x00, 0x53, 0x4C, // source
        0xd0, 0x73, 0xd5, 0x01, 0x02, 0x03, 0x00, 0x00, // target
        0, 0, 0, 0, 0, 0,       // reserved
        0x00,                   // no ack, no response
        0x05,                   // sequence
        0, 0, 0, 0, 0, 0, 0, 0, // reserved
        0x66, 0x00,             // type 102
        0x00, 0x00,             // reserved
        0x00,                   // reserved
        0x00, 0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xAC, 0x0D, // H S B K
        0x00, 0x00, 0x00, 0x00, // duration
    ];
    assert_eq!(bytes, expected);
    let (back, payload) = lifx::decode(&bytes).unwrap();
    assert_eq!(back, h);
    assert_eq!(payload.len(), 13);
}

#[test]
fn lifx_get_service_golden() {
    let bytes = lifx::get_service();
    assert_eq!(bytes.len(), 36);
    assert_eq!(&bytes[0..4], &[0x24, 0x00, 0x00, 0x34], "tagged broadcast");
    assert_eq!(&bytes[8..16], &[0; 8]);
    assert_eq!(bytes[22], 0x01, "res_required");
    assert_eq!(&bytes[32..34], &[0x02, 0x00]);
}

#[test]
fn lifx_payload_sizes() {
    let zones = lifx::set_extended_color_zones_payload(82, &[Hsbk::default(); 3], true);
    assert_eq!(zones.len(), 664);
    assert_eq!(&zones[..8], &[0, 0, 0, 0, 1, 82, 0, 3]);
    let set64 = lifx::set64_payload(2, 8, &[Hsbk::default(); 64]);
    assert_eq!(set64.len(), 522);
    assert_eq!(&set64[..6], &[2, 1, 0, 0, 0, 8]);
    let h = lifx::Header::to(MAC, msg::SET_64, 0, false);
    assert_eq!(lifx::encode(&h, &set64).len(), 558);
    assert_eq!(lifx::set_power_payload(true), vec![0xFF, 0xFF]);
}

#[test]
fn lifx_hsbk_conversion() {
    let k = lifx::KELVIN;
    let hsbk = |hue, saturation, brightness| Hsbk {
        hue,
        saturation,
        brightness,
        kelvin: k,
    };
    assert_eq!(
        lifx::rgb_to_hsbk(Rgb::new(255, 0, 0)),
        hsbk(0, 65535, 65535)
    );
    assert_eq!(
        lifx::rgb_to_hsbk(Rgb::new(0, 255, 0)),
        hsbk(21845, 65535, 65535)
    );
    assert_eq!(
        lifx::rgb_to_hsbk(Rgb::new(0, 0, 255)),
        hsbk(43691, 65535, 65535)
    );
    assert_eq!(lifx::rgb_to_hsbk(Rgb::WHITE), hsbk(0, 0, 65535));
    assert_eq!(lifx::rgb_to_hsbk(Rgb::BLACK), hsbk(0, 0, 0));
    assert_eq!(
        lifx::rgb_to_hsbk(Rgb::new(128, 64, 0)),
        hsbk(5461, 65535, 32896)
    );
}

#[test]
fn lifx_device_chain_parsing() {
    let mut p = vec![0u8; 882];
    for (i, (w, h)) in [(8u8, 8u8), (5, 6)].iter().enumerate() {
        p[1 + i * 55 + 16] = *w;
        p[1 + i * 55 + 17] = *h;
    }
    p[881] = 2;
    assert_eq!(
        lifx::parse_device_chain(&p).unwrap(),
        vec![
            lifx::Tile {
                width: 8,
                height: 8
            },
            lifx::Tile {
                width: 5,
                height: 6
            }
        ]
    );
}

/// A LIFX strip with 3 extended zones.
fn lifx_fake_reply(req: &[u8]) -> Option<Vec<u8>> {
    let (h, _) = lifx::decode(req)?;
    if !h.res_required {
        return None;
    }
    let reply = |t: u16, p: &[u8]| {
        let mut rh = lifx::Header::to(MAC, t, h.sequence, false);
        rh.source = h.source;
        Some(lifx::encode(&rh, p))
    };
    match h.msg_type {
        msg::GET_VERSION => reply(msg::STATE_VERSION, &[1, 0, 0, 0, 38, 0, 0, 0, 0, 0, 0, 0]),
        msg::GET_LABEL => {
            let mut label = [0u8; 32];
            label[..4].copy_from_slice(b"Desk");
            reply(msg::STATE_LABEL, &label)
        }
        msg::GET_DEVICE_CHAIN => reply(msg::STATE_UNHANDLED, &msg::GET_DEVICE_CHAIN.to_le_bytes()),
        msg::GET_EXTENDED_COLOR_ZONES => {
            let mut p = vec![3, 0, 0, 0, 3];
            p.resize(661, 0);
            reply(msg::STATE_EXTENDED_COLOR_ZONES, &p)
        }
        _ => None,
    }
}

#[test]
fn lifx_strip_lifecycle() {
    let fake = loopback();
    let addr = fake.local_addr().unwrap();
    let server = udp_fake(fake.try_clone().unwrap(), 4, lifx_fake_reply);
    let c = candidate(Vendor::Lifx, "127.0.0.1");
    let timing = lifx::Timing {
        tries: 2,
        timeout: Duration::from_millis(500),
    };
    let mut dev = LifxDevice::open_at(&c, addr, timing).unwrap();
    let probes = server.join().unwrap();
    assert_eq!(probes.len(), 4);
    let first = lifx::decode(&probes[0]).unwrap().0;
    assert!(
        first.tagged && first.target == [0; 8],
        "target unknown at first"
    );
    let later = lifx::decode(&probes[1]).unwrap().0;
    assert!(
        !later.tagged && later.target == MAC,
        "then addressed to the MAC"
    );

    assert_eq!(dev.layout(), &Layout::Strip { zones: 3 });
    assert_eq!(dev.info().name, "Desk");
    assert_eq!(dev.info().led_count(), 3);
    assert_eq!(dev.info().serial.as_deref(), Some("d073d5010203"));

    let frame = [
        Rgb::new(255, 0, 0),
        Rgb::new(0, 255, 0),
        Rgb::new(0, 0, 255),
    ];
    dev.write_frame(Frame::Rgb(&frame)).unwrap();
    let sent = drain(&fake);
    assert_eq!(sent.len(), 2);
    let (h0, p0) = lifx::decode(&sent[0]).unwrap();
    assert_eq!((h0.msg_type, p0), (msg::SET_POWER, &[0xFF, 0xFF][..]));
    let (h1, p1) = lifx::decode(&sent[1]).unwrap();
    assert_eq!(h1.msg_type, msg::SET_EXTENDED_COLOR_ZONES);
    assert_eq!(h1.target, MAC);
    assert_eq!(&p1[..8], &[0, 0, 0, 0, 1, 0, 0, 3]);
    assert_eq!(&p1[8..16], &[0, 0, 0xFF, 0xFF, 0xFF, 0xFF, 0xAC, 0x0D]);
    assert_eq!(&p1[16..18], &21845u16.to_le_bytes());
    // Unchanged frame: nothing.
    dev.write_frame(Frame::Rgb(&frame)).unwrap();
    assert!(drain(&fake).is_empty());
}

#[test]
fn lifx_bulb_rate_limit() {
    let fake = loopback();
    let addr = fake.local_addr().unwrap();
    let server = udp_fake(fake.try_clone().unwrap(), 4, |req| {
        let (h, _) = lifx::decode(req)?;
        match h.msg_type {
            msg::GET_EXTENDED_COLOR_ZONES | msg::GET_DEVICE_CHAIN => {
                let mut rh = lifx::Header::to(MAC, msg::STATE_UNHANDLED, h.sequence, false);
                rh.source = h.source;
                Some(lifx::encode(&rh, &h.msg_type.to_le_bytes()))
            }
            _ => lifx_fake_reply(req),
        }
    });
    let c = candidate(Vendor::Lifx, "127.0.0.1");
    let timing = lifx::Timing {
        tries: 2,
        timeout: Duration::from_millis(500),
    };
    let mut dev = LifxDevice::open_at(&c, addr, timing).unwrap();
    server.join().unwrap();
    assert_eq!(dev.layout(), &Layout::Bulb);
    let t0 = Instant::now();
    // Power + colour, then 18 colours: 20 messages within the second.
    for i in 0..19u8 {
        dev.apply_at(
            &[Rgb::new(i, 0, 0)],
            t0 + Duration::from_millis(u64::from(i)),
        )
        .unwrap();
    }
    assert_eq!(drain(&fake).len(), 20);
    dev.apply_at(&[Rgb::new(99, 0, 0)], t0 + Duration::from_millis(500))
        .unwrap();
    assert!(drain(&fake).is_empty(), "21st message held back");
    dev.apply_at(&[Rgb::new(99, 0, 0)], t0 + Duration::from_millis(1001))
        .unwrap();
    let sent = drain(&fake);
    assert_eq!(sent.len(), 1);
    assert_eq!(lifx::decode(&sent[0]).unwrap().0.msg_type, msg::SET_COLOR);
}

#[test]
fn lifx_host_down_is_offline_quickly() {
    let c = candidate(Vendor::Lifx, "127.0.0.1");
    let timing = lifx::Timing {
        tries: 2,
        timeout: Duration::from_millis(100),
    };
    let dead = dead_udp();
    let t0 = Instant::now();
    let err = match LifxDevice::open_at(&c, dead.local_addr().unwrap(), timing) {
        Ok(_) => panic!("opened a dead host"),
        Err(e) => e,
    };
    assert!(t0.elapsed() < Duration::from_secs(2));
    assert_eq!(classify_open_error(&err), Some(DeviceStatus::Offline));
}

// ---- wiz -------------------------------------------------------------------------------

#[test]
fn wiz_golden_json() {
    assert_eq!(
        wiz::set_pilot(Rgb::new(255, 0, 0)),
        json!({"method": "setPilot", "params": {
            "state": true, "r": 255, "g": 0, "b": 0, "c": 0, "w": 0, "dimming": 100}})
    );
    assert_eq!(
        wiz::set_pilot(Rgb::new(128, 64, 0)),
        json!({"method": "setPilot", "params": {
            "state": true, "r": 255, "g": 128, "b": 0, "c": 0, "w": 0, "dimming": 50}})
    );
    assert_eq!(
        wiz::set_pilot(Rgb::new(10, 0, 0))["params"]["dimming"],
        json!(10)
    );
    assert_eq!(
        wiz::set_pilot(Rgb::BLACK),
        json!({"method": "setPilot", "params": {"state": false}})
    );
    assert_eq!(
        wiz::get_system_config(),
        json!({"method": "getSystemConfig", "params": {}})
    );
    assert_eq!(
        wiz::registration(),
        json!({"method": "registration", "params": {
            "phoneMac": "AAAAAAAAAAAA", "register": false, "phoneIp": "1.2.3.4", "id": "1"}})
    );
    let from: SocketAddr = "192.168.1.30:38899".parse().unwrap();
    let f = wiz::parse_registration(
        br#"{"method":"registration","env":"pro","result":{"mac":"a8bb50a4f94d","success":true}}"#,
        from,
    )
    .unwrap();
    assert_eq!(
        (f.host.as_str(), f.mac.as_str()),
        ("192.168.1.30", "a8bb50a4f94d")
    );
}

#[test]
fn wiz_lifecycle() {
    let fake = loopback();
    let addr = fake.local_addr().unwrap();
    let server = udp_fake(fake.try_clone().unwrap(), 1, |req| {
        let v: Value = serde_json::from_slice(req).ok()?;
        (v["method"] == "getSystemConfig").then(|| {
            br#"{"method":"getSystemConfig","env":"pro","result":{"mac":"a8bb50a4f94d","moduleName":"ESP01_SHRGB1C_31","fwVersion":"1.22.0"}}"#.to_vec()
        })
    });
    let c = candidate(Vendor::Wiz, "127.0.0.1");
    let mut dev = WizDevice::open_at(&c, addr, 2, Duration::from_millis(500)).unwrap();
    server.join().unwrap();
    assert_eq!(dev.info().kind, DeviceKind::Light);
    assert_eq!(dev.info().model.as_deref(), Some("ESP01_SHRGB1C_31"));
    assert_eq!(dev.info().firmware_version.as_deref(), Some("1.22.0"));
    dev.write_frame(Frame::Rgb(&[Rgb::new(0, 0, 255)])).unwrap();
    let sent: Vec<Value> = drain(&fake)
        .iter()
        .map(|b| serde_json::from_slice(b).unwrap())
        .collect();
    assert_eq!(sent, vec![wiz::set_pilot(Rgb::new(0, 0, 255))]);
    // Ten per second.
    let t0 = Instant::now() + Duration::from_secs(5);
    for i in 0..11u8 {
        dev.apply_at(
            Rgb::new(i + 1, 0, 0),
            t0 + Duration::from_millis(u64::from(i)),
        )
        .unwrap();
    }
    assert_eq!(drain(&fake).len(), 10);
}

#[test]
fn wiz_host_down_is_offline() {
    let c = candidate(Vendor::Wiz, "127.0.0.1");
    let dead = dead_udp();
    let addr = dead.local_addr().unwrap();
    let err = match WizDevice::open_at(&c, addr, 1, Duration::from_millis(100)) {
        Ok(_) => panic!("opened a dead host"),
        Err(e) => e,
    };
    assert_eq!(classify_open_error(&err), Some(DeviceStatus::Offline));
}

// ---- kasa ------------------------------------------------------------------------------

#[test]
fn kasa_cipher_vector() {
    let req = kasa::get_sysinfo().to_string();
    assert_eq!(req, r#"{"system":{"get_sysinfo":{}}}"#);
    #[rustfmt::skip]
    let cipher: [u8; 29] = [
        0xd0, 0xf2, 0x81, 0xf8, 0x8b, 0xff, 0x9a, 0xf7, 0xd5, 0xef, 0x94, 0xb6, 0xd1, 0xb4,
        0xc0, 0x9f, 0xec, 0x95, 0xe6, 0x8f, 0xe1, 0x87, 0xe8, 0xca, 0xf0, 0x8b, 0xf6, 0x8b,
        0xf6,
    ];
    assert_eq!(kasa::encrypt(req.as_bytes()), cipher);
    assert_eq!(kasa::decrypt(&cipher), req.as_bytes());
    let framed = kasa::frame_tcp(&req);
    assert_eq!(&framed[..4], &[0, 0, 0, 29]);
    assert_eq!(&framed[4..], &cipher);
    assert_eq!(kasa::encrypt(b"A"), vec![0xEA]);
}

#[test]
fn kasa_golden_json() {
    assert_eq!(
        kasa::light_state(Kind::Bulb, Rgb::new(255, 0, 0)),
        json!({"smartlife.iot.smartbulb.lightingservice": {"transition_light_state": {
            "on_off": 1, "hue": 0, "saturation": 100, "brightness": 100,
            "color_temp": 0, "ignore_default": 1, "transition_period": 0}}})
    );
    assert_eq!(
        kasa::light_state(Kind::Strip, Rgb::new(0, 0, 128)),
        json!({"smartlife.iot.lightStrip": {"set_light_state": {
            "on_off": 1, "hue": 240, "saturation": 100, "brightness": 50,
            "color_temp": 0, "transition": 0}}})
    );
    assert_eq!(
        kasa::light_state(Kind::Bulb, Rgb::BLACK),
        json!({"smartlife.iot.smartbulb.lightingservice": {"transition_light_state": {
            "on_off": 0, "transition_period": 0}}})
    );
    assert_eq!(
        kasa::light_state(Kind::Strip, Rgb::BLACK),
        json!({"smartlife.iot.lightStrip": {"set_light_state": {"on_off": 0, "transition": 0}}})
    );
    assert_eq!(kasa::kasa_hsv(Rgb::new(1, 0, 0)), (0, 100, 1));
}

fn kasa_bulb_sysinfo() -> Value {
    json!({"system": {"get_sysinfo": {
        "sw_ver": "1.8.11 Build 191113 Rel.105336", "model": "KL130(EU)",
        "mic_type": "IOT.SMARTBULB", "mic_mac": "50C7BF000102", "alias": "Lamp",
        "is_color": 1, "err_code": 0
    }}})
}

#[test]
fn kasa_sysinfo_parsing() {
    let b = kasa::parse_sysinfo(&kasa_bulb_sysinfo()).unwrap();
    assert_eq!(b.kind, Some(Kind::Bulb));
    assert!(b.is_color);
    assert_eq!(b.mac.as_deref(), Some("50c7bf000102"));
    let strip = kasa::parse_sysinfo(&json!({"system": {"get_sysinfo": {
        "model": "KL430(US)", "mic_type": "IOT.SMARTBULB", "mic_mac": "50C7BF000103",
        "is_color": 1, "length": 16
    }}}))
    .unwrap();
    assert_eq!(strip.kind, Some(Kind::Strip));
    let plug = kasa::parse_sysinfo(&json!({"system": {"get_sysinfo": {
        "model": "HS100(EU)", "type": "IOT.SMARTPLUGSWITCH", "mac": "50:C7:BF:00:01:04"
    }}}))
    .unwrap();
    assert_eq!(plug.kind, None);
    let from: SocketAddr = "192.168.1.40:9999".parse().unwrap();
    let found = kasa::parse_discovery(
        &kasa::encrypt(kasa_bulb_sysinfo().to_string().as_bytes()),
        from,
    )
    .unwrap();
    assert_eq!(found.host, "192.168.1.40");
    assert_eq!(found.name.as_deref(), Some("Lamp"));
}

fn kasa_read(s: &mut TcpStream) -> Option<Value> {
    let mut len = [0u8; 4];
    s.read_exact(&mut len).ok()?;
    let mut body = vec![0u8; u32::from_be_bytes(len) as usize];
    s.read_exact(&mut body).ok()?;
    serde_json::from_slice(&kasa::decrypt(&body)).ok()
}

#[test]
fn kasa_lifecycle() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    // The fake answers until the client closes the connection, and only then closes its
    // own end and the listener: closing right after a reply can reset the connection before
    // the client has read that reply (seen on Windows loopback), and the client's reconnect
    // would then find the listener gone.
    let server = std::thread::spawn(move || {
        let (mut s, _) = listener.accept().unwrap();
        s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        let mut seen = Vec::new();
        while let Some(req) = kasa_read(&mut s) {
            let reply = if req.get("system").is_some() {
                kasa_bulb_sysinfo()
            } else {
                json!({"smartlife.iot.smartbulb.lightingservice":
                    {"transition_light_state": {"err_code": 0}}})
            };
            s.write_all(&kasa::frame_tcp(&reply.to_string())).unwrap();
            seen.push(req);
        }
        seen
    });
    let c = candidate(Vendor::Kasa, "127.0.0.1");
    let mut dev = KasaDevice::open_at(&c, addr).unwrap();
    assert_eq!(dev.info().name, "Lamp");
    assert_eq!(dev.info().vendor, "TP-Link");
    dev.write_frame(Frame::Rgb(&[Rgb::new(255, 0, 0)])).unwrap();
    dev.write_frame(Frame::Rgb(&[Rgb::new(255, 0, 0)])).unwrap();
    dev.write_frame(Frame::Rgb(&[Rgb::BLACK])).unwrap();
    // Every reply was read, so closing now leaves nothing unread on either end.
    drop(dev);
    let seen = server.join().unwrap();
    assert_eq!(
        seen,
        vec![
            kasa::get_sysinfo(),
            kasa::light_state(Kind::Bulb, Rgb::new(255, 0, 0)),
            kasa::light_state(Kind::Bulb, Rgb::BLACK),
        ]
    );
}

#[test]
fn kasa_refused_port_is_unsupported_klap() {
    // A loopback port with no listener refuses the connection, as KLAP-only firmware does.
    let closed = ClosedPort::new();
    let c = candidate(Vendor::Kasa, "127.0.0.1");
    let err = match KasaDevice::open_at(&c, closed.addr()) {
        Ok(_) => panic!("opened a closed port"),
        Err(e) => e,
    };
    assert_eq!(classify_open_error(&err), Some(DeviceStatus::Unsupported));
    let hint = err.hint().unwrap_or_default();
    assert!(hint.contains("KLAP") && hint.contains("account"), "{hint}");
}

// ---- yeelight --------------------------------------------------------------------------

#[test]
fn yeelight_golden_lines() {
    assert_eq!(
        yeelight::command(1, "set_rgb", json!([16_711_680, "sudden", 30])),
        "{\"id\":1,\"method\":\"set_rgb\",\"params\":[16711680,\"sudden\",30]}\r\n"
    );
    assert_eq!(
        yeelight::command(7, "set_music", json!([1, "192.168.0.2", 54321])),
        "{\"id\":7,\"method\":\"set_music\",\"params\":[1,\"192.168.0.2\",54321]}\r\n"
    );
    assert_eq!(
        yeelight::search_request(),
        "M-SEARCH * HTTP/1.1\r\nHOST: 239.255.255.250:1982\r\nMAN: \"ssdp:discover\"\r\nST: wifi_bulb\r\n"
    );
    assert_eq!(
        yeelight::split_brightness(Rgb::new(128, 0, 64)),
        (0xFF_0080, 50)
    );
    assert_eq!(
        yeelight::split_brightness(Rgb::new(1, 1, 1)),
        (0xFF_FFFF, 1)
    );
}

#[test]
fn yeelight_search_reply_parsing() {
    let reply = "HTTP/1.1 200 OK\r\nCache-Control: max-age=3600\r\nDate: \r\nExt: \r\n\
                 Location: yeelight://192.168.1.239:55443\r\nServer: POSIX UPnP/1.0 YGLC/1\r\n\
                 id: 0x000000000015243f\r\nmodel: color\r\nfw_ver: 18\r\n\
                 support: get_prop set_power set_rgb\r\npower: on\r\nname: my_bulb\r\n";
    let from: SocketAddr = "192.168.1.239:1982".parse().unwrap();
    let f = yeelight::parse_search_reply(reply.as_bytes(), from).unwrap();
    assert_eq!(f.host, "192.168.1.239");
    assert_eq!(f.mac, "00000015243f");
    assert_eq!(f.model.as_deref(), Some("color"));
    assert_eq!(f.name.as_deref(), Some("my_bulb"));
    assert!(yeelight::parse_search_reply(b"M-SEARCH * HTTP/1.1\r\n", from).is_none());
}

/// A fake bulb's end of a connection, read line by line.
fn line_reader(s: TcpStream) -> BufReader<TcpStream> {
    s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
    BufReader::new(s)
}

/// The next `n` JSON lines (fewer if the connection ends or the read times out).
fn read_n(r: &mut BufReader<TcpStream>, n: usize) -> Vec<Value> {
    r.lines()
        .take(n)
        .map_while(std::result::Result::ok)
        .map(|l| serde_json::from_str(&l).unwrap())
        .collect()
}

/// Every further JSON line until the client closes the connection. The fakes never close
/// first, and the tests close the client only once the fake has read what it expects:
/// closing with data the peer has not read yet can reset the connection on Windows loopback
/// and lose that data.
fn read_rest(r: &mut BufReader<TcpStream>) -> Vec<Value> {
    read_n(r, usize::MAX)
}

#[test]
fn yeelight_music_mode_lifecycle() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let (read_tx, read_rx) = std::sync::mpsc::channel();
    let server = std::thread::spawn(move || {
        let mut control = line_reader(listener.accept().unwrap().0);
        let set_music = read_n(&mut control, 1).remove(0);
        assert_eq!(set_music["method"], "set_music");
        let p = &set_music["params"];
        assert_eq!(p[0], 1);
        let back: SocketAddr = format!("{}:{}", p[1].as_str().unwrap(), p[2])
            .parse()
            .unwrap();
        let mut music = line_reader(TcpStream::connect(back).unwrap());
        read_tx.send(read_n(&mut music, 4)).unwrap();
        (read_rest(&mut control), read_rest(&mut music))
    });
    let c = candidate(Vendor::Yeelight, "127.0.0.1");
    let mut dev = YeelightDevice::open_at(&c, addr, Duration::from_secs(2)).unwrap();
    assert!(dev.music_mode());
    assert_eq!(
        dev.info().min_frame_interval,
        yeelight::MUSIC_FRAME_INTERVAL
    );
    let t0 = Instant::now();
    dev.apply_at(Rgb::new(255, 0, 0), t0).unwrap();
    // No quota in music mode: the next frame goes out at once.
    dev.apply_at(Rgb::new(0, 255, 0), t0 + Duration::from_millis(50))
        .unwrap();
    let lines = read_rx
        .recv_timeout(Duration::from_secs(5))
        .expect("fake read the music lines");
    drop(dev);
    let (control_rest, music_rest) = server.join().unwrap();
    assert!(control_rest.is_empty(), "{control_rest:?}");
    assert!(music_rest.is_empty(), "{music_rest:?}");
    let methods: Vec<&str> = lines
        .iter()
        .map(|l| l["method"].as_str().unwrap())
        .collect();
    assert_eq!(methods, ["set_power", "set_rgb", "set_bright", "set_rgb"]);
    assert_eq!(lines[0]["params"], json!(["on", "sudden", 30, 2]));
    assert_eq!(lines[1]["params"], json!([0xFF_0000, "sudden", 30]));
    assert_eq!(lines[3]["params"], json!([0x00_FF00, "sudden", 30]));
}

#[test]
fn yeelight_without_music_mode_sends_one_colour_per_second() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let (read_tx, read_rx) = std::sync::mpsc::channel();
    let server = std::thread::spawn(move || {
        let mut control = line_reader(listener.accept().unwrap().0);
        // Refuses music mode by never connecting back.
        read_tx.send(read_n(&mut control, 5)).unwrap();
        read_rest(&mut control)
    });
    let c = candidate(Vendor::Yeelight, "127.0.0.1");
    let mut dev = YeelightDevice::open_at(&c, addr, Duration::from_millis(200)).unwrap();
    assert!(!dev.music_mode());
    assert_eq!(
        dev.info().min_frame_interval,
        yeelight::QUOTA_FRAME_INTERVAL
    );
    let t0 = Instant::now();
    dev.apply_at(Rgb::new(255, 0, 0), t0).unwrap();
    dev.apply_at(Rgb::new(0, 0, 255), t0 + Duration::from_millis(500))
        .unwrap();
    dev.apply_at(Rgb::new(0, 0, 255), t0 + Duration::from_millis(1000))
        .unwrap();
    let lines = read_rx
        .recv_timeout(Duration::from_secs(5))
        .expect("fake read the lines");
    drop(dev);
    let rest = server.join().unwrap();
    assert!(rest.is_empty(), "{rest:?}");
    let methods: Vec<&str> = lines
        .iter()
        .map(|l| l["method"].as_str().unwrap())
        .collect();
    // set_music, then power/rgb/bright for red; blue is held back until a second has passed.
    assert_eq!(
        methods,
        ["set_music", "set_power", "set_rgb", "set_bright", "set_rgb"]
    );
    assert_eq!(lines[4]["params"], json!([0x00_00FF, "sudden", 30]));
}

// ---- twinkly ---------------------------------------------------------------------------

const TOKEN: [u8; 8] = [1, 2, 3, 4, 5, 6, 7, 8];

#[test]
fn twinkly_frame_headers() {
    let data = [9u8, 8, 7, 6, 5, 4];
    assert_eq!(
        twinkly::rt_datagrams(RtVersion::V1, &TOKEN, 2, &data),
        vec![vec![1, 1, 2, 3, 4, 5, 6, 7, 8, 2, 9, 8, 7, 6, 5, 4]]
    );
    assert_eq!(
        twinkly::rt_datagrams(RtVersion::V2, &TOKEN, 2, &data),
        vec![vec![2, 1, 2, 3, 4, 5, 6, 7, 8, 0, 9, 8, 7, 6, 5, 4]]
    );
    let big = vec![0xAAu8; 2250]; // 750 RGB LEDs
    let v3 = twinkly::rt_datagrams(RtVersion::V3, &TOKEN, 750, &big);
    assert_eq!(
        v3.iter().map(Vec::len).collect::<Vec<_>>(),
        vec![912, 912, 462]
    );
    for (i, d) in v3.iter().enumerate() {
        assert_eq!(&d[..12], &[3, 1, 2, 3, 4, 5, 6, 7, 8, 0, 0, i as u8]);
    }
    assert_eq!(twinkly::rt_version("1.99.24"), RtVersion::V1);
    assert_eq!(twinkly::rt_version("2.3.8"), RtVersion::V2);
    assert_eq!(twinkly::rt_version("2.4.14"), RtVersion::V3);
    assert_eq!(twinkly::rt_version("2.8.3"), RtVersion::V3);
}

#[test]
fn twinkly_base64_and_discovery() {
    assert_eq!(twinkly::base64_encode(b"foobar"), "Zm9vYmFy");
    assert_eq!(twinkly::base64_encode(b"fo"), "Zm8=");
    assert_eq!(twinkly::base64_decode("Zm8=").unwrap(), b"fo");
    assert_eq!(twinkly::base64_decode("5jPe+ONhwUY=").unwrap().len(), 8);
    let reply = b"\x04\x01\xa8\xc0yuTwinkly_33AAFF\x00";
    assert_eq!(
        twinkly::parse_discovery_ip(reply),
        Some(std::net::Ipv4Addr::new(192, 168, 1, 4))
    );
    assert_eq!(twinkly::DISCOVERY_REQUEST, b"\x01discover");
}

/// Method, path, `X-Auth-Token`, body.
type Call = (String, String, Option<String>, Option<Value>);

#[derive(Default)]
struct FakeTwinkly {
    calls: Mutex<Vec<Call>>,
}

impl TwinklyHttp for FakeTwinkly {
    fn get(&self, _: &str, path: &str, token: Option<&str>) -> lightsmith_core::Result<Value> {
        self.calls.lock().unwrap().push((
            "GET".into(),
            path.into(),
            token.map(str::to_owned),
            None,
        ));
        Ok(match path {
            "/xled/v1/gestalt" => json!({"product_name": "Twinkly", "device_name": "Tree",
                "mac": "98:cd:ac:00:11:22", "number_of_led": 3, "led_profile": "RGBW",
                "product_code": "TWS250STP", "code": 1000}),
            "/xled/v1/fw/version" => json!({"version": "2.8.3", "code": 1000}),
            _ => json!({"code": 1104}),
        })
    }

    fn post(
        &self,
        _: &str,
        path: &str,
        token: Option<&str>,
        body: &Value,
    ) -> lightsmith_core::Result<Value> {
        self.calls.lock().unwrap().push((
            "POST".into(),
            path.into(),
            token.map(str::to_owned),
            Some(body.clone()),
        ));
        Ok(match path {
            "/xled/v1/login" => json!({"authentication_token": "AQIDBAUGBwg=",
                "authentication_token_expires_in": 14400, "challenge-response": "abc",
                "code": 1000}),
            _ => json!({"code": 1000}),
        })
    }
}

#[test]
fn twinkly_lifecycle() {
    let sink = loopback();
    let http = Arc::new(FakeTwinkly::default());
    let c = candidate(Vendor::Twinkly, "127.0.0.1");
    let mut dev = TwinklyDevice::open_at(&c, http.clone(), sink.local_addr().unwrap()).unwrap();
    assert_eq!(dev.rt(), RtVersion::V3);
    assert_eq!(dev.info().name, "Tree");
    assert_eq!(dev.info().led_count(), 3);
    assert_eq!(
        dev.info().caps.output_format,
        lightsmith_core::OutputFormat::Rgbw
    );
    let calls = http.calls.lock().unwrap().clone();
    let summary: Vec<(&str, &str, Option<&str>)> = calls
        .iter()
        .map(|(m, p, t, _)| (m.as_str(), p.as_str(), t.as_deref()))
        .collect();
    assert_eq!(
        summary,
        vec![
            ("GET", "/xled/v1/gestalt", None),
            ("GET", "/xled/v1/fw/version", None),
            ("POST", "/xled/v1/login", None),
            ("POST", "/xled/v1/verify", Some("AQIDBAUGBwg=")),
            ("POST", "/xled/v1/led/mode", Some("AQIDBAUGBwg=")),
        ]
    );
    let challenge = calls[2].3.as_ref().unwrap()["challenge"].as_str().unwrap();
    assert_eq!(twinkly::base64_decode(challenge).unwrap().len(), 32);
    assert_eq!(calls[3].3, Some(json!({"challenge-response": "abc"})));
    assert_eq!(calls[4].3, Some(json!({"mode": "rt"})));

    let frame = [
        Rgbw {
            r: 1,
            g: 2,
            b: 3,
            w: 4,
        },
        Rgbw {
            r: 5,
            g: 6,
            b: 7,
            w: 8,
        },
        Rgbw {
            r: 9,
            g: 10,
            b: 11,
            w: 12,
        },
    ];
    dev.write_frame(Frame::Rgbw(&frame)).unwrap();
    let sent = drain(&sink);
    assert_eq!(
        sent,
        vec![vec![
            3, 1, 2, 3, 4, 5, 6, 7, 8, 0, 0, 0, // header, fragment 0
            4, 1, 2, 3, 8, 5, 6, 7, 12, 9, 10, 11, // W R G B per LED
        ]]
    );
    assert_eq!(http.calls.lock().unwrap().len(), 5, "no HTTP per frame");
}
