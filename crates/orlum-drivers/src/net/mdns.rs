// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! The one mDNS browser of the network drivers (WLED, Hue, Elgato, Nanoleaf): a daemon, a
//! browse of one service type and a thread that hands every event to the driver.

use mdns_sd::{ResolvedService, ServiceDaemon, ServiceEvent};

/// A running browse. Dropping it shuts the daemon down, which ends the thread.
pub(crate) struct Browse {
    daemon: ServiceDaemon,
}

impl Drop for Browse {
    fn drop(&mut self) {
        let _ = self.daemon.shutdown();
    }
}

/// Browse `service` (e.g. `"_wled._tcp.local."`) on a thread named `orlum-<driver>-mdns`
/// and call `on_event` for every event. Failures are logged with `bus` and `driver` and give
/// `None`: discovery is then off, nothing else is affected.
pub(crate) fn browse(
    service: &'static str,
    bus: &'static str,
    driver: &'static str,
    mut on_event: impl FnMut(ServiceEvent) + Send + 'static,
) -> Option<Browse> {
    let daemon = match ServiceDaemon::new() {
        Ok(d) => d,
        Err(err) => {
            tracing::warn!(bus, driver, %err, "failed to start mDNS daemon; discovery off");
            return None;
        }
    };
    let receiver = match daemon.browse(service) {
        Ok(rx) => rx,
        Err(err) => {
            tracing::warn!(bus, driver, service, %err, "failed to browse mDNS service");
            let _ = daemon.shutdown();
            return None;
        }
    };
    let spawned = std::thread::Builder::new()
        .name(format!("orlum-{driver}-mdns"))
        .spawn(move || {
            while let Ok(event) = receiver.recv() {
                on_event(event);
            }
        });
    if let Err(err) = spawned {
        tracing::warn!(bus, driver, %err, "failed to spawn mDNS discovery thread");
        let _ = daemon.shutdown();
        return None;
    }
    Some(Browse { daemon })
}

/// The address of a resolved service: its lowest IPv4 address, else its first address.
pub(crate) fn address_of(resolved: &ResolvedService) -> Option<std::net::IpAddr> {
    resolved
        .get_addresses_v4()
        .into_iter()
        .min()
        .map(std::net::IpAddr::V4)
        .or_else(|| {
            resolved
                .get_addresses()
                .iter()
                .next()
                .map(mdns_sd::ScopedIp::to_ip_addr)
        })
}

/// `ip` or `ip:port` (IPv6 in brackets) of a resolved service, leaving out `default_port`.
pub(crate) fn host_of(resolved: &ResolvedService, default_port: u16) -> Option<String> {
    let ip = address_of(resolved)?.to_string();
    let port = resolved.get_port();
    Some(if port == 0 || port == default_port {
        ip
    } else if ip.contains(':') {
        format!("[{ip}]:{port}")
    } else {
        format!("{ip}:{port}")
    })
}
