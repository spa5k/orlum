// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! UDP helpers shared by the LIFX, WiZ, Kasa, Twinkly and Yeelight drivers: binding a
//! socket, request/reply with retries, and a background broadcast scanner.

use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::Arc;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use orlum_core::{Error, Result};

use super::{BUS, Discovery, Found, LightTable, NotifierSlot, Vendor, notify};

/// A UDP socket on an OS-assigned port of the address family of `peer`.
pub(crate) fn bind_for(vendor: Vendor, peer: SocketAddr) -> Result<UdpSocket> {
    let bind = if peer.is_ipv6() {
        "[::]:0"
    } else {
        "0.0.0.0:0"
    };
    UdpSocket::bind(bind).map_err(|e| {
        Error::device_io(format!(
            "failed to bind a UDP socket for {} at {peer}",
            vendor.name()
        ))
        .with_source(e)
    })
}

fn is_timeout(e: &std::io::Error) -> bool {
    matches!(
        e.kind(),
        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
    )
}

/// Send `req` to `peer` up to `tries` times and wait `timeout` after each for a datagram
/// from `peer` that `accept` turns into a value.
pub(crate) fn request<T>(
    socket: &UdpSocket,
    peer: SocketAddr,
    req: &[u8],
    tries: u32,
    timeout: Duration,
    mut accept: impl FnMut(&[u8]) -> Option<T>,
) -> std::io::Result<Option<T>> {
    let mut buf = vec![0u8; 4096];
    for _ in 0..tries.max(1) {
        socket.send_to(req, peer)?;
        let deadline = Instant::now() + timeout;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            socket.set_read_timeout(Some(left))?;
            match socket.recv_from(&mut buf) {
                Ok((n, from)) if from.ip() == peer.ip() => {
                    if let Some(v) = accept(&buf[..n]) {
                        return Ok(Some(v));
                    }
                }
                Ok(_) => {}
                Err(e) if is_timeout(&e) => break,
                // Windows reports ICMP port unreachable as ConnectionReset on the next call.
                Err(e) if e.kind() == std::io::ErrorKind::ConnectionReset => break,
                Err(e) => return Err(e),
            }
        }
    }
    Ok(None)
}

/// Parses one discovery reply (`bytes`, sender address) into a [`Found`].
pub(crate) type ParseReply = Arc<dyn Fn(&[u8], SocketAddr) -> Option<Found> + Send + Sync>;

/// Where and how often a broadcast scanner works (injectable for tests).
#[derive(Debug, Clone, Copy)]
pub(crate) struct ScanSetup {
    pub bind: SocketAddr,
    pub target: SocketAddr,
    pub interval: Duration,
    pub listen: Duration,
}

impl ScanSetup {
    /// Broadcast (or multicast) to `target` every 60 s from an OS-assigned port.
    pub(crate) fn to(target: SocketAddr) -> Self {
        Self {
            bind: SocketAddr::from((Ipv4Addr::UNSPECIFIED, 0)),
            target,
            interval: Duration::from_secs(60),
            listen: Duration::from_secs(3),
        }
    }
}

/// Send `req` once to `setup.target` and add the replies received within `setup.listen`.
pub(crate) fn scan_once(
    vendor: Vendor,
    socket: &UdpSocket,
    setup: &ScanSetup,
    req: &[u8],
    table: &LightTable,
    parse: &ParseReply,
) -> bool {
    if let Err(err) = socket.send_to(req, setup.target) {
        tracing::debug!(bus = BUS, driver = vendor.name(), target = %setup.target, %err, "scan send failed");
        return false;
    }
    let deadline = Instant::now() + setup.listen;
    let mut changed = false;
    let mut buf = vec![0u8; 4096];
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        let _ = socket.set_read_timeout(Some(left.min(Duration::from_millis(250))));
        match socket.recv_from(&mut buf) {
            Ok((n, from)) => match parse(&buf[..n], from) {
                Some(found) => {
                    tracing::debug!(
                        bus = BUS,
                        driver = vendor.name(),
                        host = %found.host,
                        mac = %found.mac,
                        "discovery reply"
                    );
                    changed |= table.upsert(found);
                }
                None => {
                    tracing::trace!(bus = BUS, driver = vendor.name(), %from, "ignoring datagram");
                }
            },
            Err(e) if is_timeout(&e) || e.kind() == std::io::ErrorKind::ConnectionReset => {}
            Err(e) => {
                tracing::debug!(bus = BUS, driver = vendor.name(), err = %e, "scan receive failed");
                break;
            }
        }
    }
    changed
}

struct Scanner {
    _stop: Sender<()>,
}

impl Discovery for Scanner {}

/// Bind `setup.bind` and scan every `setup.interval` on a background thread until dropped.
pub(crate) fn start_scanner(
    vendor: Vendor,
    setup: ScanSetup,
    req: Vec<u8>,
    parse: ParseReply,
    table: Arc<LightTable>,
    notifier: NotifierSlot,
) -> Option<Box<dyn Discovery>> {
    let socket = match UdpSocket::bind(setup.bind) {
        Ok(s) => s,
        Err(err) => {
            tracing::warn!(
                bus = BUS,
                driver = vendor.name(),
                bind = %setup.bind,
                %err,
                "cannot bind the discovery socket; discovery off (configured hosts still work)"
            );
            return None;
        }
    };
    if let Err(err) = socket.set_broadcast(true) {
        tracing::debug!(bus = BUS, driver = vendor.name(), %err, "cannot enable broadcast");
    }
    let (tx, rx) = mpsc::channel::<()>();
    let spawned = std::thread::Builder::new()
        .name(format!("orlum-{}-scan", vendor.name()))
        .spawn(move || {
            loop {
                if scan_once(vendor, &socket, &setup, &req, &table, &parse) {
                    notify(&notifier);
                }
                match rx.recv_timeout(setup.interval.saturating_sub(setup.listen)) {
                    Err(RecvTimeoutError::Timeout) => {}
                    _ => break,
                }
            }
        });
    match spawned {
        Ok(_) => Some(Box::new(Scanner { _stop: tx })),
        Err(err) => {
            tracing::warn!(bus = BUS, driver = vendor.name(), %err, "failed to spawn scan thread");
            None
        }
    }
}

/// The 12-hex MAC of a vendor string (`a8:bb:50:...`, `A8BB50...`).
pub(crate) fn mac12(s: &str) -> Option<String> {
    crate::net::http::normalize_mac(s)
}
