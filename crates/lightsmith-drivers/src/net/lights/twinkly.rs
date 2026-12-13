// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! Twinkly LED strings: HTTP `/xled/v1` login and mode, then real-time frames on UDP 7777.
//!
//! Protocol notes: `docs/protocols/twinkly.md`. Written from the xled-docs protocol
//! description (MIT); no code was copied.

use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::Arc;
use std::time::{Duration, Instant};

use lightsmith_core::{
    Caps, DeviceInfo, DeviceKind, Error, ModeSettings, OutputFormat, Result, Rgb, Rgbw, Zone,
};
use serde_json::{Value, json};

use super::http::{HTTP_TIMEOUT, authority};
use super::udp::{self, ParseReply, ScanSetup};
use super::{
    BUS, Discovery, Found, LightTable, NetLightCandidate, NotifierSlot, Vendor, offline, pick_name,
    resolve,
};
use crate::{Device, Frame, check_frame_len};

const DRIVER: &str = "twinkly";
/// HTTP port of the REST API.
pub const HTTP_PORT: u16 = 80;
/// Real-time frame port.
pub const RT_PORT: u16 = 7777;
/// Discovery port.
pub const DISCOVERY_PORT: u16 = 5555;
/// Frame data per version 3 datagram.
pub const V3_FRAGMENT: usize = 900;
/// Frames at most every 40 ms (25 per second; no published limit).
pub const MIN_FRAME_INTERVAL: Duration = Duration::from_millis(40);
/// Re-send interval: the device leaves real-time mode when frames stop.
pub const KEEPALIVE: Duration = Duration::from_secs(1);
/// How often real-time mode is asserted again over HTTP.
pub const MODE_REFRESH: Duration = Duration::from_secs(30);

/// Plain HTTP with JSON bodies and the `X-Auth-Token` header (a trait, so tests use a fake).
pub trait TwinklyHttp: Send + Sync {
    fn get(&self, host: &str, path: &str, token: Option<&str>) -> Result<Value>;
    fn post(&self, host: &str, path: &str, token: Option<&str>, body: &Value) -> Result<Value>;
}

/// Blocking `ureq` implementation of [`TwinklyHttp`].
#[derive(Debug, Clone)]
pub struct UreqTwinklyHttp {
    agent: ureq::Agent,
}

impl UreqTwinklyHttp {
    pub fn new() -> Self {
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(HTTP_TIMEOUT))
            .http_status_as_error(true)
            .build();
        Self {
            agent: config.into(),
        }
    }

    fn map_err(host: &str, err: ureq::Error) -> Error {
        match err {
            ureq::Error::StatusCode(code @ (401 | 403)) => Error::permission_denied(format!(
                "Twinkly at {host} refused the request (HTTP {code})"
            ))
            .with_reason("access_denied"),
            ureq::Error::StatusCode(code) => {
                Error::device_io(format!("Twinkly at {host} returned HTTP status {code}"))
            }
            other => offline(Vendor::Twinkly, host, other),
        }
    }

    fn parse(host: &str, text: &str) -> Result<Value> {
        if text.trim().is_empty() {
            return Ok(Value::Null);
        }
        serde_json::from_str(text)
            .map_err(|e| Error::device_io(format!("invalid JSON from Twinkly at {host}: {e}")))
    }
}

impl Default for UreqTwinklyHttp {
    fn default() -> Self {
        Self::new()
    }
}

impl TwinklyHttp for UreqTwinklyHttp {
    fn get(&self, host: &str, path: &str, token: Option<&str>) -> Result<Value> {
        let url = format!("http://{}{path}", authority(host, HTTP_PORT));
        let mut req = self.agent.get(&url);
        if let Some(t) = token {
            req = req.header("X-Auth-Token", t);
        }
        let mut resp = req.call().map_err(|e| Self::map_err(host, e))?;
        let text = resp
            .body_mut()
            .read_to_string()
            .map_err(|e| Self::map_err(host, e))?;
        Self::parse(host, &text)
    }

    fn post(&self, host: &str, path: &str, token: Option<&str>, body: &Value) -> Result<Value> {
        let url = format!("http://{}{path}", authority(host, HTTP_PORT));
        let mut req = self.agent.post(&url);
        if let Some(t) = token {
            req = req.header("X-Auth-Token", t);
        }
        let mut resp = req.send_json(body).map_err(|e| Self::map_err(host, e))?;
        let text = resp
            .body_mut()
            .read_to_string()
            .map_err(|e| Self::map_err(host, e))?;
        Self::parse(host, &text)
    }
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Standard base64 with padding.
pub fn base64_encode(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = [
            chunk[0],
            chunk.get(1).copied().unwrap_or(0),
            chunk.get(2).copied().unwrap_or(0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(char::from(B64[((n >> (18 - 6 * i)) & 63) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// Decode standard base64 (padding optional); `None` on a bad character.
pub fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut acc = 0u32;
    let mut bits = 0;
    for ch in text.trim().bytes().filter(|&b| b != b'=') {
        let v = u32::try_from(B64.iter().position(|&x| x == ch)?).ok()?;
        acc = (acc << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(u8::try_from((acc >> bits) & 0xFF).ok()?);
        }
    }
    Some(out)
}

/// 32 bytes for the login challenge (not a secret; only has to differ between logins).
fn challenge_bytes() -> [u8; 32] {
    use std::hash::{BuildHasher, Hasher};
    let mut out = [0u8; 32];
    let state = std::collections::hash_map::RandomState::new();
    for (i, chunk) in out.chunks_mut(8).enumerate() {
        let mut h = state.build_hasher();
        h.write_usize(i);
        h.write_u128(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos()),
        );
        chunk.copy_from_slice(&h.finish().to_le_bytes());
    }
    out
}

/// Real-time frame format, chosen from the firmware version.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RtVersion {
    /// `0x01`, token, LED count (1 byte), data. Generation I firmware (below 2.0.0).
    V1,
    /// `0x02`, token, `0x00`, data. Generation II firmware below 2.4.14.
    V2,
    /// `0x03`, token, `0x00 0x00`, fragment number, up to 900 bytes. Firmware 2.4.14 and later.
    V3,
}

/// The frame version for firmware `version` (`"2.4.14"`).
pub fn rt_version(version: &str) -> RtVersion {
    let mut parts = version
        .trim()
        .split('.')
        .map(|p| p.trim().parse::<u32>().unwrap_or(0));
    let v = (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    );
    if v < (2, 0, 0) {
        RtVersion::V1
    } else if v < (2, 4, 14) {
        RtVersion::V2
    } else {
        RtVersion::V3
    }
}

/// The datagrams that carry `data` (per-LED bytes) for `token` (8 raw bytes).
pub fn rt_datagrams(version: RtVersion, token: &[u8], leds: usize, data: &[u8]) -> Vec<Vec<u8>> {
    match version {
        RtVersion::V1 => {
            let mut d = vec![0x01];
            d.extend_from_slice(token);
            d.push(u8::try_from(leds).unwrap_or(u8::MAX));
            d.extend_from_slice(data);
            vec![d]
        }
        RtVersion::V2 => {
            let mut d = vec![0x02];
            d.extend_from_slice(token);
            d.push(0);
            d.extend_from_slice(data);
            vec![d]
        }
        RtVersion::V3 => data
            .chunks(V3_FRAGMENT)
            .enumerate()
            .map(|(i, chunk)| {
                let mut d = vec![0x03];
                d.extend_from_slice(token);
                d.extend_from_slice(&[0, 0, u8::try_from(i).unwrap_or(u8::MAX)]);
                d.extend_from_slice(chunk);
                d
            })
            .collect(),
    }
}

/// The discovery request (`0x01` + `discover`).
pub const DISCOVERY_REQUEST: &[u8] = b"\x01discover";

/// The IP address in a discovery reply (first four bytes, last octet first).
pub fn parse_discovery_ip(bytes: &[u8]) -> Option<Ipv4Addr> {
    if bytes.len() < 7 || bytes.last() != Some(&0) {
        return None;
    }
    Some(Ipv4Addr::new(bytes[3], bytes[2], bytes[1], bytes[0]))
}

/// Device facts from `gestalt`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gestalt {
    pub leds: usize,
    pub rgbw: bool,
    pub mac: Option<String>,
    pub name: Option<String>,
    pub product: Option<String>,
}

pub fn parse_gestalt(v: &Value) -> Option<Gestalt> {
    let text = |k: &str| {
        v.get(k)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map(str::to_owned)
    };
    Some(Gestalt {
        leds: usize::try_from(v.get("number_of_led")?.as_u64()?).ok()?,
        rgbw: text("led_profile").is_some_and(|p| p.eq_ignore_ascii_case("RGBW")),
        mac: text("mac").and_then(|m| udp::mac12(&m)),
        name: text("device_name"),
        product: text("product_code").or_else(|| text("product_name")),
    })
}

pub(crate) fn start_discovery(
    table: Arc<LightTable>,
    notifier: NotifierSlot,
) -> Option<Box<dyn Discovery>> {
    let http: Arc<dyn TwinklyHttp> = Arc::new(UreqTwinklyHttp::new());
    let parse: ParseReply = Arc::new(move |bytes: &[u8], _from: SocketAddr| {
        let ip = parse_discovery_ip(bytes)?;
        let g = parse_gestalt(&http.get(&ip.to_string(), "/xled/v1/gestalt", None).ok()?)?;
        Some(Found {
            host: ip.to_string(),
            mac: g.mac?,
            name: g.name,
            model: g.product,
        })
    });
    udp::start_scanner(
        Vendor::Twinkly,
        ScanSetup::to(SocketAddr::from((Ipv4Addr::BROADCAST, DISCOVERY_PORT))),
        DISCOVERY_REQUEST.to_vec(),
        parse,
        table,
        notifier,
    )
}

/// An authenticated session.
struct Session {
    /// Token as sent in `X-Auth-Token` (base64).
    header: String,
    /// The same token decoded (8 bytes), as sent in frames.
    raw: Vec<u8>,
    /// When to log in again.
    renew_at: Instant,
}

/// One Twinkly device: one LED per light, RGB or RGBW.
pub struct TwinklyDevice {
    info: DeviceInfo,
    host: String,
    http: Arc<dyn TwinklyHttp>,
    addr: SocketAddr,
    socket: UdpSocket,
    version: RtVersion,
    leds: usize,
    rgbw: bool,
    session: Option<Session>,
    mode_at: Option<Instant>,
}

fn code_ok(v: &Value) -> bool {
    v.get("code")
        .and_then(Value::as_i64)
        .is_none_or(|c| c == 1000)
}

impl TwinklyDevice {
    /// Open a candidate: read `gestalt` and the firmware version, log in and select
    /// real-time mode.
    pub fn open(c: &NetLightCandidate, http: Arc<dyn TwinklyHttp>) -> Result<Self> {
        let addr = resolve(Vendor::Twinkly, &c.host, RT_PORT)?;
        Self::open_at(c, http, addr)
    }

    pub(crate) fn open_at(
        c: &NetLightCandidate,
        http: Arc<dyn TwinklyHttp>,
        addr: SocketAddr,
    ) -> Result<Self> {
        let g = parse_gestalt(&http.get(&c.host, "/xled/v1/gestalt", None)?).ok_or_else(|| {
            Error::device_io(format!(
                "unexpected gestalt reply from Twinkly at {}",
                c.host
            ))
        })?;
        if g.leds == 0 {
            return Err(Error::device_io(format!(
                "Twinkly at {} reports no LEDs",
                c.host
            )));
        }
        let fw = http
            .get(&c.host, "/xled/v1/fw/version", None)?
            .get("version")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let version = rt_version(fw.as_deref().unwrap_or("0"));
        if version == RtVersion::V1 && g.leds > 255 {
            return Err(Error::unsupported(format!(
                "Twinkly at {} has {} LEDs, more than version 1 frames can carry",
                c.host, g.leds
            ))
            .with_reason("unsupported"));
        }
        if let Some(mac) = &g.mac {
            c.record_mac(mac);
        }
        let socket = udp::bind_for(Vendor::Twinkly, addr)?;
        let mut caps = Caps::default();
        caps.direct = true;
        caps.per_led = true;
        caps.output_format = if g.rgbw {
            OutputFormat::Rgbw
        } else {
            OutputFormat::Rgb
        };
        let info = DeviceInfo {
            id: c.id.clone(),
            kind: DeviceKind::Light,
            vendor: "Twinkly".to_owned(),
            name: pick_name(c, g.name.as_deref(), "Twinkly"),
            location: c.host.clone(),
            serial: g.mac.clone(),
            zones: vec![Zone::linear("Lights", g.leds, None)?],
            modes: Vec::new(),
            caps,
            min_frame_interval: MIN_FRAME_INTERVAL,
            keepalive_interval: Some(KEEPALIVE),
            model: g.product.clone().or_else(|| c.model.clone()),
            firmware_version: fw,
            properties: Vec::new(),
        };
        info.validate()?;
        let mut dev = Self {
            info,
            host: c.host.clone(),
            http,
            addr,
            socket,
            version,
            leds: g.leds,
            rgbw: g.rgbw,
            session: None,
            mode_at: None,
        };
        dev.ensure_rt(Instant::now())?;
        tracing::info!(
            device_id = %dev.info.id,
            bus = BUS,
            driver = DRIVER,
            host = %dev.host,
            leds = dev.leds,
            rgbw = dev.rgbw,
            rt = ?dev.version,
            "opened Twinkly"
        );
        Ok(dev)
    }

    /// The frame version in use.
    pub fn rt(&self) -> RtVersion {
        self.version
    }

    fn login(&self, now: Instant) -> Result<Session> {
        let challenge = base64_encode(&challenge_bytes());
        let r = self.http.post(
            &self.host,
            "/xled/v1/login",
            None,
            &json!({"challenge": challenge}),
        )?;
        let header = r
            .get("authentication_token")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| Error::device_io(format!("Twinkly at {} gave no token", self.host)))?;
        let raw = base64_decode(&header)
            .filter(|t| t.len() == 8)
            .ok_or_else(|| {
                Error::device_io(format!("Twinkly at {} gave a bad token", self.host))
            })?;
        let response = r.get("challenge-response").cloned().unwrap_or(Value::Null);
        let v = self.http.post(
            &self.host,
            "/xled/v1/verify",
            Some(&header),
            &json!({"challenge-response": response}),
        )?;
        if !code_ok(&v) {
            return Err(Error::device_io(format!(
                "Twinkly at {} rejected the login",
                self.host
            )));
        }
        let expires = r
            .get("authentication_token_expires_in")
            .and_then(Value::as_u64)
            .unwrap_or(14_400);
        Ok(Session {
            header,
            raw,
            renew_at: now + Duration::from_secs(expires.saturating_sub(300).max(60)),
        })
    }

    /// Log in when needed and (re)select real-time mode every [`MODE_REFRESH`].
    fn ensure_rt(&mut self, now: Instant) -> Result<()> {
        let renew = self.session.as_ref().is_none_or(|s| now >= s.renew_at);
        if renew {
            self.session = Some(self.login(now)?);
            self.mode_at = None;
        }
        if self.mode_at.is_some_and(|t| now < t + MODE_REFRESH) {
            return Ok(());
        }
        let header = self.session.as_ref().map(|s| s.header.clone());
        let v = self.http.post(
            &self.host,
            "/xled/v1/led/mode",
            header.as_deref(),
            &json!({"mode": "rt"}),
        )?;
        if !code_ok(&v) {
            // The token may have been invalidated by another client: log in next time.
            self.session = None;
            return Err(Error::device_io(format!(
                "Twinkly at {} did not enter real-time mode",
                self.host
            )));
        }
        self.mode_at = Some(now);
        Ok(())
    }

    fn pixels(&self, frame: &Frame<'_>) -> Vec<u8> {
        let per = if self.rgbw { 4 } else { 3 };
        let mut out = Vec::with_capacity(self.leds * per);
        let mut push = |c: Rgbw| {
            if self.rgbw {
                out.extend_from_slice(&[c.w, c.r, c.g, c.b]);
            } else {
                out.extend_from_slice(&[c.r, c.g, c.b]);
            }
        };
        match frame {
            Frame::Rgb(colors) => colors.iter().for_each(|c: &Rgb| {
                push(Rgbw {
                    r: c.r,
                    g: c.g,
                    b: c.b,
                    w: 0,
                });
            }),
            Frame::Rgbw(colors) => colors.iter().copied().for_each(&mut push),
        }
        out
    }

    fn send(&mut self, frame: &Frame<'_>, now: Instant) -> Result<()> {
        self.ensure_rt(now)?;
        let data = self.pixels(frame);
        let token = self
            .session
            .as_ref()
            .map(|s| s.raw.clone())
            .unwrap_or_default();
        for d in rt_datagrams(self.version, &token, self.leds, &data) {
            self.socket
                .send_to(&d, self.addr)
                .map_err(|e| offline(Vendor::Twinkly, &self.host, e))?;
        }
        Ok(())
    }
}

impl Device for TwinklyDevice {
    fn info(&self) -> &DeviceInfo {
        &self.info
    }

    fn set_mode(&mut self, _index: usize, _settings: &ModeSettings) -> Result<()> {
        Err(Error::unsupported(format!(
            "Twinkly device '{}' only supports direct colour",
            self.info.id
        )))
    }

    fn write_frame(&mut self, frame: Frame<'_>) -> Result<()> {
        check_frame_len(&self.info, &frame)?;
        self.send(&frame, Instant::now())
    }

    fn close(&mut self) -> Result<()> {
        // The device returns to its own effect when frames stop.
        Ok(())
    }
}
