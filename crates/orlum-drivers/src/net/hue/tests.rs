// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Hue driver tests against an in-process fake bridge (plain HTTP on 127.0.0.1) and the
//! in-process DTLS test server. Nothing leaves the loopback interface; no mDNS is used.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use orlum_core::{ErrorCode, Rgb};
use serde_json::{Value, json};

use super::clip::{Clip, NetOpts, Target};
use super::device::{AreaDevice, LightDevice, light_body, rgb_to_xy};
use super::dtls::{DtlsClient, DtlsConfig};
use super::keystore::{KeyFile, Secret, StoredBridge};
use super::model::{self, Area, Channel, Light};
use super::stream::encode_v2;
use super::test_server::{Event, ServerOpts, TestServer};
use super::*;
use crate::{Claim, DriverGate, DriversConfig, Frame, find_claim};

const APP_KEY: &str = "test-app-key-not-real-0123456789abcdef";
const CLIENT_KEY: &str = "00112233445566778899aabbccddeeff";
const BRIDGE_ID: &str = "AABBCCFFFE000001";
const AREA: &str = "1a8d99cc-967b-44f2-9202-43f976c0fa6b";
const L1: &str = "11111111-0000-4000-8000-000000000001";
const L2: &str = "11111111-0000-4000-8000-000000000002";
const L3: &str = "11111111-0000-4000-8000-000000000003";
const D1: &str = "22222222-0000-4000-8000-000000000001";
const D2: &str = "22222222-0000-4000-8000-000000000002";
const D3: &str = "22222222-0000-4000-8000-000000000003";
const E1: &str = "33333333-0000-4000-8000-000000000001";
const E2: &str = "33333333-0000-4000-8000-000000000002";
const T: Duration = Duration::from_secs(5);

fn psk() -> Vec<u8> {
    (0..16)
        .map(|i| u8::from_str_radix(&CLIENT_KEY[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

// ---- temp dir ---------------------------------------------------------------------------

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        static N: AtomicUsize = AtomicUsize::new(0);
        let p = std::env::temp_dir().join(format!(
            "orlum-hue-test-{tag}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        Self(p)
    }
    fn store(&self) -> KeyStore {
        KeyStore::new(self.0.join("hue"))
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

// ---- fake bridge ------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct Req {
    method: String,
    path: String,
    key: Option<String>,
    body: Value,
}

#[derive(Default)]
struct BridgeState {
    button: bool,
    requests: Vec<Req>,
}

struct FakeBridge {
    port: u16,
    state: Arc<Mutex<BridgeState>>,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

fn resources(kind: &str) -> Value {
    match kind {
        "light" => json!([
            {"id": L1, "type": "light", "owner": {"rid": D1, "rtype": "device"},
             "metadata": {"name": "Lamp left"}, "on": {"on": true},
             "dimming": {"brightness": 50.0}, "color": {"xy": {"x": 0.3, "y": 0.3}}},
            {"id": L2, "type": "light", "owner": {"rid": D2, "rtype": "device"},
             "metadata": {"name": "Lamp right"}, "on": {"on": true},
             "dimming": {"brightness": 50.0}, "color": {"xy": {"x": 0.3, "y": 0.3}}},
            {"id": L3, "type": "light", "owner": {"rid": D3, "rtype": "device"},
             "metadata": {"name": "Hallway"}, "on": {"on": false},
             "dimming": {"brightness": 10.0}}
        ]),
        "entertainment" => json!([
            {"id": E1, "type": "entertainment", "owner": {"rid": D1, "rtype": "device"},
             "renderer": true, "renderer_reference": {"rid": L1, "rtype": "light"}},
            {"id": E2, "type": "entertainment", "owner": {"rid": D2, "rtype": "device"},
             "renderer": true}
        ]),
        "entertainment_configuration" => json!([
            {"id": AREA, "type": "entertainment_configuration",
             "metadata": {"name": "TV area"}, "configuration_type": "screen",
             "status": "inactive",
             "channels": [
                {"channel_id": 1, "position": {"x": 0.5, "y": 0.8, "z": 0.0},
                 "members": [{"service": {"rid": E2, "rtype": "entertainment"}, "index": 0}]},
                {"channel_id": 0, "position": {"x": -0.5, "y": 0.8, "z": 0.0},
                 "members": [{"service": {"rid": E1, "rtype": "entertainment"}, "index": 0}]}
             ],
             "light_services": [{"rid": L1, "rtype": "light"}, {"rid": L2, "rtype": "light"}]}
        ]),
        _ => json!([]),
    }
}

fn handle(state: &Mutex<BridgeState>, req: &Req) -> (u16, Value) {
    let authorized = req.key.as_deref() == Some(APP_KEY);
    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/api/config") => (
            200,
            json!({"name": "Test bridge", "bridgeid": BRIDGE_ID, "modelid": "BSB002",
                   "apiversion": "1.60.0", "swversion": "1960000000"}),
        ),
        ("POST", "/api") => {
            if state.lock().unwrap().button {
                (
                    200,
                    json!([{"success": {"username": APP_KEY, "clientkey": CLIENT_KEY.to_uppercase()}}]),
                )
            } else {
                (
                    200,
                    json!([{"error": {"type": 101, "address": "",
                                      "description": "link button not pressed"}}]),
                )
            }
        }
        (_, p) if p.starts_with("/clip/v2/") && !authorized => (
            403,
            json!({"errors": [{"description": "unauthorized user"}], "data": []}),
        ),
        ("GET", p) if p.starts_with("/clip/v2/resource/") => {
            let kind = &p["/clip/v2/resource/".len()..];
            (200, json!({"errors": [], "data": resources(kind)}))
        }
        ("PUT", p) if p.starts_with("/clip/v2/resource/") => {
            let rest = &p["/clip/v2/resource/".len()..];
            let (kind, id) = rest.split_once('/').unwrap_or((rest, ""));
            (
                200,
                json!({"errors": [], "data": [{"rid": id, "rtype": kind}]}),
            )
        }
        _ => (404, json!({"errors": [{"description": "not found"}]})),
    }
}

fn serve(stream: &mut TcpStream, state: &Mutex<BridgeState>) {
    stream
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let header_end = loop {
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break i + 4;
        }
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => return,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
        }
    };
    let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
    let mut lines = head.split("\r\n");
    let mut first = lines.next().unwrap_or("").split(' ');
    let method = first.next().unwrap_or("").to_owned();
    let path = first.next().unwrap_or("").to_owned();
    let mut len = 0usize;
    let mut key = None;
    for l in lines {
        if let Some((k, v)) = l.split_once(':') {
            match k.trim().to_ascii_lowercase().as_str() {
                "content-length" => len = v.trim().parse().unwrap_or(0),
                "hue-application-key" => key = Some(v.trim().to_owned()),
                _ => {}
            }
        }
    }
    while buf.len() < header_end + len {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
        }
    }
    let body = serde_json::from_slice(&buf[header_end..]).unwrap_or(Value::Null);
    let req = Req {
        method,
        path,
        key,
        body,
    };
    let (status, answer) = handle(state, &req);
    state.lock().unwrap().requests.push(req);
    let text = answer.to_string();
    let resp = format!(
        "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\
         Connection: close\r\n\r\n{text}",
        text.len()
    );
    let _ = stream.write_all(resp.as_bytes());
    let _ = stream.flush();
    // Let the client close first (it does, after `Connection: close`), so the TIME_WAIT
    // state stays on the client side and a quickly reused client port is not reset.
    let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
    while matches!(stream.read(&mut chunk), Ok(n) if n > 0) {}
}

impl FakeBridge {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let state = Arc::new(Mutex::new(BridgeState::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let (st, sp) = (Arc::clone(&state), Arc::clone(&stop));
        let handle = std::thread::spawn(move || {
            for conn in listener.incoming() {
                if sp.load(Ordering::SeqCst) {
                    break;
                }
                if let Ok(mut s) = conn {
                    let st = Arc::clone(&st);
                    std::thread::spawn(move || serve(&mut s, &st));
                }
            }
        });
        Self {
            port,
            state,
            stop,
            handle: Some(handle),
        }
    }

    fn opts(&self, stream_port: u16) -> NetOpts {
        NetOpts {
            https: false,
            http_port: Some(self.port),
            stream_port,
            allow_loopback: true,
            dtls: DtlsConfig {
                initial_timeout: Duration::from_millis(60),
                handshake_timeout: Duration::from_secs(4),
            },
        }
    }

    fn press_button(&self) {
        self.state.lock().unwrap().button = true;
    }

    fn requests(&self) -> Vec<Req> {
        self.state.lock().unwrap().requests.clone()
    }

    fn puts(&self) -> Vec<(String, Value)> {
        self.requests()
            .into_iter()
            .filter(|r| r.method == "PUT")
            .map(|r| (r.path, r.body))
            .collect()
    }
}

impl Drop for FakeBridge {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // Wake the blocking accept.
        let _ = TcpStream::connect(("127.0.0.1", self.port));
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn paired(bridge: &FakeBridge, dir: &TempDir) -> KeyStore {
    let store = dir.store();
    bridge.press_button();
    discovery::pair_with(&store, "127.0.0.1", "Test PC", &bridge.opts(2100)).expect("pairing");
    store
}

fn hue_cfg(dir: &TempDir) -> HueConfig {
    HueConfig {
        enabled: true,
        discovery: false,
        bridges: vec![HueBridgeConfig {
            host: "127.0.0.1".to_owned(),
        }],
        store_dir: dir.0.join("hue"),
    }
}

fn no_notifier() -> NotifierSlot {
    Arc::new(Mutex::new(None))
}

fn hue_candidates(scan: &HueScan) -> Vec<HueCandidate> {
    scan.scan()
        .into_iter()
        .map(|c| match c {
            Candidate::Hue(h) => h,
            #[allow(unreachable_patterns)]
            other => panic!("unexpected candidate {other:?}"),
        })
        .collect()
}

// ---- pairing ----------------------------------------------------------------------------

#[test]
fn pairing_waits_for_the_link_button_then_stores_keys() {
    let bridge = FakeBridge::start();
    let dir = TempDir::new("pair");
    let store = dir.store();
    let opts = bridge.opts(2100);

    let err = discovery::pair_with(&store, "127.0.0.1", "Test PC", &opts).unwrap_err();
    assert_eq!(err.code(), ErrorCode::PermissionDenied);
    assert_eq!(
        err.reason(),
        Some(orlum_core::reason::LINK_BUTTON_NOT_PRESSED)
    );
    assert!(err.hint().unwrap().contains("30 seconds"));
    assert!(store.list().unwrap().is_empty());

    bridge.press_button();
    let info = discovery::pair_with(&store, "127.0.0.1", "Test PC", &opts).unwrap();
    assert_eq!(info.bridge_id, "aabbccfffe000001");
    assert_eq!(info.host, "127.0.0.1");
    assert_eq!(info.name.as_deref(), Some("Test bridge"));
    assert_eq!(info.model.as_deref(), Some("BSB002"));
    assert!(info.paired);
    assert_eq!(store.list().unwrap(), vec![info.clone()]);
    assert!(store.is_paired("AABBCCFFFE000001"));

    let posts: Vec<Req> = bridge
        .requests()
        .into_iter()
        .filter(|r| r.method == "POST")
        .collect();
    assert_eq!(posts.len(), 2);
    assert_eq!(posts[1].path, "/api");
    assert_eq!(
        posts[1].body,
        json!({"devicetype": "orlum#Test PC", "generateclientkey": true})
    );
    // Nothing unauthenticated carries a key.
    assert!(bridge.requests().iter().all(|r| r.key.is_none()));

    let b = store.load(&info.bridge_id).unwrap().unwrap();
    assert_eq!(b.app_key.expose(), APP_KEY);
    assert_eq!(
        b.client_key.as_ref().map(Secret::expose),
        Some(CLIENT_KEY.to_uppercase().as_str())
    );
}

#[test]
fn pairing_refuses_non_local_hosts_before_sending_anything() {
    let dir = TempDir::new("refuse");
    let store = dir.store();
    for host in ["127.0.0.1", "8.8.8.8", "203.0.113.7", "192.168.1.2:8080"] {
        let err = pair(&store, host, "x").unwrap_err();
        assert_eq!(err.code(), ErrorCode::InvalidParams, "{host}");
    }
    assert!(!store.dir().exists());
}

#[test]
fn pairing_a_device_that_is_not_a_bridge() {
    let bridge = FakeBridge::start();
    let dir = TempDir::new("notbridge");
    let mut opts = bridge.opts(2100);
    // Nothing listens on this port.
    opts.http_port = Some({
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    });
    let err = discovery::pair_with(&dir.store(), "127.0.0.1", "x", &opts).unwrap_err();
    assert_eq!(err.code(), ErrorCode::NotFound);
    assert_eq!(err.reason(), Some(orlum_core::reason::NO_BRIDGE));
}

#[test]
fn devicetype_is_sanitized() {
    assert_eq!(devicetype("My PC"), "orlum#My PC");
    assert_eq!(devicetype("  "), "orlum#pc");
    assert_eq!(devicetype("a\"b<c>/d"), "orlum#abcd");
    assert_eq!(devicetype(&"x".repeat(40)).len(), "orlum#".len() + 19);
}

// ---- key store --------------------------------------------------------------------------

fn sample(host: &str) -> StoredBridge {
    StoredBridge {
        bridge_id: "aabbccfffe000002".to_owned(),
        host: host.to_owned(),
        name: Some("Bridge".to_owned()),
        model: None,
        app_key: Secret::new(APP_KEY),
        client_key: Some(Secret::new(CLIENT_KEY)),
    }
}

#[test]
fn key_store_round_trip_and_forget() {
    let dir = TempDir::new("store");
    let store = dir.store();
    assert!(store.list().unwrap().is_empty());
    assert!(!store.forget("aabbccfffe000002").unwrap());
    store.save(&sample("192.168.1.20")).unwrap();
    let files: Vec<_> = std::fs::read_dir(store.dir())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
        .collect();
    assert_eq!(files, vec!["aabbccfffe000002.toml".to_owned()]);
    let text = std::fs::read_to_string(store.dir().join("aabbccfffe000002.toml")).unwrap();
    assert!(text.contains("application_key"));
    assert!(text.contains("client_key"));

    let b = store.load("AABBCCFFFE000002").unwrap().unwrap();
    assert_eq!(b.host, "192.168.1.20");
    assert_eq!(b.app_key.expose(), APP_KEY);
    assert!(
        store
            .update_host("aabbccfffe000002", "192.168.1.21")
            .unwrap()
    );
    assert!(
        !store
            .update_host("aabbccfffe000002", "192.168.1.21")
            .unwrap()
    );
    assert_eq!(store.list().unwrap()[0].host, "192.168.1.21");

    // Junk files and malformed ids are ignored or refused.
    std::fs::write(store.dir().join("0000000000000000.toml"), "not = [valid").unwrap();
    std::fs::write(store.dir().join("notes.txt"), "x").unwrap();
    assert_eq!(store.list().unwrap().len(), 1);
    assert_eq!(
        store.forget("../../etc").unwrap_err().code(),
        ErrorCode::InvalidParams
    );
    assert!(store.forget("aabbccfffe000002").unwrap());
    assert!(store.list().unwrap().is_empty());
}

#[cfg(windows)]
#[test]
fn restricted_key_folder_has_no_users_entry() {
    let dir = TempDir::new("acl");
    let path = dir.0.join("hue");
    keystore::create_private_dir(&path, true).unwrap();
    let sddl = keystore::acl::dacl_sddl(&path);
    assert!(sddl.starts_with("D:P"), "{sddl}");
    for who in [";BU)", ";AU)", ";WD)", ";IU)", ";BG)"] {
        assert!(!sddl.contains(who), "{sddl}");
    }
    assert!(sddl.contains(";SY)") && sddl.contains(";BA)"), "{sddl}");
    // The owner (this test) can still use it.
    std::fs::write(path.join("x.toml"), "x").unwrap();
    assert_eq!(std::fs::read_to_string(path.join("x.toml")).unwrap(), "x");
    // A second call on an existing folder is fine.
    keystore::create_private_dir(&path, true).unwrap();
}

/// macOS and Linux: only the user can open the key folder and read the key files (D11).
#[cfg(unix)]
#[test]
fn key_folder_and_files_are_private_to_the_user() {
    use std::os::unix::fs::PermissionsExt;
    let dir = TempDir::new("mode");
    let store = dir.store();
    store.save(&sample("192.168.1.20")).unwrap();
    let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(store.dir()), 0o700);
    assert_eq!(mode(&store.dir().join("aabbccfffe000002.toml")), 0o600);
    // Rewriting the key keeps the file private.
    assert!(
        store
            .update_host("aabbccfffe000002", "192.168.1.21")
            .unwrap()
    );
    assert_eq!(mode(&store.dir().join("aabbccfffe000002.toml")), 0o600);
}

#[test]
fn nothing_prints_a_key() {
    let dir = TempDir::new("redact");
    let store = dir.store();
    let stored = sample("192.168.1.20");
    store.save(&stored).unwrap();
    let handle = Arc::new(BridgeHandle {
        bridge_id: stored.bridge_id.clone(),
        host: stored.host.clone(),
        ip: "192.168.1.20".parse().unwrap(),
        app_key: stored.app_key.clone(),
        client_key: stored.client_key.clone(),
        opts: NetOpts::default(),
    });
    let area = Area {
        id: AREA.to_owned(),
        name: "TV".to_owned(),
        channels: vec![Channel {
            id: 0,
            name: "Lamp".to_owned(),
            x: 0.0,
            y: 0.0,
            z: 0.0,
        }],
    };
    let light = Light {
        id: L3.to_owned(),
        name: "Hallway".to_owned(),
        color: false,
        dimming: true,
    };
    let candidate = HueCandidate {
        id: resource_device_id(BRIDGE_ID, "light", L3).unwrap(),
        bridge: Arc::clone(&handle),
        resource: HueResource::Light(light.clone()),
    };
    let area_dev = AreaDevice::open(candidate.id.clone(), Arc::clone(&handle), &area).unwrap();
    let light_dev = LightDevice::open(candidate.id.clone(), &handle, &light).unwrap();
    let server = TestServer::spawn(ServerOpts::new(APP_KEY.as_bytes(), &psk()));
    let socket = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    socket.connect(server.addr).unwrap();
    let dtls =
        DtlsClient::connect(socket, APP_KEY.as_bytes(), &psk(), &DtlsConfig::default()).unwrap();

    let texts = [
        format!("{:?}", stored.app_key),
        format!("{:?}", stored.client_key),
        format!("{stored:?}"),
        format!("{:?}", KeyFile::from_bridge(&stored)),
        format!("{:?}", store.load_all().unwrap()),
        format!("{:?}", handle.clip()),
        format!("{handle:?}"),
        format!("{candidate:?}"),
        format!("{:?}", Candidate::Hue(candidate)),
        format!("{area_dev:?}"),
        format!("{light_dev:?}"),
        format!("{dtls:?}"),
        format!("{:?}", store.list().unwrap()),
    ];
    let psk_bytes = format!("{:?}", psk());
    for t in &texts {
        assert!(!t.contains(APP_KEY), "{t}");
        assert!(!t.to_lowercase().contains(CLIENT_KEY), "{t}");
        assert!(!t.contains(&psk_bytes[1..psk_bytes.len() - 1]), "{t}");
    }
    assert!(texts[2].contains("<redacted>"));
}

// ---- discovery --------------------------------------------------------------------------

#[test]
fn discovery_checks_configured_hosts() {
    let bridge = FakeBridge::start();
    let dir = TempDir::new("discover");
    let store = dir.store();
    let cfg = hue_cfg(&dir);
    let found = discovery::discover_with(&cfg, &store, Duration::from_secs(3), &bridge.opts(2100));
    assert_eq!(
        found,
        vec![BridgeInfo {
            bridge_id: "aabbccfffe000001".to_owned(),
            host: "127.0.0.1".to_owned(),
            name: Some("Test bridge".to_owned()),
            model: Some("BSB002".to_owned()),
            paired: false,
        }]
    );
    let store = paired(&bridge, &dir);
    let found = discovery::discover_with(&cfg, &store, Duration::from_secs(3), &bridge.opts(2100));
    assert_eq!(found.len(), 1);
    assert!(found[0].paired);
    // Only unauthenticated config reads and the pairing POST were sent.
    for r in bridge.requests() {
        assert!(r.path == "/api/config" || r.path == "/api", "{r:?}");
    }
}

#[test]
fn discovery_without_sources_finds_nothing() {
    let dir = TempDir::new("empty");
    let cfg = HueConfig {
        enabled: true,
        ..HueConfig::default()
    };
    assert!(
        discover(&cfg, &dir.store(), Duration::from_millis(200))
            .unwrap()
            .is_empty()
    );
}

// ---- model ------------------------------------------------------------------------------

#[test]
fn resources_become_areas_and_free_lights() {
    let r = model::parse(
        resources("entertainment_configuration").as_array().unwrap(),
        resources("entertainment").as_array().unwrap(),
        resources("light").as_array().unwrap(),
    );
    assert_eq!(r.areas.len(), 1);
    let a = &r.areas[0];
    assert_eq!(a.id, AREA);
    assert_eq!(a.name, "TV area");
    let names: Vec<(u8, &str)> = a.channels.iter().map(|c| (c.id, c.name.as_str())).collect();
    assert_eq!(names, vec![(0, "Lamp left"), (1, "Lamp right")]);
    assert_eq!(
        r.lights,
        vec![Light {
            id: L3.to_owned(),
            name: "Hallway".to_owned(),
            color: false,
            dimming: true
        }]
    );
    let zone = device::area_zone(a).unwrap();
    let pos: Vec<(f32, f32)> = zone
        .leds()
        .iter()
        .map(|l| (l.local_pos.x, l.local_pos.y))
        .collect();
    assert!((pos[0].0 - 0.5).abs() < 1e-6 && (pos[0].1 - 0.2).abs() < 1e-6);
    assert!((pos[1].0 - 1.5).abs() < 1e-6);
}

#[test]
fn gradient_channels_get_numbered_names() {
    let cfg = json!([{ "id": AREA, "metadata": {"name": "Strip"}, "channels": [
        {"channel_id": 0, "members": [{"service": {"rid": E1}}]},
        {"channel_id": 1, "members": [{"service": {"rid": E1}}]},
        {"channel_id": 2, "position": {"x": 9.0, "y": "bad"}}
    ]}]);
    let r = model::parse(
        cfg.as_array().unwrap(),
        resources("entertainment").as_array().unwrap(),
        resources("light").as_array().unwrap(),
    );
    let ch = &r.areas[0].channels;
    assert_eq!(ch[0].name, "Lamp left (0)");
    assert_eq!(ch[1].name, "Lamp left (1)");
    assert_eq!(ch[2].name, "Channel 2");
    assert_eq!((ch[2].x, ch[2].y), (1.0, 0.0));
    // L1 is in the area, so only L2 (no area here) and L3 are free lights.
    let free: Vec<&str> = r.lights.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(free, vec!["Hallway", "Lamp right"]);
}

#[test]
fn colour_conversion() {
    let (x, y) = rgb_to_xy(Rgb { r: 255, g: 0, b: 0 });
    assert!(
        (x - 0.64).abs() < 0.002 && (y - 0.33).abs() < 0.002,
        "{x} {y}"
    );
    let (x, y) = rgb_to_xy(Rgb {
        r: 255,
        g: 255,
        b: 255,
    });
    assert!((x - 0.3127).abs() < 0.002 && (y - 0.329).abs() < 0.002);
    let color = Light {
        id: L1.to_owned(),
        name: String::new(),
        color: true,
        dimming: true,
    };
    assert_eq!(
        light_body(&color, Rgb { r: 0, g: 0, b: 0 }),
        json!({"on": {"on": false}})
    );
    let b = light_body(&color, Rgb { r: 0, g: 0, b: 128 });
    assert_eq!(b["on"]["on"], json!(true));
    assert_eq!(b["dimming"]["brightness"], json!(50.2));
    assert!(b["color"]["xy"]["x"].is_number());
    let plain = Light {
        color: false,
        dimming: false,
        ..color
    };
    assert_eq!(
        light_body(&plain, Rgb { r: 9, g: 9, b: 9 }),
        json!({"on": {"on": true}})
    );
}

// ---- devices ----------------------------------------------------------------------------

#[test]
fn scan_opens_and_streams_an_entertainment_area() {
    let bridge = FakeBridge::start();
    let dir = TempDir::new("stream");
    let _store = paired(&bridge, &dir);
    let server = TestServer::spawn(ServerOpts::new(APP_KEY.as_bytes(), &psk()));
    let scan = HueScan::with_opts(
        &hue_cfg(&dir),
        &DriverGate::allow_all(),
        &no_notifier(),
        bridge.opts(server.addr.port()),
    )
    .unwrap();
    let cands = hue_candidates(&scan);
    assert_eq!(cands.len(), 2, "{cands:?}");
    let area = &cands[0];
    assert!(matches!(area.resource, HueResource::Area(_)));
    assert_eq!(
        area.id,
        resource_device_id("aabbccfffe000001", "entertainment_configuration", AREA).unwrap()
    );
    assert!(area.id.to_string().starts_with("net:0000:0000:h"));
    assert!(matches!(&cands[1].resource, HueResource::Light(l) if l.id == L3));
    // CLIP reads carried the application key.
    assert!(
        bridge
            .requests()
            .iter()
            .filter(|r| r.path.starts_with("/clip/"))
            .all(|r| r.key.as_deref() == Some(APP_KEY))
    );

    let mut dev = HUE_DETECTOR
        .open(&Candidate::Hue(area.clone()))
        .expect("open area");
    let info = dev.info().clone();
    assert_eq!(info.name, "TV area");
    assert_eq!(info.led_count(), 2);
    assert_eq!(info.zones[0].leds()[0].name, "Lamp left");
    assert_eq!(info.keepalive_interval, Some(device::AREA_KEEPALIVE));
    // Opening sends nothing.
    assert!(bridge.puts().is_empty());

    let red = Rgb { r: 255, g: 0, b: 0 };
    let blue = Rgb { r: 0, g: 0, b: 255 };
    dev.write_frame(Frame::Rgb(&[red, blue])).unwrap();
    assert_eq!(
        bridge.puts(),
        vec![(
            format!("/clip/v2/resource/entertainment_configuration/{AREA}"),
            json!({"action": "start"})
        )]
    );
    server.wait_for(T, |e| matches!(e, Event::Established { .. }));
    let want = encode_v2(AREA, 0, &[(0, red), (1, blue)]).unwrap();
    assert_eq!(
        server.wait_for(T, |e| matches!(e, Event::AppData(_))),
        Event::AppData(want)
    );
    dev.write_frame(Frame::Rgb(&[blue, red])).unwrap();
    let want = encode_v2(AREA, 1, &[(0, blue), (1, red)]).unwrap();
    assert_eq!(
        server.wait_for(T, |e| matches!(e, Event::AppData(_))),
        Event::AppData(want)
    );
    assert_eq!(bridge.puts().len(), 1);

    dev.close().unwrap();
    assert_eq!(
        server.wait_for(T, |e| matches!(e, Event::Alert(..))),
        Event::Alert(1, 0)
    );
    let puts = bridge.puts();
    assert_eq!(puts.len(), 2);
    assert_eq!(puts[1].1, json!({"action": "stop"}));
}

#[test]
fn stream_with_a_wrong_client_key_stops_the_area() {
    let bridge = FakeBridge::start();
    let dir = TempDir::new("wrongkey");
    let _store = paired(&bridge, &dir);
    let mut other = psk();
    other[3] ^= 0x55;
    let server = TestServer::spawn(ServerOpts::new(APP_KEY.as_bytes(), &other));
    let scan = HueScan::with_opts(
        &hue_cfg(&dir),
        &DriverGate::allow_all(),
        &no_notifier(),
        bridge.opts(server.addr.port()),
    )
    .unwrap();
    let area = hue_candidates(&scan).remove(0);
    let mut dev = HUE_DETECTOR.open(&Candidate::Hue(area)).unwrap();
    let err = dev
        .write_frame(Frame::Rgb(&[Rgb::default(), Rgb::default()]))
        .unwrap_err();
    assert_eq!(err.reason(), Some("access_denied"));
    assert!(err.hint().unwrap().contains("Pair again"));
    assert!(!err.message().contains(APP_KEY));
    let puts = bridge.puts();
    assert_eq!(puts.len(), 2, "{puts:?}");
    assert_eq!(puts[1].1, json!({"action": "stop"}));
}

#[test]
fn free_light_is_written_over_rest() {
    let bridge = FakeBridge::start();
    let dir = TempDir::new("light");
    let _store = paired(&bridge, &dir);
    let scan = HueScan::with_opts(
        &hue_cfg(&dir),
        &DriverGate::allow_all(),
        &no_notifier(),
        bridge.opts(2100),
    )
    .unwrap();
    let light = hue_candidates(&scan).remove(1);
    let mut dev = HUE_DETECTOR.open(&Candidate::Hue(light)).unwrap();
    assert_eq!(dev.info().min_frame_interval, Duration::from_secs(1));
    assert_eq!(dev.info().led_count(), 1);
    let c = Rgb {
        r: 255,
        g: 255,
        b: 255,
    };
    dev.write_frame(Frame::Rgb(&[c])).unwrap();
    dev.write_frame(Frame::Rgb(&[c])).unwrap();
    dev.write_frame(Frame::Rgb(&[Rgb::default()])).unwrap();
    let puts = bridge.puts();
    assert_eq!(
        puts,
        vec![
            (
                format!("/clip/v2/resource/light/{L3}"),
                json!({"on": {"on": true}, "dimming": {"brightness": 100.0}})
            ),
            (
                format!("/clip/v2/resource/light/{L3}"),
                json!({"on": {"on": false}})
            ),
        ]
    );
    dev.close().unwrap();
}

#[test]
fn rejected_key_keeps_no_devices_and_says_how_to_fix() {
    let bridge = FakeBridge::start();
    let dir = TempDir::new("rejected");
    let store = dir.store();
    let mut b = sample("127.0.0.1");
    b.bridge_id = "aabbccfffe000001".to_owned();
    b.app_key = Secret::new("some-other-key");
    store.save(&b).unwrap();
    let scan = HueScan::with_opts(
        &hue_cfg(&dir),
        &DriverGate::allow_all(),
        &no_notifier(),
        bridge.opts(2100),
    )
    .unwrap();
    assert!(scan.scan().is_empty());
    let err = scan.fetch(&b).unwrap_err();
    assert_eq!(err.code(), ErrorCode::PermissionDenied);
    assert_eq!(err.reason(), Some("access_denied"));
    assert!(err.hint().unwrap().contains("orlum hue pair"));
}

#[test]
fn unpaired_bridge_has_no_devices() {
    let bridge = FakeBridge::start();
    let dir = TempDir::new("unpaired");
    let scan = HueScan::with_opts(
        &hue_cfg(&dir),
        &DriverGate::allow_all(),
        &no_notifier(),
        bridge.opts(2100),
    )
    .unwrap();
    assert!(scan.scan().is_empty());
    assert!(bridge.requests().is_empty());
}

#[test]
fn switched_off_driver_publishes_a_placeholder_without_contacting_the_bridge() {
    let bridge = FakeBridge::start();
    let dir = TempDir::new("gated");
    let _store = paired(&bridge, &dir);
    let before = bridge.requests().len();
    let mut cfg = DriversConfig::new();
    cfg.hue = Some(hue_cfg(&dir));
    let buses = crate::buses(&cfg);
    assert_eq!(buses.len(), 1);
    let cands = buses[0].scan().unwrap();
    assert_eq!(cands.len(), 1);
    assert!(matches!(
        find_claim(buses[0].as_ref(), &cands[0]),
        Some(Claim::Gated(d)) if d.name() == DRIVER
    ));
    let Candidate::Hue(h) = &cands[0] else {
        panic!("not a Hue candidate");
    };
    assert_eq!(h.id, bridge_device_id("aabbccfffe000001").unwrap());
    assert_eq!(bridge.requests().len(), before);

    let mut off = hue_cfg(&dir);
    off.enabled = false;
    let mut cfg = DriversConfig::new();
    cfg.hue = Some(off);
    assert!(crate::buses(&cfg).is_empty());
}

#[test]
fn https_client_speaks_tls() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let t = std::thread::spawn(move || {
        let (mut s, _) = listener.accept().unwrap();
        let mut b = [0u8; 3];
        s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        let _ = s.read_exact(&mut b);
        b
    });
    let clip = Clip::new(
        Target {
            ip: "127.0.0.1".parse().unwrap(),
            https: true,
            port: Some(port),
        },
        Some(Secret::new(APP_KEY)),
        "tls-test",
    );
    let err = clip.get("/clip/v2/resource/light").unwrap_err();
    assert_eq!(err.reason(), Some("offline"));
    assert!(!err.message().contains(APP_KEY));
    // A TLS handshake record (0x16, version 3.x), not plain HTTP.
    let first = t.join().unwrap();
    assert_eq!(first[0], 0x16, "{first:?}");
    assert_eq!(first[1], 0x03);
}

#[test]
fn ids_are_stable_and_distinct() {
    let a = resource_device_id("AABBCCFFFE000001", "light", L1).unwrap();
    assert_eq!(
        a,
        resource_device_id("aabbccfffe000001", "light", L1).unwrap()
    );
    assert_ne!(
        a,
        resource_device_id("aabbccfffe000002", "light", L1).unwrap()
    );
    assert_ne!(
        a,
        resource_device_id("aabbccfffe000001", "entertainment_configuration", L1).unwrap()
    );
    assert_ne!(a, bridge_device_id("aabbccfffe000001").unwrap());
    let _: SocketAddr = "127.0.0.1:1".parse().unwrap();
}
