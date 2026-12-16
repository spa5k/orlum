// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! OpenRGB bridge tests against an in-process fake SDK server on 127.0.0.1.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use orlum_core::{DeviceKind, ErrorCode, Rgb, ZoneShape};

use super::proto::{self, ControllerData, HEADER_LEN, Header, build, id};
use super::*;
use crate::test_net::ClosedPort;
use crate::{Device, detect};

#[derive(Default)]
struct FakeState {
    server_version: u32,
    controllers: Vec<ControllerData>,
    /// Send DEVICE_LIST_UPDATED before the next controller data reply.
    inject_update: bool,
    client_names: Vec<String>,
    data_versions: Vec<u32>,
    /// Controller packets received: (dev_id, packet_id, payload).
    received: Vec<(u32, u32, Vec<u8>)>,
}

struct FakeServer {
    addr: SocketAddr,
    state: Arc<Mutex<FakeState>>,
    stop: Arc<AtomicBool>,
    accept: Option<JoinHandle<()>>,
}

/// How often an idle fake connection checks whether the server is shutting down.
const STOP_POLL: Duration = Duration::from_millis(10);

impl FakeServer {
    fn start(server_version: u32, controllers: Vec<ControllerData>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        listener.set_nonblocking(true).expect("nonblocking");
        let addr = listener.local_addr().expect("addr");
        let state = Arc::new(Mutex::new(FakeState {
            server_version,
            controllers,
            ..FakeState::default()
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let accept = {
            let (state, stop) = (state.clone(), stop.clone());
            std::thread::spawn(move || {
                let mut conns = Vec::new();
                while !stop.load(Ordering::SeqCst) {
                    match listener.accept() {
                        Ok((s, _)) => {
                            s.set_nonblocking(false).expect("blocking");
                            s.set_read_timeout(Some(STOP_POLL)).expect("timeout");
                            let (state, stop) = (state.clone(), stop.clone());
                            conns.push(std::thread::spawn(move || serve(s, &state, &stop)));
                        }
                        Err(_) => std::thread::sleep(Duration::from_millis(5)),
                    }
                }
                drop(listener);
                for c in conns {
                    c.join().expect("connection thread");
                }
            })
        };
        Self {
            addr,
            state,
            stop,
            accept: Some(accept),
        }
    }

    fn port(&self) -> u16 {
        self.addr.port()
    }

    /// Stop listening and close every connection. Each connection thread closes its own
    /// socket, and this returns once all of them have.
    fn shut_down(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.accept.take() {
            t.join().expect("accept thread");
        }
    }

    fn received(&self) -> Vec<(u32, u32, Vec<u8>)> {
        self.state.lock().unwrap().received.clone()
    }

    fn wait_received(&self, n: usize) -> Vec<(u32, u32, Vec<u8>)> {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let r = self.received();
            if r.len() >= n || Instant::now() > deadline {
                return r;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

impl Drop for FakeServer {
    fn drop(&mut self) {
        self.shut_down();
    }
}

/// Fill `buf`, or return false at end of file, on an error, or once `stop` is set.
fn read_full(s: &mut TcpStream, buf: &mut [u8], stop: &AtomicBool) -> bool {
    let mut got = 0;
    while got < buf.len() {
        match s.read(&mut buf[got..]) {
            Ok(0) => return false,
            Ok(n) => got += n,
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                if stop.load(Ordering::SeqCst) {
                    return false;
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return false,
        }
    }
    true
}

fn serve(mut s: TcpStream, state: &Mutex<FakeState>, stop: &AtomicBool) {
    loop {
        let mut hdr = [0u8; HEADER_LEN];
        if !read_full(&mut s, &mut hdr, stop) {
            return;
        }
        let Ok(h) = Header::decode(&hdr) else {
            return;
        };
        let mut payload = vec![0u8; h.size as usize];
        if !read_full(&mut s, &mut payload, stop) {
            return;
        }
        let mut st = state.lock().unwrap();
        let reply = match h.packet_id {
            id::REQUEST_PROTOCOL_VERSION => Some(proto::packet(
                0,
                id::REQUEST_PROTOCOL_VERSION,
                &st.server_version.to_le_bytes(),
            )),
            id::SET_CLIENT_NAME => {
                let name = payload.split(|&b| b == 0).next().unwrap_or_default();
                st.client_names
                    .push(String::from_utf8_lossy(name).into_owned());
                None
            }
            id::REQUEST_CONTROLLER_COUNT => Some(proto::packet(
                0,
                id::REQUEST_CONTROLLER_COUNT,
                &(st.controllers.len() as u32).to_le_bytes(),
            )),
            id::REQUEST_CONTROLLER_DATA => {
                let version = payload
                    .get(..4)
                    .map_or(0, |b| u32::from_le_bytes(b.try_into().unwrap()));
                st.data_versions.push(version);
                let mut out = Vec::new();
                if std::mem::take(&mut st.inject_update) {
                    out.extend(proto::packet(0, id::DEVICE_LIST_UPDATED, &[]));
                }
                let c = &st.controllers[h.dev_id as usize];
                out.extend(proto::packet(
                    h.dev_id,
                    id::REQUEST_CONTROLLER_DATA,
                    &build::controller(c, version),
                ));
                Some(out)
            }
            other => {
                st.received.push((h.dev_id, other, payload));
                None
            }
        };
        drop(st);
        if let Some(r) = reply
            && s.write_all(&r).is_err()
        {
            return;
        }
    }
}

fn bus_with(port: u16, gate: DriverGate, rescan: Duration) -> OpenRgbBus {
    let cfg = OpenRgbConfig {
        enabled: true,
        host: "127.0.0.1".to_owned(),
        port,
    };
    OpenRgbBus::with_timing(
        &cfg,
        LiveGate::new(gate),
        Duration::from_millis(500),
        rescan,
    )
}

fn bus(port: u16) -> OpenRgbBus {
    bus_with(port, DriverGate::allow_all(), Duration::from_secs(3600))
}

fn two_controllers() -> Vec<ControllerData> {
    vec![
        build::sample("Alpha", 4, true, 5),
        build::sample("Beta", 19, false, 5),
    ]
}

fn open_all(bus: &OpenRgbBus) -> Vec<Box<dyn Device>> {
    let report = detect(&[bus as &dyn Bus]);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    report.devices
}

#[test]
fn negotiates_version_and_lists_two_controllers() {
    for (server, expected) in [(4, 4), (9, proto::PROTOCOL_VERSION)] {
        let srv = FakeServer::start(server, two_controllers());
        let devices = open_all(&bus(srv.port()));
        assert_eq!(devices.len(), 2);
        {
            let st = srv.state.lock().unwrap();
            assert_eq!(st.client_names, vec!["Orlum".to_owned()]);
            assert!(st.data_versions.iter().all(|&v| v == expected));
        }
        let a = devices[0].info();
        assert!(
            a.id.to_string().starts_with("openrgb:0000:0000:h"),
            "{}",
            a.id
        );
        assert_eq!(a.kind, DeviceKind::LedStrip);
        assert_eq!(a.vendor, "Acme");
        assert_eq!(a.name, "Alpha");
        assert_eq!(a.modes.len(), 1);
        assert_eq!(a.modes[0].name, "Direct");
        assert_eq!(a.min_frame_interval, Duration::from_millis(33));
        let shapes: Vec<_> = a
            .zones
            .iter()
            .map(|z| (z.name(), z.shape(), z.leds().len()))
            .collect();
        assert_eq!(
            shapes,
            vec![
                ("Logo", ZoneShape::Single, 1),
                ("Strip", ZoneShape::Linear, 4),
                ("Keys", ZoneShape::Matrix, 3),
            ]
        );
        let b = devices[1].info();
        assert_eq!(b.name, "Beta");
        assert_eq!(b.led_count(), 20);
        assert_ne!(a.id, b.id);
    }
}

#[test]
fn frame_is_one_update_leds_packet() {
    let srv = FakeServer::start(5, two_controllers());
    let mut devices = open_all(&bus(srv.port()));
    let beta = &mut devices[1];
    let frame: Vec<Rgb> = (0..20u8)
        .map(|i| Rgb {
            r: i,
            g: 100 + i,
            b: 200 + i,
        })
        .collect();
    beta.write_frame(Frame::Rgb(&frame)).expect("frame");
    let got = srv.wait_received(2);
    assert_eq!(got.len(), 2);
    assert_eq!((got[0].0, got[0].1), (1, id::RGBCONTROLLER_SETCUSTOMMODE));
    assert!(got[0].2.is_empty());
    let (dev, pid, payload) = &got[1];
    assert_eq!((*dev, *pid), (1, id::RGBCONTROLLER_UPDATELEDS));
    let mut expected = Vec::new();
    expected.extend_from_slice(&(4u32 + 2 + 80).to_le_bytes());
    expected.extend_from_slice(&20u16.to_le_bytes());
    for c in &frame {
        expected.extend_from_slice(&[c.r, c.g, c.b, 0]);
    }
    assert_eq!(payload, &expected);

    // The second frame is exactly one more packet: no further mode selection.
    beta.write_frame(Frame::Rgb(&frame)).expect("frame");
    let got = srv.wait_received(3);
    assert_eq!(got.len(), 3);
    assert_eq!(got[2].1, id::RGBCONTROLLER_UPDATELEDS);
    std::thread::sleep(Duration::from_millis(50));
    assert_eq!(srv.received().len(), 3);
    beta.close().expect("close");
    assert!(beta.write_frame(Frame::Rgb(&frame)).is_err());
}

#[test]
fn server_going_away_marks_devices_offline() {
    let mut srv = FakeServer::start(5, two_controllers());
    let bus = bus(srv.port());
    let mut devices = open_all(&bus);
    let frame = vec![Rgb { r: 1, g: 2, b: 3 }; 20];
    devices[1]
        .write_frame(Frame::Rgb(&frame))
        .expect("first frame");
    // The first frame reached the server before it goes away.
    assert_eq!(srv.wait_received(2).len(), 2);
    srv.shut_down();
    // Wait for the server's close to reach the client, then the very next frame fails.
    lock(&bus.link.state)
        .client
        .as_ref()
        .expect("still connected")
        .wait_for_peer_close();
    let err = devices[1]
        .write_frame(Frame::Rgb(&frame))
        .expect_err("writes fail once the server is gone");
    assert_eq!(err.code(), ErrorCode::DeviceIo);
    assert_eq!(err.reason(), Some("offline"));
    // The sibling sees the dropped connection too.
    let alpha_frame = vec![Rgb { r: 0, g: 0, b: 0 }; 8];
    let e = devices[0]
        .write_frame(Frame::Rgb(&alpha_frame))
        .expect_err("connection is gone");
    assert_eq!(e.reason(), Some("offline"));
    // Nothing listens any more: the scan is empty, not an error.
    assert!(bus.scan().expect("scan").is_empty());
}

#[test]
fn reopen_after_reconnect_finds_the_controller() {
    let mut srv = FakeServer::start(5, two_controllers());
    let port = srv.port();
    let bus = bus(port);
    let candidates = bus.scan().expect("scan");
    assert_eq!(candidates.len(), 2);
    srv.shut_down();
    assert!(bus.scan().expect("scan").is_empty());
    // The candidate is stale and the server is gone: reopening reports offline.
    let c = &candidates[1];
    let e = OPENRGB_DETECTOR.open(c).err().expect("server gone");
    assert_eq!(e.reason(), Some("offline"));
}

#[test]
fn unsolicited_list_update_is_skipped_and_triggers_rescan() {
    let srv = FakeServer::start(5, two_controllers());
    srv.state.lock().unwrap().inject_update = true;
    let bus = bus(srv.port());
    let calls = Arc::new(AtomicUsize::new(0));
    let c = calls.clone();
    bus.set_change_notifier(Arc::new(move || {
        c.fetch_add(1, Ordering::SeqCst);
    }));
    let devices = open_all(&bus);
    assert_eq!(devices.len(), 2);
    assert!(calls.load(Ordering::SeqCst) >= 1);
}

#[test]
fn no_server_scans_empty() {
    let closed = ClosedPort::new();
    let port = closed.port();
    assert!(bus(port).scan().expect("scan").is_empty());
}

#[test]
fn identical_controllers_get_ordinals() {
    let same = build::sample("Twin", 2, false, 5);
    let srv = FakeServer::start(5, vec![same.clone(), same]);
    let ids: Vec<String> = bus(srv.port())
        .scan()
        .expect("scan")
        .iter()
        .map(|c| match c {
            Candidate::OpenRgb(c) => c.id.to_string(),
            #[allow(unreachable_patterns)]
            _ => unreachable!(),
        })
        .collect();
    assert_eq!(ids.len(), 2);
    assert_eq!(ids[1], format!("{}#2", ids[0]));
}

#[cfg(feature = "hid")]
#[test]
fn natively_driven_controller_is_skipped() {
    let mut msi = build::sample("MSI MYSTIC LIGHT MS_7C84", 2, false, 5);
    msi.location = r"HID: \\?\hid#vid_0db0&pid_0076&mi_00".to_owned();
    let srv = FakeServer::start(5, vec![msi, build::sample("Other", 2, false, 5)]);
    let names = |gate: DriverGate| -> Vec<String> {
        bus_with(srv.port(), gate, Duration::from_secs(3600))
            .scan()
            .expect("scan")
            .iter()
            .map(Candidate::label)
            .collect()
    };
    let allowed = names(DriverGate::allow_all());
    assert_eq!(allowed.len(), 1);
    assert!(allowed[0].contains("Other"));
    let mut gate = DriverGate::allow_all();
    gate.disable.insert("msi_mysticlight".to_owned());
    assert_eq!(names(gate.clone()).len(), 2);

    // Switching the native driver off while the bus runs hands the controller over.
    let live = bus(srv.port());
    assert_eq!(live.scan().expect("scan").len(), 1);
    live.gate.set(gate);
    assert_eq!(live.scan().expect("scan").len(), 2);
}

#[test]
fn timer_requests_rescans() {
    let closed = ClosedPort::new();
    let port = closed.port();
    let bus = bus_with(port, DriverGate::allow_all(), Duration::from_millis(20));
    let calls = Arc::new(AtomicUsize::new(0));
    let c = calls.clone();
    bus.set_change_notifier(Arc::new(move || {
        c.fetch_add(1, Ordering::SeqCst);
    }));
    let deadline = Instant::now() + Duration::from_secs(5);
    while calls.load(Ordering::SeqCst) < 2 && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(calls.load(Ordering::SeqCst) >= 2);
    drop(bus);
}

#[test]
fn empty_zones_are_skipped_and_types_mapped() {
    let mut c = build::sample("x", 0, false, 5);
    c.zones[1].leds_count = 0;
    let zones = build_zones(&c).expect("zones");
    assert_eq!(zones.len(), 1);
    assert_eq!(kind_from_type(5), DeviceKind::Keyboard);
    assert_eq!(kind_from_type(21), DeviceKind::Other);
    assert_eq!(kind_from_type(-1), DeviceKind::Other);
    // LED count disagreeing with the zones is rejected.
    c.leds.push(proto::LedData {
        name: "extra".into(),
        value: 0,
    });
    assert_eq!(
        build_zones(&c).expect_err("mismatch").code(),
        ErrorCode::DeviceIo
    );
}
