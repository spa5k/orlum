// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! Yeelight Wi-Fi lights: JSON command lines on TCP 55443, music mode for streaming, and the
//! SSDP-style search on `239.255.255.250:1982`.
//!
//! Protocol notes: `docs/protocols/yeelight.md`. Written from the Yeelight Inter-Operation
//! Specification; no code was copied.

use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4, TcpListener, TcpStream};
use std::sync::Arc;
use std::time::{Duration, Instant};

use lightsmith_core::{
    Caps, DeviceInfo, DeviceKind, Error, ModeSettings, OutputFormat, Result, Rgb, Zone,
};
use serde_json::{Value, json};

use super::udp::{self, ParseReply, ScanSetup};
use super::{
    BUS, Discovery, Found, LightTable, NetLightCandidate, NotifierSlot, RateLimiter, Vendor,
    offline, pick_name, resolve,
};
use crate::{Device, Frame, check_frame_len};

const DRIVER: &str = "yeelight";
/// TCP control port.
pub const PORT: u16 = 55443;
/// Search address.
pub const SEARCH_ADDR: SocketAddrV4 = SocketAddrV4::new(Ipv4Addr::new(239, 255, 255, 250), 1982);
/// Write timeout.
pub const TIMEOUT: Duration = Duration::from_millis(1500);
/// Connect timeout (longer than the two seconds Windows takes to report a refused port).
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
/// How long the bulb has to connect back after `set_music`.
pub const MUSIC_ACCEPT: Duration = Duration::from_secs(2);
/// Frame interval in music mode (no quota).
pub const MUSIC_FRAME_INTERVAL: Duration = Duration::from_millis(50);
/// Frame interval without music mode: one colour command per second (60 per minute quota).
pub const QUOTA_FRAME_INTERVAL: Duration = Duration::from_secs(1);
/// Re-apply interval.
pub const KEEPALIVE: Duration = Duration::from_secs(1);
/// `"sudden"` changes still carry a duration; the spec's minimum is 30 ms.
const DURATION_MS: u32 = 30;

/// The search request.
pub fn search_request() -> &'static str {
    "M-SEARCH * HTTP/1.1\r\nHOST: 239.255.255.250:1982\r\nMAN: \"ssdp:discover\"\r\nST: wifi_bulb\r\n"
}

/// One command line (`{"id":..,"method":..,"params":[..]}\r\n`).
pub fn command(id: u32, method: &str, params: Value) -> String {
    let mut s = json!({"id": id, "method": method, "params": params}).to_string();
    s.push_str("\r\n");
    s
}

/// The colour scaled to full range and the brightness (1-100 %) of `c`.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub fn split_brightness(c: Rgb) -> (u32, u8) {
    let v = c.r.max(c.g).max(c.b);
    if v == 0 {
        return (0, 1);
    }
    let scale = |x: u8| u32::from((f32::from(x) * 255.0 / f32::from(v)).round() as u8);
    let rgb = (scale(c.r) << 16) | (scale(c.g) << 8) | scale(c.b);
    let bright = ((f32::from(v) * 100.0 / 255.0).round() as u8).clamp(1, 100);
    (rgb, bright)
}

/// Parse a search reply into a [`Found`]. The 64-bit `id` gives the stable identity (its
/// low 48 bits stand in for a MAC; the reply carries no MAC).
pub(crate) fn parse_search_reply(bytes: &[u8], _from: SocketAddr) -> Option<Found> {
    let text = std::str::from_utf8(bytes).ok()?;
    let mut lines = text.lines();
    let start = lines.next()?;
    if !start.starts_with("HTTP/1.1 200") && !start.starts_with("NOTIFY") {
        return None;
    }
    let mut host = None;
    let mut id = None;
    let mut model = None;
    let mut name = None;
    for line in lines {
        let Some((k, v)) = line.split_once(':') else {
            continue;
        };
        let v = v.trim();
        match k.trim().to_ascii_lowercase().as_str() {
            "location" => {
                let rest = v.strip_prefix("yeelight://")?;
                let ip = rest.split(':').next()?;
                host = Some(ip.parse::<IpAddr>().ok()?.to_string());
            }
            "id" => {
                let hex = v.trim_start_matches("0x").trim_start_matches("0X");
                let n = u64::from_str_radix(hex, 16).ok()?;
                id = Some(format!("{:012x}", n & 0xFFFF_FFFF_FFFF));
            }
            "model" if !v.is_empty() => model = Some(v.to_owned()),
            "name" if !v.is_empty() => name = Some(v.to_owned()),
            _ => {}
        }
    }
    Some(Found {
        host: host?,
        mac: id?,
        name,
        model,
    })
}

pub(crate) fn start_discovery(
    table: Arc<LightTable>,
    notifier: NotifierSlot,
) -> Option<Box<dyn Discovery>> {
    let parse: ParseReply = Arc::new(parse_search_reply);
    udp::start_scanner(
        Vendor::Yeelight,
        ScanSetup::to(SocketAddr::V4(SEARCH_ADDR)),
        search_request().as_bytes().to_vec(),
        parse,
        table,
        notifier,
    )
}

/// One Yeelight bulb or strip (one colour).
pub struct YeelightDevice {
    info: DeviceInfo,
    host: String,
    control: TcpStream,
    /// The bulb's connection to our music server, when music mode was accepted.
    music: Option<TcpStream>,
    next_id: u32,
    limiter: RateLimiter,
    last_sent: Option<Instant>,
    last: Option<Rgb>,
    pending: bool,
    on: Option<bool>,
    bright: Option<u8>,
}

impl YeelightDevice {
    /// Open a candidate: connect to TCP 55443 and try music mode.
    pub fn open(c: &NetLightCandidate) -> Result<Self> {
        let addr = resolve(Vendor::Yeelight, &c.host, PORT)?;
        Self::open_at(c, addr, MUSIC_ACCEPT)
    }

    pub(crate) fn open_at(c: &NetLightCandidate, addr: SocketAddr, wait: Duration) -> Result<Self> {
        let control = TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT).map_err(|e| {
            let err = offline(Vendor::Yeelight, &c.host, &e);
            if e.kind() == std::io::ErrorKind::ConnectionRefused {
                err.with_hint(format!(
                    "The Yeelight at {} refused TCP port {PORT}; turn on \"LAN Control\" for it in \
                     the Yeelight app.",
                    c.host
                ))
            } else {
                err
            }
        })?;
        let _ = control.set_nodelay(true);
        let _ = control.set_write_timeout(Some(TIMEOUT));
        let mut dev = Self {
            info: DeviceInfo {
                id: c.id.clone(),
                kind: DeviceKind::Light,
                vendor: "Yeelight".to_owned(),
                name: pick_name(
                    c,
                    None,
                    &c.model
                        .as_deref()
                        .map_or_else(|| "Yeelight".to_owned(), |m| format!("Yeelight {m}")),
                ),
                location: c.host.clone(),
                serial: None,
                zones: vec![Zone::single("Light")?],
                modes: Vec::new(),
                caps: {
                    let mut caps = Caps::default();
                    caps.direct = true;
                    caps.per_led = true;
                    caps.output_format = OutputFormat::Rgb;
                    caps
                },
                min_frame_interval: QUOTA_FRAME_INTERVAL,
                keepalive_interval: Some(KEEPALIVE),
                model: c.model.clone(),
                firmware_version: None,
                properties: Vec::new(),
            },
            host: c.host.clone(),
            control,
            music: None,
            next_id: 1,
            limiter: RateLimiter::new(60, Duration::from_secs(60)),
            last_sent: None,
            last: None,
            pending: false,
            on: None,
            bright: None,
        };
        dev.music = dev.start_music(wait);
        if dev.music.is_some() {
            dev.info.min_frame_interval = MUSIC_FRAME_INTERVAL;
        }
        dev.info.validate()?;
        tracing::info!(
            device_id = %dev.info.id,
            bus = BUS,
            driver = DRIVER,
            host = %c.host,
            %addr,
            music = dev.music.is_some(),
            "opened Yeelight"
        );
        Ok(dev)
    }

    /// Listen on the address the control connection uses, ask the bulb to connect, and
    /// wait `wait` for it.
    fn start_music(&mut self, wait: Duration) -> Option<TcpStream> {
        let local = self.control.local_addr().ok()?;
        let listener = TcpListener::bind(SocketAddr::new(local.ip(), 0)).ok()?;
        let port = listener.local_addr().ok()?.port();
        let id = self.take_id();
        let line = command(id, "set_music", json!([1, local.ip().to_string(), port]));
        self.control.write_all(line.as_bytes()).ok()?;
        listener.set_nonblocking(true).ok()?;
        let deadline = Instant::now() + wait;
        while Instant::now() < deadline {
            match listener.accept() {
                Ok((stream, _)) => {
                    let _ = stream.set_nonblocking(false);
                    let _ = stream.set_nodelay(true);
                    let _ = stream.set_write_timeout(Some(TIMEOUT));
                    return Some(stream);
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(20));
                }
                Err(_) => return None,
            }
        }
        tracing::info!(
            device_id = %self.info.id,
            bus = BUS,
            driver = DRIVER,
            host = %self.host,
            "Yeelight did not accept music mode; one colour command per second"
        );
        None
    }

    fn take_id(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1).max(1);
        id
    }

    /// Whether music mode is in use.
    pub fn music_mode(&self) -> bool {
        self.music.is_some()
    }

    /// Read and drop whatever the bulb sent on the control connection (replies and
    /// property notifications), so its buffer never fills.
    fn drain_control(&mut self) {
        if self.control.set_nonblocking(true).is_err() {
            return;
        }
        let mut buf = [0u8; 1024];
        while let Ok(n) = self.control.read(&mut buf) {
            if n == 0 {
                break;
            }
            if let Ok(text) = std::str::from_utf8(&buf[..n])
                && text.contains("\"error\"")
            {
                tracing::debug!(bus = BUS, driver = DRIVER, host = %self.host, reply = %text.trim(), "Yeelight error reply");
            }
        }
        let _ = self.control.set_nonblocking(false);
    }

    /// The command lines that move the light from its known state to `c`.
    fn commands_for(&mut self, c: Rgb) -> Vec<String> {
        let mut out = Vec::new();
        if c == Rgb::default() {
            if self.on != Some(false) {
                let id = self.take_id();
                out.push(command(
                    id,
                    "set_power",
                    json!(["off", "sudden", DURATION_MS]),
                ));
            }
            return out;
        }
        if self.on != Some(true) {
            // Mode 2: turn on in RGB mode.
            let id = self.take_id();
            out.push(command(
                id,
                "set_power",
                json!(["on", "sudden", DURATION_MS, 2]),
            ));
        }
        let (rgb, bright) = split_brightness(c);
        let id = self.take_id();
        out.push(command(id, "set_rgb", json!([rgb, "sudden", DURATION_MS])));
        if self.bright != Some(bright) {
            let id = self.take_id();
            out.push(command(
                id,
                "set_bright",
                json!([bright, "sudden", DURATION_MS]),
            ));
        }
        out
    }

    fn apply(&mut self, c: Rgb, now: Instant) -> Result<()> {
        if self.last == Some(c) && !self.pending {
            return Ok(());
        }
        let music = self.music.is_some();
        if !music {
            self.drain_control();
            let too_soon = self
                .last_sent
                .is_some_and(|t| now.saturating_duration_since(t) < QUOTA_FRAME_INTERVAL);
            if too_soon {
                self.pending = true;
                return Ok(());
            }
        }
        let (prev_id, prev_on, prev_bright) = (self.next_id, self.on, self.bright);
        let cmds = self.commands_for(c);
        if !music && !cmds.is_empty() && !self.limiter.try_take(cmds.len(), now) {
            self.next_id = prev_id;
            (self.on, self.bright) = (prev_on, prev_bright);
            self.pending = true;
            return Ok(());
        }
        let host = self.host.clone();
        let stream = self.music.as_mut().unwrap_or(&mut self.control);
        for line in &cmds {
            stream
                .write_all(line.as_bytes())
                .map_err(|e| offline(Vendor::Yeelight, &host, e))?;
        }
        if c == Rgb::default() {
            self.on = Some(false);
        } else {
            self.on = Some(true);
            self.bright = Some(split_brightness(c).1);
        }
        if !cmds.is_empty() {
            self.last_sent = Some(now);
        }
        self.last = Some(c);
        self.pending = false;
        Ok(())
    }
}

impl Device for YeelightDevice {
    fn info(&self) -> &DeviceInfo {
        &self.info
    }

    fn set_mode(&mut self, _index: usize, _settings: &ModeSettings) -> Result<()> {
        Err(Error::unsupported(format!(
            "Yeelight device '{}' only supports direct colour",
            self.info.id
        )))
    }

    fn write_frame(&mut self, frame: Frame<'_>) -> Result<()> {
        check_frame_len(&self.info, &frame)?;
        let Frame::Rgb(colors) = frame else {
            return Err(Error::invalid_params("Yeelight lights take RGB frames"));
        };
        self.apply(colors[0], Instant::now())
    }

    fn close(&mut self) -> Result<()> {
        // Closing the music connection ends music mode.
        self.music = None;
        Ok(())
    }
}

#[cfg(test)]
impl YeelightDevice {
    pub(crate) fn apply_at(&mut self, c: Rgb, now: Instant) -> Result<()> {
        self.apply(c, now)
    }
}
