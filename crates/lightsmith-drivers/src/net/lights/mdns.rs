// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! mDNS browsing for network lights (Elgato `_elg._tcp`, Nanoleaf `_nanoleafapi._tcp`).

use std::sync::Arc;

use mdns_sd::{ResolvedService, ServiceDaemon, ServiceEvent};

use super::{BUS, Discovery, Found, LightTable, NotifierSlot, notify};

/// Keeps one mDNS browse running; shuts the daemon down on drop.
struct MdnsBrowse {
    daemon: ServiceDaemon,
}

impl Discovery for MdnsBrowse {}

impl Drop for MdnsBrowse {
    fn drop(&mut self) {
        let _ = self.daemon.shutdown();
    }
}

/// `ip` or `ip:port` (IPv6 in brackets) of a resolved service, leaving out `default_port`.
pub(crate) fn host_of(resolved: &ResolvedService, default_port: u16) -> Option<String> {
    let ip = resolved
        .get_addresses_v4()
        .into_iter()
        .min()
        .map(|ip| ip.to_string())
        .or_else(|| {
            resolved
                .get_addresses()
                .iter()
                .next()
                .map(|ip| ip.to_ip_addr().to_string())
        })?;
    let port = resolved.get_port();
    Some(if port == 0 || port == default_port {
        ip
    } else if ip.contains(':') {
        format!("[{ip}]:{port}")
    } else {
        format!("{ip}:{port}")
    })
}

/// Browse `service` and add what `extract` accepts to `table`.
pub(crate) fn start(
    service: &'static str,
    table: Arc<LightTable>,
    notifier: NotifierSlot,
    extract: fn(&ResolvedService) -> Option<Found>,
) -> Option<Box<dyn Discovery>> {
    let driver = table.vendor.name();
    let daemon = match ServiceDaemon::new() {
        Ok(d) => d,
        Err(err) => {
            tracing::warn!(bus = BUS, driver, %err, "failed to start mDNS daemon; discovery off");
            return None;
        }
    };
    let receiver = match daemon.browse(service) {
        Ok(rx) => rx,
        Err(err) => {
            tracing::warn!(bus = BUS, driver, service, %err, "failed to browse mDNS service");
            let _ = daemon.shutdown();
            return None;
        }
    };
    let spawned = std::thread::Builder::new()
        .name(format!("lightsmith-{driver}-mdns"))
        .spawn(move || {
            while let Ok(event) = receiver.recv() {
                if let ServiceEvent::ServiceResolved(resolved) = event {
                    match extract(&resolved) {
                        Some(found) => {
                            tracing::debug!(
                                bus = BUS,
                                driver,
                                host = %found.host,
                                mac = %found.mac,
                                "discovered network light"
                            );
                            if table.upsert(found) {
                                notify(&notifier);
                            }
                        }
                        None => tracing::debug!(
                            bus = BUS,
                            driver,
                            service = %resolved.get_fullname(),
                            "ignoring mDNS service"
                        ),
                    }
                }
            }
        });
    if let Err(err) = spawned {
        tracing::warn!(bus = BUS, driver, %err, "failed to spawn mDNS discovery thread");
        let _ = daemon.shutdown();
        return None;
    }
    Some(Box::new(MdnsBrowse { daemon }))
}
