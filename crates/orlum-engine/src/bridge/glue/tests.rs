// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Engine-level bridge tests: a real engine (`run` mode, test instance, loopback bridge), the
//! request handler and the workers. Nothing here touches hardware or a vendor SDK.

use std::sync::Arc;
use std::time::{Duration, Instant};

use orlum_core::paths::Paths;
use orlum_core::{DeviceId, DeviceStatus, ErrorCode};
use orlum_proto::bridge::{
    BridgeAttachParams, BridgeCaller, BridgeConfigParams, BridgeDevice, BridgeHostInfo,
    BridgeOffer, BridgePollParams, BridgePollResult, BridgeState, BridgeStatusParams, BridgeZone,
};
use orlum_proto::session::RequestHandler;
use orlum_proto::types::{
    ClientInfo, ClientKind, Notification, Outcome, Request, Response, SetColorParams, capabilities,
};

use crate::engine::{Engine, EngineOptions, HostMode};

fn engine(mode: HostMode, toml: &str) -> Arc<Engine> {
    let (config, warnings) = crate::config::load_str(toml);
    assert!(warnings.is_empty(), "{warnings:?}");
    let root = std::env::temp_dir().join(format!(
        "orlum-bridge-test-{}-{}",
        std::process::id(),
        fastrand::u64(..)
    ));
    let engine = Engine::new(EngineOptions {
        mode,
        paths: Paths::from_root(root),
        instance: Some("bridge-test".to_owned()),
        virtual_override: false,
        daemon_version: "test".to_owned(),
        config,
        config_warnings: Vec::new(),
        effect_provider: None,
        persistence: None,
        hue_backend: None,
    });
    engine.start();
    engine.wait_scan(Duration::from_secs(5));
    engine
}

const LOOPBACK_ON: &str = "[drivers]\nenable = [\"sdk_loopback\"]\n";

fn host(connection: u64) -> ClientInfo {
    ClientInfo {
        name: "bridge-host".to_owned(),
        kind: ClientKind::Bridge,
        connection,
    }
}

fn attach_params() -> BridgeAttachParams {
    BridgeAttachParams {
        protocol: 1,
        host: BridgeHostInfo {
            version: "test".to_owned(),
        },
        bridges: vec![BridgeOffer {
            name: "loopback".to_owned(),
            state: BridgeState::Ok,
            message: None,
            hint: None,
            devices: vec![BridgeDevice {
                key: "strip".to_owned(),
                name: "Loopback Strip".to_owned(),
                vendor: String::new(),
                kind: "led_strip".to_owned(),
                model: None,
                usb: None,
                serial: None,
                min_frame_interval_ms: None,
                zones: vec![BridgeZone::Linear {
                    name: "Strip".to_owned(),
                    leds: 3,
                }],
            }],
        }],
        caller: Some(BridgeCaller {
            pid: Some(1),
            session: Some(1),
            user: None,
        }),
    }
}

fn wait_until(what: &str, f: impl Fn() -> bool) {
    let end = Instant::now() + Duration::from_secs(10);
    while !f() {
        assert!(Instant::now() < end, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn status_of(e: &Engine, id: &DeviceId) -> Option<DeviceStatus> {
    e.device(id).map(|(_, s)| s.status)
}

fn set_color(e: &Engine, client: &ClientInfo, id: &DeviceId, color: &str) -> Outcome {
    let r = e
        .handle(
            client,
            Request::StateSetColor(SetColorParams {
                selector: id.to_string(),
                color: color.to_owned(),
                brightness: None,
                wait: Some(true),
            }),
        )
        .expect("set color");
    match r {
        Response::Mutation(m) => m.devices[0].outcome,
        other => panic!("unexpected {other:?}"),
    }
}

fn poll(e: &Engine, client: &ClientInfo) -> BridgePollResult {
    match e
        .handle(
            client,
            Request::BridgePoll(BridgePollParams {
                wait_ms: 2000,
                results: None,
            }),
        )
        .expect("poll")
    {
        Response::BridgePoll(p) => p,
        other => panic!("unexpected {other:?}"),
    }
}

#[test]
fn host_lost_and_back_end_to_end() {
    let e = engine(HostMode::Run, LOOPBACK_ON);
    assert!(e.capabilities().iter().any(|c| c == capabilities::BRIDGES));
    let user = ClientInfo {
        name: "cli".to_owned(),
        kind: ClientKind::Cli,
        connection: 100,
    };
    let warned = || e.warnings().iter().any(|w| w.code == "bridge_host_missing");
    assert!(warned(), "an enabled bridge without a host is a warning");

    let h1 = host(101);
    let guard = e.register_client(&h1);
    let id = match e
        .handle(&h1, Request::BridgeAttach(attach_params()))
        .expect("attach")
    {
        Response::BridgeAttach(r) => r.devices[0].id.clone(),
        other => panic!("unexpected {other:?}"),
    };
    assert!(id.to_string().starts_with("sdk:0000:0000:loopback-"));
    wait_until("the device to open", || {
        status_of(&e, &id) == Some(DeviceStatus::Ok)
    });
    assert!(!warned());

    // Frame delivery through the worker, the proxy and the hub.
    assert_eq!(set_color(&e, &user, &id, "#ff0000"), Outcome::Applied);
    let p = poll(&e, &h1);
    assert_eq!(p.commands.len(), 1);
    assert_eq!(p.commands[0].colors.as_deref(), Some("ff0000ff0000ff0000"));

    // Poll from another connection.
    let err = e
        .handle(&user, Request::BridgePoll(BridgePollParams::default()))
        .expect_err("not attached");
    assert_eq!(
        (err.code(), err.reason()),
        (ErrorCode::InvalidParams, Some("bridge_not_attached"))
    );

    // Host killed: offline with zones and the hint, no `device.error`.
    let sub = e.subscribe(Vec::new(), Box::new(|| {}));
    drop(guard);
    wait_until("the device to go offline", || {
        status_of(&e, &id) == Some(DeviceStatus::Offline)
    });
    let (info, status) = e.device(&id).expect("still listed");
    assert_eq!(info.led_count(), 3, "zones stay listed");
    assert!(
        status
            .hint
            .as_deref()
            .is_some_and(|h| h.contains("orlum bridge run"))
    );
    while let Some(n) = sub.pop() {
        assert!(
            !matches!(n, Notification::DeviceError { .. }),
            "no device.error: {n:?}"
        );
    }
    assert!(warned());

    // State set while the host is away.
    assert_eq!(set_color(&e, &user, &id, "#0000ff"), Outcome::Deferred);

    // Host returns (a second later: rate limit): ok again and the deferred colour arrives.
    std::thread::sleep(Duration::from_millis(1100));
    let h2 = host(102);
    let _guard2 = e.register_client(&h2);
    e.handle(&h2, Request::BridgeAttach(attach_params()))
        .expect("attach");
    wait_until("the device to come back", || {
        status_of(&e, &id) == Some(DeviceStatus::Ok)
    });
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut colors = Vec::new();
    while Instant::now() < deadline {
        colors.extend(poll(&e, &h2).commands.into_iter().filter_map(|c| c.colors));
        if colors.last().is_some_and(|c| c == "0000ff0000ff0000ff") {
            break;
        }
    }
    assert_eq!(
        colors.last().map(String::as_str),
        Some("0000ff0000ff0000ff"),
        "{colors:?}"
    );

    match e
        .handle(&h2, Request::BridgeStatus(BridgeStatusParams {}))
        .expect("status")
    {
        Response::BridgeStatus(s) => {
            assert!(s.host.attached);
            let lb = s
                .bridges
                .iter()
                .find(|b| b.name == "loopback")
                .expect("loopback");
            assert_eq!((lb.state, lb.enabled), (BridgeState::Ok, true));
            assert_eq!(lb.devices.len(), 1);
        }
        other => panic!("unexpected {other:?}"),
    }
    e.shutdown(Duration::from_secs(2));
}

#[test]
fn standalone_has_no_bridges() {
    let e = engine(HostMode::Standalone, LOOPBACK_ON);
    assert!(!e.capabilities().iter().any(|c| c == capabilities::BRIDGES));
    let c = host(0);
    let err = e
        .handle(
            &c,
            Request::BridgeConfig(BridgeConfigParams { protocol: 1 }),
        )
        .expect_err("standalone");
    assert_eq!(err.code(), ErrorCode::Unsupported);
    assert!(!e.warnings().iter().any(|w| w.code == "bridge_host_missing"));
    e.shutdown(Duration::from_secs(1));
}

#[test]
fn no_bridge_enabled_means_no_warning_and_no_attach() {
    let e = engine(HostMode::Run, "[drivers]\nexperimental = false\n");
    assert!(!e.warnings().iter().any(|w| w.code == "bridge_host_missing"));
    let h = host(7);
    match e
        .handle(
            &h,
            Request::BridgeConfig(BridgeConfigParams { protocol: 1 }),
        )
        .expect("config")
    {
        Response::BridgeConfig(c) => assert!(c.bridges.iter().all(|b| !b.enabled)),
        other => panic!("unexpected {other:?}"),
    }
    let err = e
        .handle(&h, Request::BridgeAttach(attach_params()))
        .expect_err("disabled");
    assert_eq!(err.code(), ErrorCode::InvalidParams);
    e.shutdown(Duration::from_secs(1));

    // They are all on by default, and nobody who uses none is warned about a missing host.
    let e = engine(HostMode::Run, "");
    assert!(!e.warnings().iter().any(|w| w.code == "bridge_host_missing"));
    e.shutdown(Duration::from_secs(1));
}

#[test]
fn switched_off_native_devices_do_not_suppress_bridge_devices() {
    use orlum_core::DeviceKind;
    use orlum_drivers::sdk::validate_attach;

    use super::native_for_ownership;
    use crate::bridge::config::BridgePrefs;
    use crate::bridge::ownership::{Ownership, evaluate};

    // A Corsair keyboard whose native driver is switched off is published `unsupported`;
    // the user enabled only `sdk_icue`. It must not suppress the iCUE keyboard (rule R2).
    let corsair: DeviceId = "hid:1b1c:1b11:x".parse().expect("id");
    let off = native_for_ownership(&corsair, "hid", DeviceStatus::Unsupported, None);
    assert!(off.is_none(), "a switched-off native device does not count");
    let mut p = attach_params();
    p.bridges[0].name = "icue".to_owned();
    p.bridges[0].devices[0].kind = "keyboard".to_owned();
    let dev = validate_attach(&p, &|_| true, false)
        .expect("valid")
        .remove(0)
        .devices
        .remove(0);
    let prefs = BridgePrefs::default();
    let natives: Vec<_> = off.into_iter().collect();
    assert_eq!(
        evaluate(&dev, &prefs, false, &natives),
        Ownership::Published
    );

    // A `busy` native mouse whose detector knows its kind suppresses only the mouse group.
    let busy = native_for_ownership(&corsair, "hid", DeviceStatus::Busy, Some(DeviceKind::Mouse))
        .expect("busy counts");
    assert_eq!(
        evaluate(&dev, &prefs, false, std::slice::from_ref(&busy)),
        Ownership::Published
    );
    // Unknown kind (never opened, detector does not know): every group.
    let unknown =
        native_for_ownership(&corsair, "hid", DeviceStatus::Busy, None).expect("busy counts");
    assert_eq!(
        evaluate(&dev, &prefs, false, &[unknown]),
        Ownership::Suppressed(corsair)
    );
    // Bridge devices never count as native.
    let sdk_id: DeviceId = "sdk:0000:0000:icue-0123456789ab".parse().expect("id");
    assert!(native_for_ownership(&sdk_id, "sdk", DeviceStatus::Ok, None).is_none());
}

#[test]
fn only_bridge_clients_attach_and_poll_and_status_hides_the_host() {
    let e = engine(HostMode::Run, LOOPBACK_ON);
    let cli = ClientInfo {
        name: "cli".to_owned(),
        kind: ClientKind::Cli,
        connection: 200,
    };
    let err = e
        .handle(&cli, Request::BridgeAttach(attach_params()))
        .expect_err("a cli client cannot attach");
    assert_eq!(
        (err.code(), err.reason()),
        (
            ErrorCode::InvalidParams,
            Some(orlum_core::reason::BRIDGE_CLIENT_KIND)
        )
    );
    let h = host(201);
    let _guard = e.register_client(&h);
    e.handle(&h, Request::BridgeAttach(attach_params()))
        .expect("attach");
    // Same connection id, other client kind: not the host.
    let impostor = ClientInfo {
        kind: ClientKind::Cli,
        ..h.clone()
    };
    let err = e
        .handle(&impostor, Request::BridgePoll(BridgePollParams::default()))
        .expect_err("not a bridge client");
    assert_eq!(err.reason(), Some("bridge_not_attached"));

    let status = |c: &ClientInfo, privilege| match e
        .handle_as(c, privilege, Request::BridgeStatus(BridgeStatusParams {}))
        .expect("status")
    {
        Response::BridgeStatus(s) => s,
        other => panic!("unexpected {other:?}"),
    };
    use orlum_proto::session::CallerPrivilege;
    let other = status(&cli, CallerPrivilege::UNPRIVILEGED);
    assert!(other.host.attached);
    assert_eq!((other.host.pid, other.host.user.as_deref()), (None, None));
    assert!(!other.bridges.is_empty(), "bridge states stay visible");
    let own = status(&h, CallerPrivilege::UNPRIVILEGED);
    assert_eq!(own.host.pid, Some(1), "the host sees itself");
    let admin = status(&cli, CallerPrivilege::ELEVATED);
    assert_eq!(admin.host.pid, Some(1), "an administrator sees the host");
    e.shutdown(Duration::from_secs(2));
}

#[test]
fn new_layout_of_a_known_device_reopens_its_worker() {
    let e = engine(HostMode::Run, LOOPBACK_ON);
    let user = ClientInfo {
        name: "cli".to_owned(),
        kind: ClientKind::Cli,
        connection: 300,
    };
    let h = host(301);
    let _guard = e.register_client(&h);
    let id = match e
        .handle(&h, Request::BridgeAttach(attach_params()))
        .expect("attach")
    {
        Response::BridgeAttach(r) => r.devices[0].id.clone(),
        other => panic!("unexpected {other:?}"),
    };
    wait_until("the device to open", || {
        status_of(&e, &id) == Some(DeviceStatus::Ok)
    });
    assert_eq!(set_color(&e, &user, &id, "#ff0000"), Outcome::Applied);
    assert_eq!(poll(&e, &h).commands.len(), 1);

    // The bridge stays `ok` but now reports 5 LEDs for the same key.
    std::thread::sleep(Duration::from_millis(1100));
    let mut p = attach_params();
    p.bridges[0].devices[0].zones = vec![BridgeZone::Linear {
        name: "Strip".to_owned(),
        leds: 5,
    }];
    e.handle(&h, Request::BridgeAttach(p)).expect("attach");
    wait_until("the device to reopen with 5 LEDs", || {
        e.device(&id)
            .is_some_and(|(i, s)| i.led_count() == 5 && s.status == DeviceStatus::Ok)
    });
    // The current colour comes back at the new length, never as a 3-LED frame.
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut colors = Vec::new();
    while Instant::now() < deadline {
        colors.extend(poll(&e, &h).commands.into_iter().filter_map(|c| c.colors));
        if colors.last().is_some_and(|c| c.len() == 30) {
            break;
        }
    }
    assert_eq!(colors.last().map(String::len), Some(30), "{colors:?}");
    assert!(colors.iter().all(|c| c.len() == 30), "{colors:?}");
    e.shutdown(Duration::from_secs(2));
}
