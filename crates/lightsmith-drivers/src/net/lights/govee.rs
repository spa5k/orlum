// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! Govee LAN API: UDP multicast scan, JSON control commands on UDP 4003.
//!
//! Protocol notes: `docs/protocols/govee.md`.

use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket};
use std::sync::Arc;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use lightsmith_core::{
    Caps, DeviceInfo, DeviceKind, Error, ModeSettings, OutputFormat, Result, Rgb, Zone,
};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{
    BUS, Discovery, Found, LightTable, NetLightCandidate, NotifierSlot, RateLimiter, Vendor,
    notify, offline, pick_name, resolve, ten_per_second,
};
use crate::{Device, Frame, check_frame_len};

const DRIVER: &str = "govee";
/// Multicast group and port the scan request goes to.
pub const SCAN_ADDR: SocketAddrV4 = SocketAddrV4::new(Ipv4Addr::new(239, 255, 255, 250), 4001);
/// Port devices send scan replies (and status) to.
pub const REPLY_PORT: u16 = 4002;
/// Port devices take control commands on.
pub const CONTROL_PORT: u16 = 4003;
/// How often the scan is repeated while enabled.
pub const SCAN_INTERVAL: Duration = Duration::from_secs(60);
/// How long replies are collected after each scan.
pub const SCAN_LISTEN: Duration = Duration::from_secs(3);
/// Minimum interval between frames (at most ten commands per second overall).
pub const MIN_FRAME_INTERVAL: Duration = Duration::from_millis(100);
/// Re-apply interval, so a frame held back by the rate limit is sent later.
pub const KEEPALIVE: Duration = Duration::from_secs(1);

/// The scan request.
pub fn scan_request() -> Value {
    json!({"msg": {"cmd": "scan", "data": {"account_topic": "reserve"}}})
}

/// `turn` on (`true`) or off.
pub fn turn(on: bool) -> Value {
    json!({"msg": {"cmd": "turn", "data": {"value": u8::from(on)}}})
}

/// `brightness` in percent (1-100).
pub fn brightness(percent: u8) -> Value {
    json!({"msg": {"cmd": "brightness", "data": {"value": percent.clamp(1, 100)}}})
}

/// `colorwc` with an RGB colour (colour temperature 0 selects the RGB value).
pub fn colorwc(c: Rgb) -> Value {
    json!({"msg": {"cmd": "colorwc", "data": {
        "color": {"r": c.r, "g": c.g, "b": c.b},
        "colorTemInKelvin": 0
    }}})
}

#[derive(Debug, Deserialize)]
struct ScanReply {
    msg: ScanMsg,
}

#[derive(Debug, Deserialize)]
struct ScanMsg {
    cmd: String,
    data: ScanData,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct ScanData {
    ip: String,
    device: String,
    sku: String,
}

/// The MAC part of a Govee device id: the id itself when it has 6 bytes, the last 6 bytes
/// when it has 8.
pub fn mac_of_device_id(device: &str) -> Option<String> {
    let hex: String = device
        .chars()
        .filter(|c| !matches!(c, ':' | '-'))
        .map(|c| c.to_ascii_lowercase())
        .collect();
    if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    match hex.len() {
        12 => Some(hex),
        16 => Some(hex[4..].to_owned()),
        _ => None,
    }
}

/// Parse one scan reply datagram.
pub(crate) fn parse_scan_reply(bytes: &[u8]) -> Option<Found> {
    let reply: ScanReply = serde_json::from_slice(bytes).ok()?;
    if reply.msg.cmd != "scan" {
        return None;
    }
    let d = reply.msg.data;
    let ip: std::net::IpAddr = d.ip.trim().parse().ok()?;
    let mac = mac_of_device_id(&d.device)?;
    let sku = d.sku.trim();
    Some(Found {
        host: ip.to_string(),
        mac,
        name: None,
        model: (!sku.is_empty()).then(|| sku.to_owned()),
    })
}

/// Send one scan to `target` from `socket` and add the replies received within `listen`
/// to `table`. Returns whether the table changed.
pub(crate) fn scan_once(
    socket: &UdpSocket,
    target: SocketAddr,
    table: &LightTable,
    listen: Duration,
) -> bool {
    let req = scan_request().to_string();
    if let Err(err) = socket.send_to(req.as_bytes(), target) {
        tracing::debug!(bus = BUS, driver = DRIVER, %target, %err, "Govee scan send failed");
        return false;
    }
    let deadline = Instant::now() + listen;
    let mut changed = false;
    let mut buf = [0u8; 2048];
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        let _ = socket.set_read_timeout(Some(left.min(Duration::from_millis(250))));
        match socket.recv_from(&mut buf) {
            Ok((n, from)) => match parse_scan_reply(&buf[..n]) {
                Some(found) => {
                    tracing::debug!(
                        bus = BUS,
                        driver = DRIVER,
                        host = %found.host,
                        mac = %found.mac,
                        "Govee scan reply"
                    );
                    changed |= table.upsert(found);
                }
                None => {
                    tracing::trace!(bus = BUS, driver = DRIVER, %from, "ignoring datagram");
                }
            },
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) => {}
            Err(e) => {
                tracing::debug!(bus = BUS, driver = DRIVER, err = %e, "Govee scan receive failed");
                break;
            }
        }
    }
    changed
}

/// Background scanner; stops when dropped.
struct Scanner {
    _stop: Sender<()>,
}

impl Discovery for Scanner {}

/// Where and how often the scanner works (injectable for tests).
#[derive(Debug, Clone, Copy)]
pub(crate) struct ScanSetup {
    pub bind: SocketAddr,
    pub target: SocketAddr,
    pub interval: Duration,
    pub listen: Duration,
}

impl Default for ScanSetup {
    fn default() -> Self {
        Self {
            bind: SocketAddr::from((Ipv4Addr::UNSPECIFIED, REPLY_PORT)),
            target: SocketAddr::V4(SCAN_ADDR),
            interval: SCAN_INTERVAL,
            listen: SCAN_LISTEN,
        }
    }
}

pub(crate) fn start_discovery(
    table: Arc<LightTable>,
    notifier: NotifierSlot,
) -> Option<Box<dyn Discovery>> {
    start_discovery_with(ScanSetup::default(), table, notifier)
}

/// Bind the reply port and scan every `setup.interval` on a background thread.
pub(crate) fn start_discovery_with(
    setup: ScanSetup,
    table: Arc<LightTable>,
    notifier: NotifierSlot,
) -> Option<Box<dyn Discovery>> {
    let socket = match UdpSocket::bind(setup.bind) {
        Ok(s) => s,
        Err(err) => {
            tracing::warn!(
                bus = BUS,
                driver = DRIVER,
                bind = %setup.bind,
                %err,
                "cannot bind the Govee reply port; Govee discovery off (configured hosts still work)"
            );
            return None;
        }
    };
    let (tx, rx) = mpsc::channel::<()>();
    let spawned = std::thread::Builder::new()
        .name("lightsmith-govee-scan".to_owned())
        .spawn(move || {
            loop {
                if scan_once(&socket, setup.target, &table, setup.listen) {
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
            tracing::warn!(bus = BUS, driver = DRIVER, %err, "failed to spawn Govee scan thread");
            None
        }
    }
}

/// One Govee light driven with LAN API commands.
pub struct GoveeDevice {
    info: DeviceInfo,
    host: String,
    addr: SocketAddr,
    socket: UdpSocket,
    limiter: RateLimiter,
    last: Option<Rgb>,
    /// The last frame was held back by the rate limit.
    pending: bool,
    on: Option<bool>,
    brightness_sent: bool,
}

impl GoveeDevice {
    /// Open a candidate: resolve its control address and bind a local UDP socket.
    pub fn open(c: &NetLightCandidate) -> Result<Self> {
        let addr = resolve(Vendor::Govee, &c.host, CONTROL_PORT)?;
        Self::open_at(c, addr)
    }

    /// Open with an explicit control address (tests use a loopback socket).
    pub(crate) fn open_at(c: &NetLightCandidate, addr: SocketAddr) -> Result<Self> {
        let bind = if addr.is_ipv6() {
            "[::]:0"
        } else {
            "0.0.0.0:0"
        };
        let socket = UdpSocket::bind(bind).map_err(|e| {
            Error::device_io(format!(
                "failed to bind a UDP socket for Govee at {}: {e}",
                c.host
            ))
        })?;
        let mut caps = Caps::default();
        caps.direct = true;
        caps.per_led = true;
        caps.output_format = OutputFormat::Rgb;
        let fallback = c
            .model
            .as_deref()
            .map_or_else(|| "Govee light".to_owned(), |m| format!("Govee {m}"));
        let info = DeviceInfo {
            id: c.id.clone(),
            kind: DeviceKind::Light,
            vendor: "Govee".to_owned(),
            name: pick_name(c, None, &fallback),
            location: c.host.clone(),
            serial: c.mac.clone(),
            zones: vec![Zone::single("Light")?],
            modes: Vec::new(),
            caps,
            min_frame_interval: MIN_FRAME_INTERVAL,
            keepalive_interval: Some(KEEPALIVE),
            model: c.model.clone(),
            firmware_version: None,
            properties: Vec::new(),
        };
        info.validate()?;
        tracing::info!(
            device_id = %info.id,
            bus = BUS,
            driver = DRIVER,
            host = %c.host,
            %addr,
            "opened Govee light"
        );
        Ok(Self {
            info,
            host: c.host.clone(),
            addr,
            socket,
            limiter: ten_per_second(),
            last: None,
            pending: false,
            on: None,
            brightness_sent: false,
        })
    }

    /// The commands that move the light from its known state to `c`.
    fn commands_for(&self, c: Rgb) -> Vec<Value> {
        let mut out = Vec::new();
        if c == Rgb::default() {
            if self.on != Some(false) {
                out.push(turn(false));
            }
            return out;
        }
        if self.on != Some(true) {
            out.push(turn(true));
        }
        if !self.brightness_sent {
            out.push(brightness(100));
        }
        out.push(colorwc(c));
        out
    }

    fn apply(&mut self, c: Rgb, now: Instant) -> Result<()> {
        if self.last == Some(c) && !self.pending {
            return Ok(());
        }
        let cmds = self.commands_for(c);
        if !cmds.is_empty() && !self.limiter.try_take(cmds.len(), now) {
            // Held back; the keepalive re-apply sends it once the window has room.
            self.pending = true;
            return Ok(());
        }
        for cmd in &cmds {
            let bytes = cmd.to_string();
            self.socket
                .send_to(bytes.as_bytes(), self.addr)
                .map_err(|e| offline(Vendor::Govee, &self.host, e))?;
            match cmd["msg"]["cmd"].as_str() {
                Some("turn") => self.on = Some(cmd["msg"]["data"]["value"] == 1),
                Some("brightness") => self.brightness_sent = true,
                _ => {}
            }
        }
        self.last = Some(c);
        self.pending = false;
        Ok(())
    }
}

impl Device for GoveeDevice {
    fn info(&self) -> &DeviceInfo {
        &self.info
    }

    fn set_mode(&mut self, _index: usize, _settings: &ModeSettings) -> Result<()> {
        Err(Error::unsupported(format!(
            "Govee device '{}' only supports direct colour",
            self.info.id
        )))
    }

    fn write_frame(&mut self, frame: Frame<'_>) -> Result<()> {
        check_frame_len(&self.info, &frame)?;
        let Frame::Rgb(colors) = frame else {
            return Err(Error::invalid_params("Govee lights take RGB frames"));
        };
        self.apply(colors[0], Instant::now())
    }

    fn close(&mut self) -> Result<()> {
        // Nothing to release: the light keeps its last colour.
        Ok(())
    }
}

#[cfg(test)]
impl GoveeDevice {
    pub(crate) fn apply_at(&mut self, c: Rgb, now: Instant) -> Result<()> {
        self.apply(c, now)
    }
}
