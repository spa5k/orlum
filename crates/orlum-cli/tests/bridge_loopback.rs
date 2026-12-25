// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! add-sdk-bridges task 5.4: a `ORLUM_INSTANCE` daemon (in process, temporary data root),
//! the loopback bridge in a real `orlum bridge run` host, a colour set through the CLI
//! arriving in the loopback file, the device going `offline` when the host is killed and
//! coming back with its colour after a restart. Only processes this test starts are stopped.
#![cfg(windows)]

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use orlum_client::{Client, ConnectOptions};
use orlum_core::DeviceStatus;
use orlum_proto::types::{ClientKind, DeviceSummary, DevicesListParams};
use orlumd::daemon::{Daemon, DaemonMode, DaemonOptions};

const CLI: &str = env!("CARGO_BIN_EXE_orlum");

struct Env {
    instance: String,
    root: PathBuf,
    frames: PathBuf,
}

impl Env {
    fn cmd(&self) -> Command {
        let mut c = Command::new(CLI);
        c.env("ORLUM_INSTANCE", &self.instance)
            .env("ORLUM_HOME", &self.root)
            .env("ORLUM_BRIDGE_LOOPBACK", &self.frames)
            .env_remove("ORLUM_LOG")
            .stdin(Stdio::null());
        c
    }

    /// `--allow-elevated`: GitHub's Windows runners are administrators, and the host refuses
    /// an elevated token without it.
    fn start_host(&self) -> Child {
        self.cmd()
            .args(["bridge", "run", "--allow-elevated"])
            .args(["--instance", &self.instance])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("start the bridge host")
    }

    /// `orlum --json color <id> <color>`; returns the device's outcome.
    fn color(&self, id: &str, color: &str) -> String {
        let out = self
            .cmd()
            .args(["--json", "--instance", &self.instance, "color", id, color])
            .output()
            .expect("run orlum color");
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let v: serde_json::Value = serde_json::from_slice(&out.stdout).expect("json");
        v["data"]["devices"][0]["outcome"]
            .as_str()
            .expect("outcome")
            .to_owned()
    }
}

async fn strip(client: &Client) -> Option<DeviceSummary> {
    client
        .devices_list(DevicesListParams::default())
        .await
        .ok()?
        .devices
        .into_iter()
        .find(|d| {
            d.id.to_string().starts_with("sdk:0000:0000:loopback-") && d.name == "Loopback Strip"
        })
}

async fn wait_strip(
    client: &Client,
    what: &str,
    f: impl Fn(&DeviceSummary) -> bool,
) -> DeviceSummary {
    let end = Instant::now() + Duration::from_secs(20);
    loop {
        if let Some(d) = strip(client).await.filter(|d| f(d)) {
            return d;
        }
        assert!(Instant::now() < end, "timed out waiting for {what}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

async fn wait_frame(frames: &Path, line: &str) {
    let end = Instant::now() + Duration::from_secs(20);
    loop {
        let text = std::fs::read_to_string(frames).unwrap_or_default();
        if text.lines().any(|l| l == line) {
            return;
        }
        assert!(
            Instant::now() < end,
            "timed out waiting for {line:?}; file has:\n{text}"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

fn stop(mut child: Child) {
    let _ = child.kill();
    let _ = child.wait();
}

#[tokio::test(flavor = "multi_thread")]
async fn loopback_bridge_end_to_end() {
    let instance = format!("bridgee2e{}", std::process::id());
    let root = std::env::temp_dir().join(format!("orlum-{instance}"));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("data root");
    std::fs::write(
        root.join("config.toml"),
        "[drivers]\nenable = [\"sdk_loopback\"]\n",
    )
    .expect("config");
    let env = Env {
        frames: root.join("frames.txt"),
        instance,
        root,
    };
    let mut opts = DaemonOptions::new(DaemonMode::Run);
    opts.instance = Some(env.instance.clone());
    opts.init_logging = false;
    opts.data_root = Some(env.root.clone());
    let daemon = Daemon::start(opts).await.expect("daemon");
    let client = Client::connect(ConnectOptions {
        instance: Some(env.instance.clone()),
        client_name: "bridge-e2e".to_owned(),
        client_kind: ClientKind::Other,
        ..ConnectOptions::default()
    })
    .await
    .expect("connect");

    // The host attaches; the strip is published and takes a colour set through the CLI.
    let host = env.start_host();
    let dev = wait_strip(&client, "the strip", |d| d.status == DeviceStatus::Ok).await;
    let id = dev.id.to_string();
    assert_eq!(dev.zones.iter().map(|z| z.led_count).sum::<usize>(), 8);
    assert_eq!(env.color(&id, "#ff0000"), "applied");
    wait_frame(&env.frames, &format!("strip {}", "ff0000".repeat(8))).await;

    // The host is killed: within 5 s the strip is offline, still listed, hint names the host.
    let killed = Instant::now();
    stop(host);
    let dev = wait_strip(&client, "offline", |d| d.status == DeviceStatus::Offline).await;
    assert!(
        killed.elapsed() < Duration::from_secs(5),
        "{:?}",
        killed.elapsed()
    );
    assert!(
        dev.hint
            .as_deref()
            .is_some_and(|h| h.contains("orlum bridge run"))
    );
    assert_eq!(dev.zones.iter().map(|z| z.led_count).sum::<usize>(), 8);

    // A colour set while the host is away is deferred.
    assert_eq!(env.color(&id, "#0000ff"), "deferred");

    // The host comes back: the strip is ok again and gets the deferred colour.
    let host = env.start_host();
    wait_frame(&env.frames, &format!("strip {}", "0000ff".repeat(8))).await;
    wait_strip(&client, "ok again", |d| d.status == DeviceStatus::Ok).await;

    stop(host);
    drop(client);
    daemon.shutdown().await;
    let _ = std::fs::remove_dir_all(&env.root);
}
