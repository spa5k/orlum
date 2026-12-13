// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! `lightsmith bridge status`.

use std::time::Duration;

use lightsmith_client::{Client, ConnectOptions};
use lightsmith_core::Result;
use lightsmith_proto::bridge::{BridgeDeviceState, BridgeStatusResult};
use lightsmith_proto::types::{ClientKind, capabilities};

use crate::output::Output;

pub async fn run(instance: Option<String>, timeout: Duration, out: &Output) -> Result<()> {
    let client = Client::connect(ConnectOptions {
        instance,
        client_name: "lightsmith-cli".to_owned(),
        client_kind: ClientKind::Cli,
        request_timeout: timeout,
        ..ConnectOptions::default()
    })
    .await?;
    if !client.has_capability(capabilities::BRIDGES) {
        return Err(super::too_old());
    }
    let status = client.bridge_status().await?;
    out.emit(&status, &[], || print!("{}", render(&status)));
    Ok(())
}

/// Human output of `bridge status`.
pub fn render(s: &BridgeStatusResult) -> String {
    let mut o = String::new();
    if s.host.attached {
        let mut parts = Vec::new();
        if let Some(pid) = s.host.pid {
            parts.push(format!("pid {pid}"));
        }
        if let Some(user) = &s.host.user {
            parts.push(format!("user {user}"));
        }
        if let Some(v) = &s.host.version {
            parts.push(format!("version {v}"));
        }
        if let Some(since) = &s.host.since {
            parts.push(format!("since {since}"));
        }
        o.push_str(&format!("Bridge host: attached ({})\n", parts.join(", ")));
    } else {
        o.push_str("Bridge host: not attached\n");
    }
    for b in &s.bridges {
        o.push_str(&format!(
            "\n{} ({}): {}{}\n",
            b.name,
            b.driver,
            b.state.as_str(),
            if b.enabled && b.prefer != "native" {
                format!(", prefer {}", b.prefer)
            } else {
                String::new()
            }
        ));
        if let Some(m) = &b.message {
            o.push_str(&format!("  {m}\n"));
        }
        if let Some(h) = &b.hint {
            o.push_str(&format!("  hint: {h}\n"));
        }
        for d in &b.devices {
            let state = match (d.state, d.reason.as_deref()) {
                (BridgeDeviceState::Published, _) => "published".to_owned(),
                (BridgeDeviceState::Suppressed, Some(r)) => format!("suppressed ({r})"),
                (BridgeDeviceState::Suppressed, None) => "suppressed".to_owned(),
                (BridgeDeviceState::Skipped, _) => "skipped".to_owned(),
            };
            o.push_str(&format!(
                "  {} [{}, {} LEDs]: {state}",
                d.name, d.kind, d.led_count
            ));
            if let Some(id) =
                d.id.as_ref()
                    .filter(|_| d.state == BridgeDeviceState::Published)
            {
                o.push_str(&format!("  {id}"));
            }
            o.push('\n');
        }
    }
    o
}

#[cfg(test)]
mod tests {
    use lightsmith_proto::bridge::{
        BridgeHostStatus, BridgeState, BridgeStatusDevice, BridgeStatusEntry,
    };

    use super::*;

    #[test]
    fn renders_host_bridges_and_devices() {
        let s = BridgeStatusResult {
            host: BridgeHostStatus {
                attached: true,
                pid: Some(7),
                user: None,
                version: Some("1.0".into()),
                since: None,
            },
            bridges: vec![BridgeStatusEntry {
                name: "icue".into(),
                driver: "sdk_icue".into(),
                enabled: true,
                prefer: "native".into(),
                state: BridgeState::Ok,
                message: None,
                hint: None,
                devices: vec![BridgeStatusDevice {
                    key: "k".into(),
                    id: Some("sdk:0000:0000:icue-0123456789ab".parse().expect("id")),
                    name: "K70".into(),
                    kind: "keyboard".into(),
                    led_count: 104,
                    state: BridgeDeviceState::Suppressed,
                    reason: Some("native: hid:1b1c:1b11:x".into()),
                }],
            }],
        };
        let text = render(&s);
        assert!(text.contains("Bridge host: attached (pid 7, version 1.0)"));
        assert!(text.contains("icue (sdk_icue): ok"));
        assert!(text.contains("K70 [keyboard, 104 LEDs]: suppressed (native: hid:1b1c:1b11:x)"));
    }
}
