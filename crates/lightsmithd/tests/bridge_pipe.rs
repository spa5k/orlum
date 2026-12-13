// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! Pipe tests for the bridge methods (add-sdk-bridges task 4.4): an in-process `run`-mode
//! daemon on a test instance with a temporary data root, and two pipe clients. Only the
//! loopback bridge is enabled; nothing touches hardware or a vendor SDK.
#![cfg(windows)]

use std::time::Duration;

use lightsmith_client::{Client, ConnectOptions};
use lightsmith_core::ErrorCode;
use lightsmith_proto::bridge::{
    BridgeAttachParams, BridgeDevice, BridgeHostInfo, BridgeOffer, BridgePollParams, BridgeState,
    BridgeZone,
};
use lightsmith_proto::types::ClientKind;
use lightsmithd::daemon::{Daemon, DaemonMode, DaemonOptions};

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
        caller: None,
    }
}

async fn connect(instance: &str, kind: ClientKind) -> Client {
    Client::connect(ConnectOptions {
        instance: Some(instance.to_owned()),
        client_name: "bridge-pipe-test".to_owned(),
        client_kind: kind,
        ..ConnectOptions::default()
    })
    .await
    .expect("connect")
}

#[tokio::test(flavor = "multi_thread")]
async fn poll_is_bound_to_the_attaching_connection() {
    let instance = format!("bridgepipe{}", std::process::id());
    let root = std::env::temp_dir().join(format!("lightsmith-{instance}"));
    std::fs::create_dir_all(&root).expect("data root");
    std::fs::write(
        root.join("config.toml"),
        "[drivers]\nenable = [\"sdk_loopback\"]\n",
    )
    .expect("config");
    let mut opts = DaemonOptions::new(DaemonMode::Run);
    opts.instance = Some(instance.clone());
    opts.init_logging = false;
    opts.data_root = Some(root.clone());
    let daemon = Daemon::start(opts).await.expect("daemon");

    let host = connect(&instance, ClientKind::Bridge).await;
    let other = connect(&instance, ClientKind::Cli).await;
    assert!(host.has_capability("bridges"));

    // Poll before any attach, and from a connection that did not attach.
    let e = host
        .bridge_poll(BridgePollParams::default())
        .await
        .expect_err("not attached");
    assert_eq!(
        (e.code(), e.reason()),
        (ErrorCode::InvalidParams, Some("bridge_not_attached"))
    );
    let r = host.bridge_attach(attach_params()).await.expect("attach");
    assert_eq!(r.devices.len(), 1);
    let e = other
        .bridge_poll(BridgePollParams::default())
        .await
        .expect_err("other connection");
    assert_eq!(e.reason(), Some("bridge_not_attached"));
    host.bridge_poll(BridgePollParams {
        wait_ms: 10,
        results: None,
    })
    .await
    .expect("the host may poll");

    // The host's pid and user come from the pipe (shown to the `run` pipe's owner).
    let s = other.bridge_status().await.expect("status");
    assert!(s.host.attached);
    assert_eq!(s.host.pid, Some(std::process::id()));
    assert!(s.host.user.as_deref().is_some_and(|u| !u.is_empty()));

    // Only a `bridge` client may attach.
    let e = other
        .bridge_attach(attach_params())
        .await
        .expect_err("not a bridge client");
    assert_eq!(
        (e.code(), e.reason()),
        (ErrorCode::InvalidParams, Some("bridge_client_kind"))
    );

    // A second host is refused; when the first connection closes, it can attach.
    let second = connect(&instance, ClientKind::Bridge).await;
    tokio::time::sleep(Duration::from_millis(1100)).await;
    let e = second
        .bridge_attach(attach_params())
        .await
        .expect_err("second host");
    assert_eq!(e.reason(), Some("bridge_host_attached"));
    drop(host);
    let mut detached = false;
    for _ in 0..50 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        if !other.bridge_status().await.expect("status").host.attached {
            detached = true;
            break;
        }
    }
    assert!(detached, "the host is detached when its connection closes");
    tokio::time::sleep(Duration::from_millis(1100)).await;
    second
        .bridge_attach(attach_params())
        .await
        .expect("attach after the crash");

    drop(second);
    drop(other);
    daemon.shutdown().await;
    let _ = std::fs::remove_dir_all(&root);
}
