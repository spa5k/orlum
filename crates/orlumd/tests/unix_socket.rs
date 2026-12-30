// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Socket tests (add-macos-app task 1.4): an in-process `run`-mode daemon on a test instance
//! with a temporary data root and virtual devices, driven by `orlum_client::Client` over the
//! real Unix socket. Each test uses its own short instance name (the socket path has a length
//! limit) and removes the lock file it leaves behind.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use orlum_client::pipe_name::socket_path;
use orlum_client::{Client, ConnectOptions};
use orlum_core::ErrorCode;
use orlum_engine::ownership::{OwnershipGuard, OwnershipMode, lock_path};
use orlum_proto::types::{ClientKind, DevicesListParams, Notification, SetColorParams};
use orlumd::daemon::{Daemon, DaemonMode, DaemonOptions};

/// A unique instance name and a fresh data root holding `config`.
fn setup(tag: &str, config: &str) -> (String, PathBuf) {
    let instance = format!("t{tag}{}", std::process::id());
    let root = std::env::temp_dir().join(format!("orlumd-sock-{instance}"));
    std::fs::remove_dir_all(&root).ok();
    std::fs::create_dir_all(&root).expect("data root");
    std::fs::write(root.join("config.toml"), config).expect("config");
    (instance, root)
}

fn options(instance: &str, root: &Path) -> DaemonOptions {
    let mut opts = DaemonOptions::new(DaemonMode::Run);
    opts.instance = Some(instance.to_owned());
    opts.init_logging = false;
    opts.virtual_devices = true;
    opts.data_root = Some(root.to_path_buf());
    opts
}

fn cleanup(instance: &str, root: &Path) {
    std::fs::remove_file(lock_path(Some(instance)).expect("lock path")).ok();
    std::fs::remove_dir_all(root).ok();
}

async fn connect(instance: &str) -> orlum_core::Result<Client> {
    Client::connect(ConnectOptions {
        instance: Some(instance.to_owned()),
        client_name: "unix-socket-test".to_owned(),
        client_kind: ClientKind::Cli,
        ..ConnectOptions::default()
    })
    .await
}

#[tokio::test(flavor = "multi_thread")]
async fn hello_devices_color_events_and_shutdown() {
    let (instance, root) = setup("a", "[smbus]\nenabled = true\n");
    let daemon = Daemon::start(options(&instance, &root))
        .await
        .expect("daemon");

    // The socket is the endpoint of the instance, private to the user.
    let sock = socket_path(Some(&instance)).expect("socket path");
    assert_eq!(daemon.pipe_name(), sock.to_str().expect("utf-8"));
    let mode = std::fs::metadata(&sock)
        .expect("socket")
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
    let dir_mode = std::fs::metadata(sock.parent().expect("dir"))
        .expect("dir")
        .permissions()
        .mode();
    assert_eq!(dir_mode & 0o777, 0o700);

    let client = connect(&instance).await.expect("connect");
    assert_eq!(client.hello().protocol, orlum_proto::PROTOCOL_VERSION);

    let status = client.status().await.expect("status");
    assert_eq!(status.mode, "run");
    assert_eq!(status.instance.as_deref(), Some(instance.as_str()));
    // A Windows-only setting does not stop the daemon; it is a warning.
    assert!(
        status.warnings.iter().any(|w| w.message.contains("SMBus")),
        "{:?}",
        status.warnings
    );

    let list = client
        .devices_list(DevicesListParams {
            selector: None,
            wait_scan: Some(true),
        })
        .await
        .expect("devices");
    assert!(!list.devices.is_empty(), "virtual devices are listed");

    let mut events = client.subscribe(None).await.expect("subscribe");
    let result = client
        .set_color(SetColorParams {
            selector: "all".to_owned(),
            color: "red".to_owned(),
            brightness: None,
            wait: Some(true),
        })
        .await
        .expect("set color");
    assert!(result.exit_error().is_none(), "{result:?}");
    let event = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if let Notification::StateChanged { .. } = events.next().await.expect("event") {
                return;
            }
        }
    })
    .await;
    assert!(event.is_ok(), "a state.changed notification arrives");

    // The daemon holds the hardware: standalone and a second daemon are refused.
    let e = OwnershipGuard::acquire(OwnershipMode::User, Some(&instance)).expect_err("held");
    assert_eq!(e.code(), ErrorCode::OwnershipConflict);
    let e = Daemon::start(options(&instance, &root))
        .await
        .err()
        .expect("second daemon");
    assert_eq!(e.code(), ErrorCode::OwnershipConflict);
    assert!(e.to_string().contains("already running"), "{e}");

    // Graceful shutdown closes the connection, removes the socket and frees the lock.
    daemon.shutdown().await;
    assert!(!sock.exists(), "the socket is removed");
    let e = tokio::time::timeout(Duration::from_secs(5), async {
        // Notifications sent before the close may still be queued.
        loop {
            if let Err(e) = events.next().await {
                return e;
            }
        }
    })
    .await
    .expect("closed in time");
    assert_eq!(e.code(), ErrorCode::DaemonUnavailable);
    let e = connect(&instance).await.err().expect("no daemon");
    assert_eq!(e.code(), ErrorCode::DaemonUnavailable);
    assert!(
        e.hint()
            .unwrap_or_default()
            .contains(&format!("orlumd run --instance {instance}")),
        "{:?}",
        e.hint()
    );
    drop(OwnershipGuard::acquire(OwnershipMode::User, Some(&instance)).expect("lock is free"));

    cleanup(&instance, &root);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stale_socket_is_replaced() {
    let (instance, root) = setup("b", "");
    let sock = socket_path(Some(&instance)).expect("socket path");
    orlum_core::paths::ensure_runtime_dir().expect("runtime dir");
    // A socket file left by a killed daemon: nothing listens on it.
    drop(std::os::unix::net::UnixListener::bind(&sock).expect("bind"));
    assert!(sock.exists());

    let daemon = Daemon::start(options(&instance, &root))
        .await
        .expect("daemon");
    let client = connect(&instance).await.expect("connect");
    client.status().await.expect("status");
    drop(client);
    daemon.shutdown().await;
    assert!(!sock.exists());
    cleanup(&instance, &root);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_socket_in_use_is_refused_before_any_device_opens() {
    let (instance, root) = setup("c", "");
    let sock = socket_path(Some(&instance)).expect("socket path");
    orlum_core::paths::ensure_runtime_dir().expect("runtime dir");
    std::fs::remove_file(&sock).ok();
    let squatter = std::os::unix::net::UnixListener::bind(&sock).expect("bind");

    let e = Daemon::start(options(&instance, &root))
        .await
        .err()
        .expect("refused");
    assert_eq!(
        (e.code(), e.reason()),
        (
            ErrorCode::PermissionDenied,
            Some(orlum_core::reason::PIPE_NAME_TAKEN)
        )
    );
    // The squatter's socket is left alone, and the failed start released the lock.
    assert!(sock.exists());
    drop(OwnershipGuard::acquire(OwnershipMode::User, Some(&instance)).expect("lock is free"));

    drop(squatter);
    std::fs::remove_file(&sock).ok();
    cleanup(&instance, &root);
}
