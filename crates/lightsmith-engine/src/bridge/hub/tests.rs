// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! Hub unit tests: the scenarios of "Attach, poll and status methods", "Attach input is
//! validated", "Devices of a lost host go offline", "The host is one connection of the console
//! user" and the `sdk-bridge-ownership` spec, with a manual clock.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use lightsmith_core::{DeviceKind, ErrorCode, NameGlob, Rgb};
use lightsmith_drivers::sdk::SdkLink;
use lightsmith_drivers::{Candidate, DriverGate, classify_open_error};
use lightsmith_proto::bridge::{
    BridgeAttachParams, BridgeCaller, BridgeCommandKind, BridgeConfigParams, BridgeDevice,
    BridgeDeviceState, BridgeHostInfo, BridgeOffer, BridgeResult, BridgeState, BridgeZone, UsbIds,
};

use super::*;
use crate::bridge::config::{BridgePrefs, Prefer};

pub(crate) struct ManualClock {
    base: Instant,
    ms: AtomicU64,
}

impl ManualClock {
    pub(crate) fn new() -> Arc<Self> {
        Arc::new(Self {
            base: Instant::now(),
            ms: AtomicU64::new(0),
        })
    }

    pub(crate) fn advance(&self, d: Duration) {
        self.ms.fetch_add(millis(d), Ordering::SeqCst);
    }
}

impl Clock for ManualClock {
    fn now(&self) -> Instant {
        self.base + Duration::from_millis(self.ms.load(Ordering::SeqCst))
    }
}

struct FakeConsole(Arc<Mutex<Option<u32>>>);

impl ConsoleOracle for FakeConsole {
    fn session(&self) -> Option<u32> {
        *self.0.lock().expect("lock")
    }
    fn signed_in(&self) -> bool {
        self.session().is_some()
    }
}

fn gate(drivers: &[&str]) -> DriverGate {
    DriverGate {
        experimental: false,
        enable: drivers.iter().map(|d| (*d).to_owned()).collect(),
        disable: Default::default(),
    }
}

struct Fixture {
    hub: Arc<Hub>,
    clock: Arc<ManualClock>,
    natives: Arc<Mutex<Vec<NativeDev>>>,
}

fn fixture_with(
    prefs: BridgesConfig,
    console: Option<Arc<Mutex<Option<u32>>>>,
    budget: usize,
) -> Fixture {
    let clock = ManualClock::new();
    let hub = Hub::new(HubConfig {
        console: console.map(|c| Box::new(FakeConsole(c)) as Box<dyn ConsoleOracle>),
        loopback: true,
        gate: gate(&["sdk_loopback", "sdk_icue", "sdk_chroma"]),
        prefs,
        budget,
        clock: Arc::clone(&clock) as Arc<dyn Clock>,
    });
    let natives = Arc::new(Mutex::new(Vec::new()));
    let n = Arc::clone(&natives);
    hub.set_natives(Box::new(move || n.lock().expect("lock").clone()));
    Fixture {
        hub,
        clock,
        natives,
    }
}

fn fixture() -> Fixture {
    fixture_with(BridgesConfig::new(), None, ANSWER_BUDGET)
}

fn device(key: &str, name: &str, kind: &str, leds: u32) -> BridgeDevice {
    BridgeDevice {
        key: key.into(),
        name: name.into(),
        vendor: String::new(),
        kind: kind.into(),
        model: None,
        usb: None,
        serial: None,
        min_frame_interval_ms: None,
        zones: vec![BridgeZone::Linear {
            name: "Zone".into(),
            leds,
        }],
    }
}

fn offer(name: &str, state: BridgeState, devices: Vec<BridgeDevice>) -> BridgeOffer {
    BridgeOffer {
        name: name.into(),
        state,
        message: None,
        hint: None,
        devices,
    }
}

fn params(bridges: Vec<BridgeOffer>) -> BridgeAttachParams {
    BridgeAttachParams {
        protocol: 1,
        host: BridgeHostInfo {
            version: "test".into(),
        },
        bridges,
        caller: Some(BridgeCaller {
            pid: Some(42),
            session: Some(1),
            user: Some("PC\\user".into()),
        }),
    }
}

fn strip_params() -> BridgeAttachParams {
    params(vec![offer(
        "loopback",
        BridgeState::Ok,
        vec![device("strip", "Loopback Strip", "led_strip", 3)],
    )])
}

fn ids(hub: &Hub) -> Vec<DeviceId> {
    hub.candidates()
        .into_iter()
        .filter_map(|c| match c {
            Candidate::Sdk(s) => Some(s.device.id().clone()),
            #[allow(unreachable_patterns)]
            _ => None,
        })
        .collect()
}

fn attach(f: &Fixture, conn: u64, p: &BridgeAttachParams) -> Result<(BridgeAttachResult, Effects)> {
    let r = f.hub.attach(conn, p);
    // Successive attaches in a test are one second apart (rate limit).
    f.clock.advance(Duration::from_secs(1));
    r
}

fn native(id: &str, kind: Option<DeviceKind>) -> NativeDev {
    NativeDev {
        id: id.parse().expect("id"),
        kind,
    }
}

const RED: Rgb = Rgb::new(255, 0, 0);
const BLUE: Rgb = Rgb::new(0, 0, 255);

#[test]
fn config_reports_enabled_bridges_and_checks_the_protocol() {
    let f = fixture();
    let c = f
        .hub
        .config(&BridgeConfigParams { protocol: 1 })
        .expect("config");
    let enabled: Vec<&str> = c
        .bridges
        .iter()
        .filter(|b| b.enabled)
        .map(|b| b.name.as_str())
        .collect();
    assert_eq!(enabled, ["icue", "chroma", "loopback"]);
    assert_eq!((c.poll_wait_ms, c.stale_after_ms), (2000, 10_000));
    let e = f
        .hub
        .config(&BridgeConfigParams { protocol: 2 })
        .expect_err("protocol");
    assert_eq!(
        (e.code(), e.reason()),
        (ErrorCode::Unsupported, Some("bridge_protocol"))
    );
    let e = f
        .hub
        .attach(
            1,
            &BridgeAttachParams {
                protocol: 0,
                ..strip_params()
            },
        )
        .expect_err("p");
    assert_eq!(e.reason(), Some("bridge_protocol"));

    // Default configuration: nothing is enabled, and the loopback bridge needs an instance.
    let hub = Hub::new(HubConfig {
        console: None,
        loopback: false,
        gate: DriverGate::default(),
        prefs: BridgesConfig::new(),
        budget: ANSWER_BUDGET,
        clock: Arc::new(SystemClock),
    });
    let c = hub
        .config(&BridgeConfigParams { protocol: 1 })
        .expect("config");
    assert_eq!(c.bridges.len(), 6);
    assert!(c.bridges.iter().all(|b| !b.enabled));
    assert!(hub.warning().is_none());
}

#[test]
fn frame_delivery_coalescing_and_results() {
    let f = fixture();
    let (r, fx) = attach(&f, 1, &strip_params()).expect("attach");
    assert!(fx.rescan_sdk && fx.link_lost.is_empty());
    assert_eq!(r.devices.len(), 1);
    assert_eq!(r.devices[0].state, BridgeDeviceState::Published);
    let id = r.devices[0].id.clone();
    assert_eq!(ids(&f.hub), std::slice::from_ref(&id));
    assert_eq!(f.hub.open(&id).expect("open").led_count(), 3);

    // Coalescing: three frames between two polls, only the newest is sent.
    f.hub.submit(&id, &[RED; 3]).expect("submit");
    f.hub
        .submit(&id, &[Rgb::new(0, 255, 0); 3])
        .expect("submit");
    f.hub.submit(&id, &[BLUE; 3]).expect("submit");
    let started = Instant::now();
    let p = f.hub.poll_wait(1, 2000).expect("poll");
    assert!(started.elapsed() < Duration::from_millis(500));
    assert_eq!(p.commands.len(), 1);
    let c = &p.commands[0];
    assert_eq!(
        (c.bridge.as_str(), c.key.as_str(), c.kind),
        ("loopback", "strip", BridgeCommandKind::Frame)
    );
    assert_eq!(c.colors.as_deref(), Some("0000ff0000ff0000ff"));
    let seq = c.seq;

    // Failed result for the newest seq: error; an older seq is ignored; ok clears it.
    let res = |seq, ok| BridgeResult {
        bridge: "loopback".into(),
        key: "strip".into(),
        seq,
        ok,
        message: (!ok).then(|| "SDK said no\u{7}".into()),
    };
    let fx = f
        .hub
        .poll_results(1, &[res(seq - 1, false)])
        .expect("results");
    assert!(fx.results.is_empty());
    let fx = f.hub.poll_results(1, &[res(seq, false)]).expect("results");
    assert_eq!(fx.results, [(id.clone(), Some("SDK said no".to_owned()))]);
    let fx = f.hub.poll_results(1, &[res(seq, true)]).expect("results");
    assert_eq!(fx.results, [(id.clone(), None)]);
    let fx = f.hub.poll_results(1, &[res(seq, true)]).expect("results");
    assert!(fx.results.is_empty(), "only changes are reported");
}

#[test]
fn poll_returns_soon_after_a_frame_and_clamps_the_wait() {
    let f = fixture();
    let (r, _) = attach(&f, 1, &strip_params()).expect("attach");
    let id = r.devices[0].id.clone();
    let hub = Arc::clone(&f.hub);
    let waiter = std::thread::spawn(move || {
        let t = Instant::now();
        let p = hub.poll_wait(1, 2000).expect("poll");
        (t.elapsed(), p.commands.len())
    });
    std::thread::sleep(Duration::from_millis(100));
    let submitted = Instant::now();
    f.hub.submit(&id, &[RED; 3]).expect("submit");
    let (elapsed, n) = waiter.join().expect("join");
    assert_eq!(n, 1);
    assert!(
        submitted.elapsed() < Duration::from_millis(300),
        "{elapsed:?}"
    );

    let t = Instant::now();
    let p = f.hub.poll_wait(1, 60_000).expect("poll");
    assert!(p.commands.is_empty());
    let waited = t.elapsed();
    assert!(
        waited >= Duration::from_millis(1900) && waited < Duration::from_millis(2600),
        "{waited:?}"
    );
}

#[test]
fn answer_budget_keeps_the_rest_for_the_next_poll() {
    // Each frame is 4 LEDs = 24 characters plus the per-command overhead; this budget fits
    // two.
    let budget = 2 * (24 + COMMAND_OVERHEAD) + 10;
    let f = fixture_with(BridgesConfig::new(), None, budget);
    let devices = (0..3)
        .map(|i| device(&format!("d{i}"), &format!("Dev {i}"), "light", 4))
        .collect();
    let (r, _) = attach(
        &f,
        1,
        &params(vec![offer("loopback", BridgeState::Ok, devices)]),
    )
    .expect("attach");
    for d in &r.devices {
        f.hub.submit(&d.id, &[RED; 4]).expect("submit");
    }
    let first = f.hub.poll_wait(1, 0).expect("poll");
    assert_eq!(first.commands.len(), 2);
    let used: usize = first
        .commands
        .iter()
        .map(|c| COMMAND_OVERHEAD + c.colors.as_ref().map_or(0, String::len))
        .sum();
    assert!(used <= budget);
    // A newer frame for the first device queues behind the one left over.
    f.hub.submit(&r.devices[0].id, &[BLUE; 4]).expect("submit");
    let second = f.hub.poll_wait(1, 0).expect("poll");
    assert_eq!(second.commands.len(), 2);
    assert_eq!(second.commands[0].key, first_missing(&first, &r));
    assert_eq!(second.commands[1].key, "d0");
}

fn first_missing(p: &BridgePollResult, r: &BridgeAttachResult) -> String {
    r.devices
        .iter()
        .map(|d| d.key.clone())
        .find(|k| !p.commands.iter().any(|c| &c.key == k))
        .expect("one left")
}

#[test]
fn attach_input_is_validated() {
    let f = fixture();
    let big = params(vec![offer(
        "loopback",
        BridgeState::Ok,
        vec![
            device("ok", "Fine", "light", 10),
            device("big", "Too big", "light", 4097),
        ],
    )]);
    let e = attach(&f, 1, &big).expect_err("too many LEDs");
    assert_eq!(e.code(), ErrorCode::InvalidParams);
    assert!(
        ids(&f.hub).is_empty(),
        "nothing of that attach is published"
    );

    let disabled = params(vec![offer("aura", BridgeState::Ok, vec![])]);
    let e = attach(&f, 1, &disabled).expect_err("disabled");
    assert_eq!(e.code(), ErrorCode::InvalidParams);

    // Attach flood: the second call within one second is refused.
    f.hub.attach(1, &strip_params()).expect("attach");
    let e = f.hub.attach(1, &strip_params()).expect_err("flood");
    assert_eq!(e.code(), ErrorCode::RateLimited);
    f.clock.advance(Duration::from_secs(1));
    // At most ten per minute (refused attempts above count too).
    for _ in 0..7 {
        attach(&f, 1, &strip_params()).expect("attach");
    }
    f.clock.advance(Duration::from_secs(1));
    let e = f
        .hub
        .attach(1, &strip_params())
        .expect_err("ten per minute");
    assert_eq!(e.code(), ErrorCode::RateLimited);
    f.clock.advance(Duration::from_secs(60));
    attach(&f, 1, &strip_params()).expect("a minute later");
}

#[test]
fn one_host_bound_to_its_connection() {
    let f = fixture();
    attach(&f, 1, &strip_params()).expect("attach");
    let e = attach(&f, 2, &strip_params()).expect_err("second host");
    assert_eq!(
        (e.code(), e.reason()),
        (ErrorCode::AlreadyExists, Some("bridge_host_attached"))
    );
    let e = f.hub.poll_results(2, &[]).expect_err("other connection");
    assert_eq!(
        (e.code(), e.reason()),
        (ErrorCode::InvalidParams, Some("bridge_not_attached"))
    );
    let e = f.hub.poll_wait(2, 2000).expect_err("other connection");
    assert_eq!(e.reason(), Some("bridge_not_attached"));
    let s = f.hub.status(0, true);
    assert!(s.host.attached);
    assert_eq!(
        (s.host.pid, s.host.user.as_deref()),
        (Some(42), Some("PC\\user"))
    );

    // Restart after a crash: the connection closes, a new host attaches a second later.
    f.hub.connection_closed(1);
    assert!(!f.hub.status(0, true).host.attached);
    attach(&f, 2, &strip_params()).expect("new host");
    // Embedded clients (connection 0) cannot attach.
    f.hub.connection_closed(2);
    assert!(attach(&f, 0, &strip_params()).is_err());
}

#[test]
fn service_mode_needs_the_console_session() {
    let console = Arc::new(Mutex::new(Some(1)));
    let f = fixture_with(
        BridgesConfig::new(),
        Some(Arc::clone(&console)),
        ANSWER_BUDGET,
    );
    let mut remote = strip_params();
    remote.caller = Some(BridgeCaller {
        pid: Some(7),
        session: Some(3),
        user: None,
    });
    let e = attach(&f, 1, &remote).expect_err("remote session");
    assert_eq!(
        (e.code(), e.reason()),
        (
            ErrorCode::PermissionDenied,
            Some("bridge_not_console_session")
        )
    );
    let mut none = strip_params();
    none.caller = None;
    assert_eq!(
        attach(&f, 1, &none).expect_err("no caller").code(),
        ErrorCode::PermissionDenied
    );
    attach(&f, 1, &strip_params()).expect("console session");

    // The console session changes: the host is detached.
    *console.lock().expect("lock") = Some(5);
    let fx = f.hub.tick();
    assert_eq!(fx.link_lost.len(), 1);
    assert!(!f.hub.status(0, true).host.attached);

    // Nobody signed in: the warning says so.
    *console.lock().expect("lock") = None;
    let w = f.hub.warning().expect("warning");
    assert_eq!(w.code, HOST_MISSING);
    assert_eq!(w.hint.as_deref(), Some(NOBODY_SIGNED_IN_HINT));
}

#[test]
fn lost_host_keeps_devices_offline_and_resends_the_last_frame() {
    let f = fixture();
    let (r, _) = attach(&f, 1, &strip_params()).expect("attach");
    let id = r.devices[0].id.clone();
    f.hub.submit(&id, &[RED; 3]).expect("submit");
    assert_eq!(f.hub.poll_wait(1, 0).expect("poll").commands.len(), 1);
    assert!(f.hub.warning().is_none());

    // Host killed: the device is lost (offline, hint names `lightsmith bridge run`) but listed.
    let fx = f.hub.connection_closed(1);
    assert_eq!(fx.link_lost.len(), 1);
    let (lost, err) = &fx.link_lost[0];
    assert_eq!(lost, &id);
    assert_eq!(
        classify_open_error(err),
        Some(lightsmith_core::DeviceStatus::Offline)
    );
    assert!(
        err.hint()
            .is_some_and(|h| h.contains("lightsmith bridge run"))
    );
    assert_eq!(
        ids(&f.hub),
        std::slice::from_ref(&id),
        "still listed with its zones"
    );
    assert!(f.hub.submit(&id, &[BLUE; 3]).is_err());
    assert!(f.hub.open(&id).is_err());
    let w = f.hub.warning().expect("warning");
    assert_eq!(w.hint.as_deref(), Some(NO_HOST_HINT));
    let s = f.hub.status(0, true);
    assert_eq!(
        s.bridges
            .iter()
            .find(|b| b.name == "loopback")
            .map(|b| b.state),
        Some(BridgeState::NoHost)
    );

    // Host returns with the same device: the last frame is queued without a new request.
    let (r2, fx) = attach(&f, 2, &strip_params()).expect("attach");
    assert_eq!(r2.devices[0].id, id, "same key, same id");
    assert!(fx.rescan_sdk);
    let p = f.hub.poll_wait(2, 0).expect("poll");
    assert_eq!(p.commands.len(), 1);
    assert_eq!(p.commands[0].colors.as_deref(), Some("ff0000ff0000ff0000"));
}

#[test]
fn vendor_app_restart_and_devices_no_longer_offered() {
    let f = fixture();
    let two = |state| {
        params(vec![offer(
            "loopback",
            state,
            vec![device("a", "A", "light", 2), device("b", "B", "light", 2)],
        )])
    };
    let (r, _) = attach(&f, 1, &two(BridgeState::Ok)).expect("attach");
    for d in &r.devices {
        f.hub.submit(&d.id, &[RED; 2]).expect("submit");
    }
    f.hub.poll_wait(1, 0).expect("poll");

    // The vendor app stops: devices go offline (with the vendor hint) and stay listed.
    let mut stopped = params(vec![offer("loopback", BridgeState::AppNotRunning, vec![])]);
    stopped.bridges[0].hint = Some("Start the app.".into());
    let (_, fx) = attach(&f, 1, &stopped).expect("attach");
    assert_eq!(fx.link_lost.len(), 2);
    assert_eq!(fx.link_lost[0].1.hint(), Some("Start the app."));
    assert_eq!(ids(&f.hub).len(), 2);
    let s = f.hub.status(0, true);
    let lb = s
        .bridges
        .iter()
        .find(|b| b.name == "loopback")
        .expect("loopback");
    assert_eq!(lb.state, BridgeState::AppNotRunning);
    assert_eq!(lb.hint.as_deref(), Some("Start the app."));

    // Back to ok with the same devices: each gets its current frame again.
    attach(&f, 1, &two(BridgeState::Ok)).expect("attach");
    assert_eq!(f.hub.poll_wait(1, 0).expect("poll").commands.len(), 2);

    // A later attach leaves out `b`: it is removed.
    let one = params(vec![offer(
        "loopback",
        BridgeState::Ok,
        vec![device("a", "A", "light", 2)],
    )]);
    attach(&f, 1, &one).expect("attach");
    assert_eq!(ids(&f.hub), [r.devices[0].id.clone()]);

    // A bridge left out of the attach is `error`; its devices lose their link and, since
    // the host no longer runs that bridge, are dropped (review B1).
    let (_, fx) = attach(&f, 1, &params(vec![])).expect("attach");
    assert_eq!(fx.link_lost.len(), 1);
    let s = f.hub.status(0, true);
    let lb = s
        .bridges
        .iter()
        .find(|b| b.name == "loopback")
        .expect("loopback");
    assert_eq!(lb.state, BridgeState::Error);
    assert!(ids(&f.hub).is_empty());
}

fn many(prefix: &str, n: usize) -> Vec<BridgeDevice> {
    (0..n)
        .map(|i| {
            device(
                &format!("{prefix}{i}"),
                &format!("Dev {prefix}{i}"),
                "light",
                1,
            )
        })
        .collect()
}

#[test]
fn bridges_that_are_not_ok_cannot_grow_the_device_list() {
    let f = fixture();
    // A host that never was `ok` adds nothing, however many keys it sends.
    for prefix in ["a", "b"] {
        let p = params(vec![offer(
            "loopback",
            BridgeState::AppNotRunning,
            many(prefix, 64),
        )]);
        let (r, _) = attach(&f, 1, &p).expect("attach");
        assert!(r.devices.is_empty());
        assert!(ids(&f.hub).is_empty());
    }
    // One known device from an `ok` attach.
    let (r, _) = attach(
        &f,
        1,
        &params(vec![offer("loopback", BridgeState::Ok, many("k", 1))]),
    )
    .expect("attach");
    let known = r.devices[0].id.clone();
    // Two non-ok attaches with different new keys: the known device stays (offline), no
    // unknown key is inserted.
    for prefix in ["c", "d"] {
        let mut devices = many(prefix, 63);
        devices.push(device("k0", "Dev k0", "light", 1));
        let p = params(vec![offer("loopback", BridgeState::Error, devices)]);
        let (r, _) = attach(&f, 1, &p).expect("attach");
        assert_eq!(r.devices.len(), 1);
        assert_eq!(ids(&f.hub), std::slice::from_ref(&known));
    }
    // Every bridge at its limit stays within bridges x 64 in total.
    let full = params(vec![
        offer("loopback", BridgeState::Ok, many("x", 64)),
        offer("icue", BridgeState::Ok, many("y", 64)),
        offer("chroma", BridgeState::Ok, many("z", 64)),
    ]);
    attach(&f, 1, &full).expect("attach");
    let cap = lightsmith_drivers::sdk::spec::specs(true).count() * MAX_DEVICES_PER_BRIDGE;
    let n = f
        .hub
        .status(0, true)
        .bridges
        .iter()
        .map(|b| b.devices.len())
        .sum::<usize>();
    assert!(n <= cap && n == 3 * 64, "{n} devices, cap {cap}");
    let p = params(vec![offer("loopback", BridgeState::Error, many("w", 64))]);
    attach(&f, 1, &p).expect("attach");
    let n = f
        .hub
        .status(0, true)
        .bridges
        .iter()
        .map(|b| b.devices.len())
        .sum::<usize>();
    assert_eq!(
        n, 64,
        "icue and chroma were left out, loopback kept its known devices"
    );
}

#[test]
fn many_releases_stay_within_the_answer_budget() {
    let budget = 4 * COMMAND_OVERHEAD;
    let f = fixture_with(BridgesConfig::new(), None, budget);
    let (r, _) = attach(
        &f,
        1,
        &params(vec![offer("loopback", BridgeState::Ok, many("r", 64))]),
    )
    .expect("attach");
    for d in &r.devices {
        f.hub.release(&d.id);
    }
    let mut served = 0;
    while served < 64 {
        let p = f.hub.poll_wait(1, 0).expect("poll");
        assert!(!p.commands.is_empty());
        assert!(p.commands.len() <= 4, "{}", p.commands.len());
        let bytes = serde_json::to_vec(&p).expect("json").len();
        assert!(bytes <= budget, "{bytes} > {budget}");
        served += p.commands.len();
    }
    assert_eq!(served, 64);
}

#[test]
fn a_new_layout_reopens_the_device_and_old_frames_are_refused() {
    let f = fixture();
    let (r, _) = attach(&f, 1, &strip_params()).expect("attach");
    let id = r.devices[0].id.clone();
    f.hub.submit(&id, &[RED; 3]).expect("submit");
    // Same key, still `ok`, now 5 LEDs: the worker must reopen with the new record.
    let p = params(vec![offer(
        "loopback",
        BridgeState::Ok,
        vec![device("strip", "Loopback Strip", "led_strip", 5)],
    )]);
    let (_, fx) = attach(&f, 1, &p).expect("attach");
    assert_eq!(fx.link_lost.len(), 1);
    assert_eq!(fx.link_lost[0].0, id);
    assert_eq!(
        classify_open_error(&fx.link_lost[0].1),
        Some(lightsmith_core::DeviceStatus::Offline)
    );
    assert!(
        f.hub.poll_wait(1, 0).expect("poll").commands.is_empty(),
        "the old-length frame is dropped"
    );
    // A frame of the old length is refused (offline: the worker reopens).
    let e = f.hub.submit(&id, &[RED; 3]).expect_err("old layout");
    assert_eq!(
        classify_open_error(&e),
        Some(lightsmith_core::DeviceStatus::Offline)
    );
    assert_eq!(f.hub.open(&id).expect("open").led_count(), 5);
    f.hub.submit(&id, &[RED; 5]).expect("new layout");
    // A zone rename with the same LED count is a new layout too.
    let mut p = params(vec![offer(
        "loopback",
        BridgeState::Ok,
        vec![device("strip", "Loopback Strip", "led_strip", 5)],
    )]);
    p.bridges[0].devices[0].zones = vec![BridgeZone::Linear {
        name: "Other".into(),
        leds: 5,
    }];
    let (_, fx) = attach(&f, 1, &p).expect("attach");
    assert_eq!(fx.link_lost.len(), 1);
    // The same layout again: nothing to reopen.
    let (_, fx) = attach(&f, 1, &p).expect("attach");
    assert!(fx.link_lost.is_empty());
}

#[test]
fn reattach_while_reachable_resends_the_last_frame() {
    // Design D3: a device that stays reachable across an attach (the host reconnected its
    // SDK after sleep) gets its last frame again; devices that went offline get theirs from
    // the worker re-applying on reopen.
    let f = fixture();
    let (r, _) = attach(&f, 1, &strip_params()).expect("attach");
    let id = r.devices[0].id.clone();
    f.hub.submit(&id, &[RED; 3]).expect("submit");
    assert_eq!(f.hub.poll_wait(1, 0).expect("poll").commands.len(), 1);
    let (_, fx) = attach(&f, 1, &strip_params()).expect("attach");
    assert!(fx.link_lost.is_empty());
    let p = f.hub.poll_wait(1, 0).expect("poll");
    assert_eq!(p.commands.len(), 1);
    assert_eq!(p.commands[0].colors.as_deref(), Some("ff0000ff0000ff0000"));
}

#[test]
fn stale_host_is_detached() {
    let f = fixture();
    attach(&f, 1, &strip_params()).expect("attach");
    f.hub.poll_wait(1, 0).expect("poll");
    f.clock.advance(Duration::from_secs(9));
    assert!(f.hub.tick().link_lost.is_empty());
    f.hub.poll_results(1, &[]).expect("poll");
    f.clock.advance(Duration::from_secs(9));
    assert!(f.hub.status(0, true).host.attached);
    f.clock.advance(Duration::from_secs(1));
    assert_eq!(f.hub.tick().link_lost.len(), 1);
    assert!(!f.hub.status(0, true).host.attached);
    assert!(f.hub.poll_results(1, &[]).is_err());
}

#[test]
fn release_is_queued_and_clears_the_last_frame() {
    let f = fixture();
    let (r, _) = attach(&f, 1, &strip_params()).expect("attach");
    let id = r.devices[0].id.clone();
    f.hub.submit(&id, &[RED; 3]).expect("submit");
    f.hub.release(&id);
    let p = f.hub.poll_wait(1, 0).expect("poll");
    assert_eq!(p.commands.len(), 1);
    assert_eq!(p.commands[0].kind, BridgeCommandKind::Release);
    assert!(p.commands[0].colors.is_none());
    attach(&f, 1, &strip_params()).expect("attach");
    assert!(
        f.hub.poll_wait(1, 0).expect("poll").commands.is_empty(),
        "nothing to resend"
    );
}

// ----- ownership (sdk-bridge-ownership spec) ------------------------------------------------

fn icue_params(devices: Vec<BridgeDevice>) -> BridgeAttachParams {
    params(vec![offer("icue", BridgeState::Ok, devices)])
}

fn with_usb(mut d: BridgeDevice, vid: u16, pid: u16) -> BridgeDevice {
    d.usb = Some(UsbIds { vid, pid });
    d
}

#[test]
fn exact_match_native_preferred_names_the_native_device() {
    let f = fixture();
    f.natives
        .lock()
        .expect("lock")
        .push(native("hid:1b1c:1b2d:k", Some(DeviceKind::Keyboard)));
    let (r, _) = attach(
        &f,
        1,
        &icue_params(vec![with_usb(
            device("k", "K95", "keyboard", 4),
            0x1b1c,
            0x1b2d,
        )]),
    )
    .expect("attach");
    assert_eq!(r.devices[0].state, BridgeDeviceState::Suppressed);
    assert_eq!(
        r.devices[0].reason.as_deref(),
        Some("native: hid:1b1c:1b2d:k")
    );
    assert!(ids(&f.hub).is_empty());
    let s = f.hub.status(0, true);
    let d = &s
        .bridges
        .iter()
        .find(|b| b.name == "icue")
        .expect("icue")
        .devices[0];
    assert_eq!(
        (d.state, d.reason.as_deref()),
        (
            BridgeDeviceState::Suppressed,
            Some("native: hid:1b1c:1b2d:k")
        )
    );
}

#[test]
fn native_wins_by_default_in_any_status() {
    let f = fixture();
    // A native Corsair keyboard that never opened (busy): its kind is unknown.
    f.natives
        .lock()
        .expect("lock")
        .push(native("hid:1b1c:1b11:k", None));
    let (r, _) = attach(
        &f,
        1,
        &icue_params(vec![
            device("k", "K70", "keyboard", 4),
            device("c", "H150i", "cooler", 4),
        ]),
    )
    .expect("attach");
    assert!(
        r.devices
            .iter()
            .all(|d| d.state == BridgeDeviceState::Suppressed)
    );
    // Once it is known to be a keyboard, the cooler (other kind group) is published.
    *f.natives.lock().expect("lock") = vec![native("hid:1b1c:1b11:k", Some(DeviceKind::Keyboard))];
    let published = ids(&f.hub);
    assert_eq!(published.len(), 1);
    let s = f.hub.status(0, true);
    let icue = s.bridges.iter().find(|b| b.name == "icue").expect("icue");
    let cooler = icue.devices.iter().find(|d| d.key == "c").expect("cooler");
    assert_eq!(cooler.state, BridgeDeviceState::Published);
    assert_eq!(Some(&cooler.id.clone().expect("id")), published.first());
    // The busy hint of the native device names `prefer = "bridge"`.
    let hint = f
        .hub
        .busy_hint(&"hid:1b1c:1b11:k".parse().expect("id"))
        .expect("hint");
    assert!(
        hint.contains("[bridges.icue] prefer = \"bridge\""),
        "{hint}"
    );
    assert!(
        f.hub
            .busy_hint(&"hid:0b05:1866:k".parse().expect("id"))
            .is_none(),
        "aura is off"
    );
}

#[test]
fn native_appearing_later_suppresses_and_drops_pending_frames() {
    let f = fixture();
    let (r, _) = attach(&f, 1, &icue_params(vec![device("k", "K70", "keyboard", 4)])).expect("a");
    let id = r.devices[0].id.clone();
    assert_eq!(r.devices[0].state, BridgeDeviceState::Published);
    f.hub.submit(&id, &[RED; 4]).expect("submit");
    let n = native("hid:1b1c:1b11:k", Some(DeviceKind::Keyboard));
    assert!(f.hub.concerns(&n.id));
    f.natives.lock().expect("lock").push(n);
    assert!(ids(&f.hub).is_empty(), "removed by the next sdk scan");
    assert!(
        f.hub.poll_wait(1, 0).expect("poll").commands.is_empty(),
        "no frame after suppression"
    );
    assert!(f.hub.submit(&id, &[RED; 4]).is_err());
}

#[test]
fn skip_and_include_by_name() {
    let mut prefs = BridgesConfig::new();
    prefs.insert(
        "icue".into(),
        BridgePrefs {
            skip: vec![NameGlob::new("*Vengeance*").expect("glob")],
            include: vec![NameGlob::new("*K100*").expect("glob")],
            ..BridgePrefs::default()
        },
    );
    let f = fixture_with(prefs, None, ANSWER_BUDGET);
    f.natives
        .lock()
        .expect("lock")
        .push(native("hid:1b1c:1b7c:k", Some(DeviceKind::Keyboard)));
    let (r, _) = attach(
        &f,
        1,
        &icue_params(vec![
            device("ram", "Vengeance RGB PRO", "dram", 10),
            device("kb", "K100 RGB", "keyboard", 4),
        ]),
    )
    .expect("attach");
    let state = |k: &str| r.devices.iter().find(|d| d.key == k).map(|d| d.state);
    assert_eq!(state("ram"), Some(BridgeDeviceState::Skipped));
    assert_eq!(state("kb"), Some(BridgeDeviceState::Published));
}

#[test]
fn prefer_bridge_hands_the_brand_over_and_back() {
    let mut prefs = BridgesConfig::new();
    prefs.insert(
        "chroma".into(),
        BridgePrefs {
            prefer: Prefer::Bridge,
            ..BridgePrefs::default()
        },
    );
    let f = fixture_with(prefs, None, ANSWER_BUDGET);
    let mouse_id: DeviceId = "hid:1532:0099:m".parse().expect("id");
    f.natives
        .lock()
        .expect("lock")
        .push(native("hid:1532:0099:m", Some(DeviceKind::Mouse)));
    let chroma = || {
        params(vec![offer(
            "chroma",
            BridgeState::Ok,
            vec![device("mouse", "Mouse", "mouse", 1)],
        )])
    };
    let (r, fx) = f.hub.attach(1, &chroma()).expect("attach");
    assert!(!fx.remove_native);
    assert_eq!(
        r.devices[0].state,
        BridgeDeviceState::Suppressed,
        "no second writer before the hand-over"
    );
    assert!(!f.hub.blocks_native(&mouse_id));

    f.clock.advance(Duration::from_secs(9));
    assert!(!f.hub.tick().remove_native);
    f.hub.poll_results(1, &[]).expect("poll");
    f.clock.advance(Duration::from_secs(1));
    let fx = f.hub.tick();
    assert!(
        fx.remove_native && fx.rescan_sdk,
        "ok for 10 s: native devices go"
    );
    assert!(f.hub.blocks_native(&mouse_id));
    assert_eq!(ids(&f.hub).len(), 1, "the bridge mouse is published");
    assert!(!f.hub.blocks_native(&"hid:046d:c08b:m".parse().expect("id")));

    // Short outage: the host is killed and attaches again 5 s later.
    f.hub.connection_closed(1);
    f.clock.advance(Duration::from_secs(5));
    assert!(!f.hub.tick().rescan_all);
    assert!(
        f.hub.blocks_native(&mouse_id),
        "native mouse not published in between"
    );
    f.hub.attach(2, &chroma()).expect("attach");
    f.clock.advance(Duration::from_secs(5));
    f.hub.poll_results(2, &[]).expect("poll");
    assert!(!f.hub.tick().rescan_all);
    assert!(f.hub.blocks_native(&mouse_id));

    // Bridge lost for more than 30 s: the brand goes back.
    f.hub.connection_closed(2);
    f.clock.advance(Duration::from_secs(29));
    assert!(!f.hub.tick().rescan_all);
    f.clock.advance(Duration::from_secs(1));
    assert!(f.hub.tick().rescan_all);
    assert!(!f.hub.blocks_native(&mouse_id));
}
