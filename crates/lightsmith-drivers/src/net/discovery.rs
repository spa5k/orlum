// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (c) 2026 Lightsmith contributors
//! WLED candidate table and background mDNS (`_wled._tcp.local.`) discovery.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use lightsmith_core::{DeviceId, hashed_net_discriminator};
use mdns_sd::{ServiceDaemon, ServiceEvent};

use crate::net::http::{UreqWledHttp, WledHttp};
use crate::net::wled::strip_host_port;
use crate::net::{NetCandidate, WledConfig};

const WLED_MDNS_SERVICE: &str = "_wled._tcp.local.";

type ChangeNotifier = Arc<dyn Fn() + Send + Sync>;

#[derive(Debug, Default)]
struct TableState {
    manual: Vec<NetCandidate>,
    /// Discovered controllers keyed by normalized 12-hex lowercase MAC.
    discovered: HashMap<String, NetCandidate>,
    /// MAC addresses known to belong to manual entries (deduplicated out of `discovered`).
    manual_macs: HashMap<String, DeviceId>,
}

/// Shared in-memory table of manual and mDNS-discovered WLED candidates.
#[derive(Debug, Default)]
pub(crate) struct WledTable {
    state: Mutex<TableState>,
}

impl WledTable {
    pub(crate) fn from_config(cfg: &WledConfig) -> Arc<Self> {
        let table = Arc::new(Self::default());
        let mut manual = Vec::new();

        for entry in &cfg.device {
            let trimmed = entry.host.trim();
            if trimmed.is_empty() {
                continue;
            }
            let disc = hashed_net_discriminator(&trimmed.to_ascii_lowercase());
            match DeviceId::new("net", 0, 0, disc) {
                Ok(id) => {
                    manual.push(NetCandidate {
                        id,
                        host: trimmed.to_owned(),
                        name: entry.name.clone(),
                        keepalive_ms: entry.keepalive_ms,
                        mac: None,
                        manual: true,
                        table: Some(Arc::clone(&table)),
                    });
                }
                Err(err) => {
                    tracing::warn!(
                        bus = "net",
                        driver = "wled",
                        host = %trimmed,
                        %err,
                        "skipping invalid manual WLED host"
                    );
                }
            }
        }

        if let Ok(mut guard) = table.state.lock() {
            guard.manual = manual;
        }

        table
    }

    /// Record that a reachable manual entry has the given normalized MAC address.
    pub(crate) fn record_manual_mac(&self, mac: &str, id: &DeviceId) {
        if let Ok(mut guard) = self.state.lock() {
            guard.manual_macs.insert(mac.to_owned(), id.clone());
        }
    }

    /// Insert or update an mDNS-discovered controller. Returns `true` if the table changed.
    pub(crate) fn upsert_discovered(
        &self,
        mac: String,
        host: String,
        name: Option<String>,
    ) -> bool {
        let Ok(id) = DeviceId::new("net", 0, 0, &mac) else {
            return false;
        };

        let Ok(mut guard) = self.state.lock() else {
            return false;
        };

        let is_duplicate = guard.manual_macs.contains_key(&mac)
            || guard
                .manual
                .iter()
                .any(|m| strip_host_port(&m.host).eq_ignore_ascii_case(strip_host_port(&host)));

        if let Some(existing) = guard.discovered.get_mut(&mac) {
            let changed = existing.host != host || existing.name != name;
            existing.host = host;
            existing.name = name;
            return changed && !is_duplicate;
        }

        guard.discovered.insert(
            mac.clone(),
            NetCandidate {
                id,
                host,
                name,
                keepalive_ms: None,
                mac: Some(mac),
                manual: false,
                table: None,
            },
        );

        !is_duplicate
    }

    /// Snapshot all active candidates (manual entries first, then non-duplicate discovered ones).
    pub(crate) fn snapshot(&self) -> Vec<NetCandidate> {
        let Ok(guard) = self.state.lock() else {
            return Vec::new();
        };

        let mut out = guard.manual.clone();
        for (mac, cand) in &guard.discovered {
            if guard.manual_macs.contains_key(mac) {
                continue;
            }
            let cand_host = strip_host_port(&cand.host);
            if guard
                .manual
                .iter()
                .any(|m| strip_host_port(&m.host).eq_ignore_ascii_case(cand_host))
            {
                continue;
            }
            out.push(cand.clone());
        }
        out
    }
}

/// Handle keeping the background `mdns-sd` daemon alive for the lifetime of the network bus.
pub(crate) struct MdnsHandle {
    _daemon: ServiceDaemon,
}

/// Start background mDNS browsing for `_wled._tcp.local.`.
pub(crate) fn start_mdns(
    table: Arc<WledTable>,
    notifier: Arc<Mutex<Option<ChangeNotifier>>>,
) -> Option<MdnsHandle> {
    let daemon = match ServiceDaemon::new() {
        Ok(d) => d,
        Err(err) => {
            tracing::warn!(
                bus = "net",
                driver = "wled",
                %err,
                "failed to start mDNS daemon; WLED discovery disabled"
            );
            return None;
        }
    };

    let receiver = match daemon.browse(WLED_MDNS_SERVICE) {
        Ok(rx) => rx,
        Err(err) => {
            tracing::warn!(
                bus = "net",
                driver = "wled",
                %err,
                "failed to browse for _wled._tcp.local."
            );
            let _ = daemon.shutdown();
            return None;
        }
    };

    let spawn_res = std::thread::Builder::new()
        .name("lightsmith-wled-mdns".to_owned())
        .spawn(move || {
            let http = UreqWledHttp::new();
            while let Ok(event) = receiver.recv() {
                match event {
                    ServiceEvent::ServiceResolved(resolved) => {
                        let ip = resolved
                            .get_addresses_v4()
                            .into_iter()
                            .next()
                            .map(|ip| ip.to_string())
                            .or_else(|| {
                                resolved
                                    .get_addresses()
                                    .iter()
                                    .next()
                                    .map(|ip| ip.to_ip_addr().to_string())
                            });

                        let Some(ip) = ip else {
                            continue;
                        };
                        let port = resolved.get_port();
                        let host = if port == 0 || port == 80 {
                            ip
                        } else if ip.contains(':') {
                            format!("[{ip}]:{port}")
                        } else {
                            format!("{ip}:{port}")
                        };

                        match http.get_info(&host) {
                            Ok(info) if info.is_wled() => {
                                let Some(mac) = info.normalized_mac() else {
                                    tracing::debug!(
                                        bus = "net",
                                        driver = "wled",
                                        host = %host,
                                        "ignoring mDNS WLED candidate without valid MAC"
                                    );
                                    continue;
                                };
                                let name =
                                    (!info.name.trim().is_empty()).then(|| info.name.clone());
                                if table.upsert_discovered(mac, host, name) {
                                    notify_change(&notifier);
                                }
                            }
                            Ok(_) => {
                                tracing::debug!(
                                    bus = "net",
                                    driver = "wled",
                                    host = %host,
                                    "ignoring non-WLED mDNS service"
                                );
                            }
                            Err(err) => {
                                tracing::debug!(
                                    bus = "net",
                                    driver = "wled",
                                    host = %host,
                                    %err,
                                    "mDNS service probe failed; ignoring"
                                );
                            }
                        }
                    }
                    ServiceEvent::ServiceRemoved(_ty, fullname) => {
                        tracing::debug!(
                            bus = "net",
                            driver = "wled",
                            service = %fullname,
                            "WLED mDNS goodbye received"
                        );
                    }
                    _ => {}
                }
            }
        });

    if let Err(err) = spawn_res {
        tracing::warn!(
            bus = "net",
            driver = "wled",
            %err,
            "failed to spawn WLED mDNS discovery thread"
        );
        let _ = daemon.shutdown();
        return None;
    }

    Some(MdnsHandle { _daemon: daemon })
}

fn notify_change(notifier: &Arc<Mutex<Option<ChangeNotifier>>>) {
    let cb = notifier.lock().ok().and_then(|g| g.clone());
    if let Some(cb) = cb {
        cb();
    }
}
