// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Finding and pairing bridges.
//!
//! Discovery sources: mDNS `_hue._tcp` (when `[hue] discovery = true`), the configured
//! hosts and the hosts stored with paired bridges. Each candidate address is checked with the
//! unauthenticated `GET /api/config` read. Signify's cloud discovery endpoint is not used:
//! it would send the user's public address to a third party.

use std::collections::BTreeMap;
use std::net::IpAddr;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use mdns_sd::{ResolvedService, ServiceDaemon, ServiceEvent};
use orlum_core::{Error, Result};
use serde_json::{Value, json};

use super::clip::{BridgeConfig, Clip, HTTP_TIMEOUT, NetOpts, resolve_private};
use super::keystore::{Secret, StoredBridge, normalize_bridge_id, valid_client_key};
use super::{BridgeInfo, DRIVER, HueConfig, KeyStore, REASON_LINK_BUTTON, REASON_NO_BRIDGE};
use crate::net::lights::BUS;

/// mDNS service of Hue bridges.
pub const MDNS_SERVICE: &str = "_hue._tcp.local.";
/// Bridge error type: link button not pressed.
pub const ERROR_LINK_BUTTON: u64 = 101;
/// Application name part of `devicetype`.
pub const APP_NAME: &str = "orlum";
/// Longest device name part of `devicetype` (CLIP v1 limit: 19 characters).
pub const MAX_DEVICE_NAME: usize = 19;

/// A bridge announced over mDNS.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MdnsBridge {
    pub ip: IpAddr,
    pub bridge_id: Option<String>,
}

pub(crate) fn from_mdns(r: &ResolvedService) -> Option<MdnsBridge> {
    let ip = r
        .get_addresses_v4()
        .into_iter()
        .min()
        .map(IpAddr::V4)
        .or_else(|| {
            r.get_addresses()
                .iter()
                .next()
                .map(mdns_sd::ScopedIp::to_ip_addr)
        })?;
    let bridge_id = r
        .get_property_val_str("bridgeid")
        .and_then(normalize_bridge_id);
    Some(MdnsBridge { ip, bridge_id })
}

/// Keeps an mDNS browse running; shuts the daemon down on drop.
pub(crate) struct MdnsWatch {
    daemon: ServiceDaemon,
}

impl Drop for MdnsWatch {
    fn drop(&mut self) {
        let _ = self.daemon.shutdown();
    }
}

/// Browse `_hue._tcp` and call `on_found` for every resolved bridge, on a thread.
pub(crate) fn watch(on_found: Box<dyn Fn(MdnsBridge) + Send>) -> Option<MdnsWatch> {
    let daemon = match ServiceDaemon::new() {
        Ok(d) => d,
        Err(err) => {
            tracing::warn!(bus = BUS, driver = DRIVER, %err, "failed to start mDNS daemon; Hue discovery off");
            return None;
        }
    };
    let receiver = match daemon.browse(MDNS_SERVICE) {
        Ok(rx) => rx,
        Err(err) => {
            tracing::warn!(bus = BUS, driver = DRIVER, %err, "failed to browse for Hue bridges");
            let _ = daemon.shutdown();
            return None;
        }
    };
    let spawned = std::thread::Builder::new()
        .name("orlum-hue-mdns".to_owned())
        .spawn(move || {
            while let Ok(event) = receiver.recv() {
                if let ServiceEvent::ServiceResolved(r) = event
                    && let Some(found) = from_mdns(&r)
                {
                    on_found(found);
                }
            }
        });
    if let Err(err) = spawned {
        tracing::warn!(bus = BUS, driver = DRIVER, %err, "failed to spawn Hue mDNS thread");
        let _ = daemon.shutdown();
        return None;
    }
    Some(MdnsWatch { daemon })
}

/// Browse `_hue._tcp` for `duration`.
fn browse_once(duration: Duration) -> Vec<MdnsBridge> {
    let (tx, rx) = mpsc::channel();
    let w = watch(Box::new(move |b| {
        let _ = tx.send(b);
    }));
    let mut out: Vec<MdnsBridge> = Vec::new();
    if w.is_none() {
        return out;
    }
    let deadline = Instant::now() + duration;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        match rx.recv_timeout(left) {
            Ok(b) => {
                if !out.contains(&b) {
                    out.push(b);
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => break,
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    drop(w);
    out
}

/// See [`super::discover`].
pub(crate) fn discover_with(
    cfg: &HueConfig,
    store: &KeyStore,
    timeout: Duration,
    opts: &NetOpts,
) -> Result<Vec<BridgeInfo>> {
    let start = Instant::now();
    let stored = store.load_all().unwrap_or_else(|err| {
        tracing::warn!(bus = BUS, driver = DRIVER, %err, "cannot read the Hue key store");
        Vec::new()
    });
    let mut hosts: Vec<String> = Vec::new();
    let mut add = |h: &str| {
        let h = h.trim();
        if !h.is_empty() && !hosts.iter().any(|x| x.eq_ignore_ascii_case(h)) {
            hosts.push(h.to_owned());
        }
    };
    for b in &cfg.bridges {
        add(&b.host);
    }
    for b in &stored {
        add(&b.host);
    }
    if cfg.discovery {
        for m in browse_once(timeout.mul_f32(0.6)) {
            add(&m.ip.to_string());
        }
    }

    // Verify every address in parallel within the rest of the budget.
    let left = timeout
        .saturating_sub(start.elapsed())
        .clamp(Duration::from_millis(300), HTTP_TIMEOUT);
    let results: Vec<(String, Result<BridgeConfig>)> = std::thread::scope(|s| {
        hosts
            .iter()
            .map(|host| {
                s.spawn(move || {
                    let r = resolve_private(host, opts.allow_loopback).and_then(|ip| {
                        Clip::with_timeout(opts.target(ip), None, &ip.to_string(), left).config()
                    });
                    (host.clone(), r)
                })
            })
            .filter_map(|h| h.join().ok())
            .collect()
    });

    let ok: Vec<(String, BridgeConfig)> = results
        .into_iter()
        .filter_map(|(host, r)| match r {
            Ok(c) => Some((host, c)),
            Err(err) => {
                tracing::debug!(bus = BUS, driver = DRIVER, host = %host, %err, "no Hue bridge here");
                None
            }
        })
        .collect();
    let mut found: BTreeMap<String, BridgeInfo> = BTreeMap::new();
    for (host, c) in &ok {
        // A paired bridge that answers elsewhere and no longer at its stored address moved.
        if let Some(s) = stored.iter().find(|s| s.bridge_id == c.bridge_id) {
            let at_stored = ok
                .iter()
                .any(|(h, x)| x.bridge_id == c.bridge_id && h.eq_ignore_ascii_case(&s.host));
            if !at_stored && !found.contains_key(&c.bridge_id) {
                match store.update_host(&c.bridge_id, host) {
                    Ok(true) => tracing::info!(
                        bus = BUS,
                        driver = DRIVER,
                        bridge_id = %c.bridge_id,
                        host = %host,
                        "Hue bridge has a new address"
                    ),
                    Ok(false) => {}
                    Err(err) => {
                        tracing::warn!(bus = BUS, driver = DRIVER, %err, "cannot update the Hue key store");
                    }
                }
            }
        }
        found
            .entry(c.bridge_id.clone())
            .or_insert_with(|| BridgeInfo {
                bridge_id: c.bridge_id.clone(),
                host: host.clone(),
                name: c.name.clone(),
                model: c.model.clone(),
                paired: store.is_paired(&c.bridge_id),
            });
    }
    Ok(found.into_values().collect())
}

/// `orlum#<client name>`: the client name keeps letters, digits, space, `-`, `_` and
/// `.`, at most [`MAX_DEVICE_NAME`] characters.
pub fn devicetype(client_name: &str) -> String {
    let name: String = client_name
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.'))
        .take(MAX_DEVICE_NAME)
        .collect();
    let name = name.trim();
    format!("{APP_NAME}#{}", if name.is_empty() { "pc" } else { name })
}

/// The pairing answer: application key and client key, or the bridge's error.
pub(crate) fn parse_pair_response(host: &str, v: &Value) -> Result<(Secret, Option<Secret>)> {
    let first = v.as_array().and_then(|a| a.first()).ok_or_else(|| {
        Error::device_io(format!("the Hue bridge at {host} sent no pairing answer"))
    })?;
    if let Some(err) = first.get("error") {
        let kind = err.get("type").and_then(Value::as_u64).unwrap_or(0);
        if kind == ERROR_LINK_BUTTON {
            return Err(Error::permission_denied(format!(
                "the Hue bridge at {host} wants its link button pressed before it pairs"
            ))
            .with_reason(REASON_LINK_BUTTON)
            .with_hint(
                "Press the round link button on top of the Hue bridge, then run the pairing \
                 command again within 30 seconds.",
            ));
        }
        let desc = err
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or("no description");
        return Err(Error::device_io(format!(
            "the Hue bridge at {host} refused pairing: {desc} (error {kind})"
        )));
    }
    let ok = first.get("success").ok_or_else(|| {
        Error::device_io(format!(
            "the Hue bridge at {host} sent an unexpected pairing answer"
        ))
    })?;
    let app = ok
        .get("username")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            Error::device_io(format!("the Hue bridge at {host} sent no application key"))
        })?;
    let client = ok
        .get("clientkey")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|k| valid_client_key(k))
        .map(Secret::new);
    Ok((Secret::new(app), client))
}

/// See [`super::pair`].
pub(crate) fn pair_with(
    store: &KeyStore,
    host: &str,
    client_name: &str,
    opts: &NetOpts,
) -> Result<BridgeInfo> {
    let host = host.trim();
    let ip = resolve_private(host, opts.allow_loopback)?;
    let clip = Clip::new(opts.target(ip), None, &ip.to_string());
    let config = clip.config().map_err(|e| {
        if e.code() == orlum_core::ErrorCode::DeviceIo {
            Error::not_found(format!("no Hue bridge answers at {host}: {}", e.message()))
                .with_reason(REASON_NO_BRIDGE)
                .with_hint(
                    "Check the bridge's address in the Hue app (Settings > Bridges) and that \
                     this computer is on the same network.",
                )
        } else {
            e
        }
    })?;
    let body = json!({"devicetype": devicetype(client_name), "generateclientkey": true});
    let answer = clip.post("/api", &body)?;
    let (app_key, client_key) = parse_pair_response(host, &answer)?;
    if client_key.is_none() {
        tracing::warn!(
            bus = BUS,
            driver = DRIVER,
            bridge_id = %config.bridge_id,
            "the Hue bridge sent no client key; entertainment streaming is not available"
        );
    }
    let stored = StoredBridge {
        bridge_id: config.bridge_id.clone(),
        host: host.to_owned(),
        name: config.name,
        model: config.model,
        app_key,
        client_key,
    };
    store.save(&stored)?;
    tracing::info!(
        bus = BUS,
        driver = DRIVER,
        bridge_id = %stored.bridge_id,
        host = %host,
        "paired with Hue bridge"
    );
    Ok(stored.info())
}
