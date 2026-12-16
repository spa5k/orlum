// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! TP-Link Kasa smart bulbs and light strips over the legacy port 9999 protocol (XOR autokey
//! cipher, JSON). KLAP and Tapo devices need account credentials and are not supported.
//!
//! Protocol notes: `docs/protocols/tp-link-kasa.md`. Written from protocol facts (python-kasa,
//! GPL-3.0-or-later, and OpenRGB's `KasaSmartController`, GPL-2.0-or-later); no code was
//! copied.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::sync::Arc;
use std::time::{Duration, Instant};

use orlum_core::{
    Caps, DeviceInfo, DeviceKind, Error, ModeSettings, OutputFormat, Result, Rgb, Zone,
};
use serde_json::{Value, json};

use super::lifx::rgb_to_hsv;
use super::udp::{self, ParseReply, ScanSetup};
use super::{
    BUS, Discovery, Found, LightTable, NetLightCandidate, NotifierSlot, RateLimiter, Vendor,
    offline, pick_name, resolve,
};
use crate::{Device, Frame, check_frame_len};

const DRIVER: &str = "kasa";
/// TCP (control) and UDP (discovery) port of the legacy protocol.
pub(crate) const PORT: u16 = 9999;
/// First key of the autokey cipher.
pub(crate) const INITIAL_KEY: u8 = 171;
/// Read and write timeout.
pub(crate) const TIMEOUT: Duration = Duration::from_millis(1500);
/// Connect timeout. Windows retries a refused connection for about two seconds before it
/// reports it, so this is longer than that, or a KLAP-only device would look offline.
pub(crate) const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
/// Frames at most every 200 ms (no published limit; Kasa bulbs are slow to answer).
pub(crate) const MIN_FRAME_INTERVAL: Duration = Duration::from_millis(200);
/// Re-apply interval, so a frame held back by the rate limit is sent later.
pub(crate) const KEEPALIVE: Duration = Duration::from_secs(1);
/// Largest reply Orlum reads.
const MAX_REPLY: usize = 64 * 1024;

const BULB_SERVICE: &str = "smartlife.iot.smartbulb.lightingservice";
const STRIP_SERVICE: &str = "smartlife.iot.lightStrip";

/// XOR autokey: each output byte is the input byte XOR the previous output byte.
pub(crate) fn encrypt(plain: &[u8]) -> Vec<u8> {
    let mut key = INITIAL_KEY;
    plain
        .iter()
        .map(|&b| {
            key ^= b;
            key
        })
        .collect()
}

/// Inverse of [`encrypt`].
pub(crate) fn decrypt(cipher: &[u8]) -> Vec<u8> {
    let mut key = INITIAL_KEY;
    cipher
        .iter()
        .map(|&c| {
            let p = key ^ c;
            key = c;
            p
        })
        .collect()
}

/// A TCP message: 4-byte big-endian plaintext length, then the encrypted JSON.
pub(crate) fn frame_tcp(json: &str) -> Vec<u8> {
    let len = u32::try_from(json.len()).unwrap_or(u32::MAX);
    let mut out = len.to_be_bytes().to_vec();
    out.extend(encrypt(json.as_bytes()));
    out
}

/// `get_sysinfo` request.
pub(crate) fn get_sysinfo() -> Value {
    json!({"system": {"get_sysinfo": {}}})
}

/// HSV as Kasa wants it: hue 0-360, saturation and brightness 0-100.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub(crate) fn kasa_hsv(c: Rgb) -> (u16, u8, u8) {
    let (h, s, v) = rgb_to_hsv(c);
    let hue = (h.round() as u16) % 360;
    let sat = (s * 100.0).round() as u8;
    let mut bri = (v * 100.0).round() as u8;
    if bri == 0 && v > 0.0 {
        bri = 1;
    }
    (hue, sat, bri)
}

/// Which lighting service a device has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Bulb,
    Strip,
}

/// The light-state command for `c` (black turns the light off).
pub(crate) fn light_state(kind: Kind, c: Rgb) -> Value {
    let (hue, sat, bri) = kasa_hsv(c);
    match kind {
        Kind::Bulb if bri == 0 => json!({BULB_SERVICE: {"transition_light_state": {
            "on_off": 0, "transition_period": 0
        }}}),
        Kind::Bulb => json!({BULB_SERVICE: {"transition_light_state": {
            "on_off": 1, "hue": hue, "saturation": sat, "brightness": bri,
            "color_temp": 0, "ignore_default": 1, "transition_period": 0
        }}}),
        Kind::Strip if bri == 0 => json!({STRIP_SERVICE: {"set_light_state": {
            "on_off": 0, "transition": 0
        }}}),
        Kind::Strip => json!({STRIP_SERVICE: {"set_light_state": {
            "on_off": 1, "hue": hue, "saturation": sat, "brightness": bri,
            "color_temp": 0, "transition": 0
        }}}),
    }
}

/// What `get_sysinfo` says about a device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SysInfo {
    pub kind: Option<Kind>,
    pub is_color: bool,
    pub mac: Option<String>,
    pub alias: Option<String>,
    pub model: Option<String>,
    pub sw_ver: Option<String>,
}

/// Parse a `get_sysinfo` reply.
pub(crate) fn parse_sysinfo(v: &Value) -> Option<SysInfo> {
    let s = v.get("system")?.get("get_sysinfo")?;
    let text = |k: &str| {
        s.get(k)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map(str::to_owned)
    };
    let dev_type = text("mic_type")
        .or_else(|| text("type"))?
        .to_ascii_lowercase();
    let model = text("model");
    let kind = if !dev_type.contains("smartbulb") {
        None
    } else if s.get("length").is_some() || model.as_deref().is_some_and(|m| m.starts_with("KL4")) {
        Some(Kind::Strip)
    } else {
        Some(Kind::Bulb)
    };
    Some(SysInfo {
        kind,
        is_color: s.get("is_color").and_then(Value::as_i64) == Some(1),
        mac: text("mac")
            .or_else(|| text("mic_mac"))
            .and_then(|m| udp::mac12(&m)),
        alias: text("alias"),
        model,
        sw_ver: text("sw_ver"),
    })
}

/// Parse a discovery reply (encrypted JSON without a length prefix). Only colour lights.
pub(crate) fn parse_discovery(bytes: &[u8], from: SocketAddr) -> Option<Found> {
    let v: Value = serde_json::from_slice(&decrypt(bytes)).ok()?;
    let info = parse_sysinfo(&v)?;
    if info.kind.is_none() || !info.is_color {
        return None;
    }
    Some(Found {
        host: from.ip().to_string(),
        mac: info.mac?,
        name: info.alias,
        model: info.model,
    })
}

pub(crate) fn start_discovery(
    table: Arc<LightTable>,
    notifier: NotifierSlot,
) -> Option<Box<dyn Discovery>> {
    let parse: ParseReply = Arc::new(parse_discovery);
    udp::start_scanner(
        Vendor::Kasa,
        ScanSetup::to(SocketAddr::from((Ipv4Addr::BROADCAST, PORT))),
        encrypt(get_sysinfo().to_string().as_bytes()),
        parse,
        table,
        notifier,
    )
}

/// The error for a device that refuses port 9999.
pub(crate) fn klap_only(host: &str) -> Error {
    Error::unsupported(format!(
        "the TP-Link device at {host} does not accept the legacy protocol on port 9999"
    ))
    .with_reason(orlum_core::reason::UNSUPPORTED)
    .with_hint(
        "Newer Kasa firmware (KLAP) and Tapo devices only accept commands signed with a TP-Link \
         cloud account. Orlum does not use account credentials, so these devices are not \
         supported.",
    )
}

/// One request over a fresh or kept TCP connection.
fn exchange(stream: &mut TcpStream, json: &str) -> std::io::Result<Value> {
    stream.write_all(&frame_tcp(json))?;
    let mut len = [0u8; 4];
    stream.read_exact(&mut len)?;
    let n = usize::try_from(u32::from_be_bytes(len)).unwrap_or(usize::MAX);
    if n > MAX_REPLY {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "reply too long",
        ));
    }
    let mut body = vec![0u8; n];
    stream.read_exact(&mut body)?;
    serde_json::from_slice(&decrypt(&body))
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
}

fn connect(addr: SocketAddr) -> std::io::Result<TcpStream> {
    let stream = TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT)?;
    let _ = stream.set_read_timeout(Some(TIMEOUT));
    let _ = stream.set_write_timeout(Some(TIMEOUT));
    let _ = stream.set_nodelay(true);
    Ok(stream)
}

/// One Kasa colour bulb or light strip (one colour).
pub(crate) struct KasaDevice {
    info: DeviceInfo,
    host: String,
    addr: SocketAddr,
    kind: Kind,
    stream: Option<TcpStream>,
    limiter: RateLimiter,
    last: Option<Rgb>,
    pending: bool,
}

impl KasaDevice {
    /// Open a candidate: connect to TCP 9999 and read `get_sysinfo`.
    pub(crate) fn open(c: &NetLightCandidate) -> Result<Self> {
        let addr = resolve(Vendor::Kasa, &c.host, PORT)?;
        Self::open_at(c, addr)
    }

    pub(crate) fn open_at(c: &NetLightCandidate, addr: SocketAddr) -> Result<Self> {
        // A refused port at open means the device does not speak the legacy protocol.
        let mut stream = connect(addr).map_err(|e| {
            if e.kind() == std::io::ErrorKind::ConnectionRefused {
                klap_only(&c.host)
            } else {
                offline(Vendor::Kasa, &c.host, e)
            }
        })?;
        let reply = exchange(&mut stream, &get_sysinfo().to_string())
            .map_err(|e| offline(Vendor::Kasa, &c.host, e))?;
        let si = parse_sysinfo(&reply).ok_or_else(|| {
            Error::device_io(format!(
                "unexpected get_sysinfo reply from the Kasa device at {}",
                c.host
            ))
        })?;
        let Some(kind) = si.kind.filter(|_| si.is_color) else {
            return Err(Error::unsupported(format!(
                "the Kasa device at {} is not a colour light",
                c.host
            ))
            .with_reason(orlum_core::reason::UNSUPPORTED)
            .with_hint("Orlum drives Kasa colour bulbs and light strips only."));
        };
        if let Some(mac) = &si.mac {
            c.record_mac(mac);
        }
        let mut caps = Caps::default();
        caps.direct = true;
        caps.per_led = true;
        caps.output_format = OutputFormat::Rgb;
        let fallback = si
            .model
            .as_deref()
            .map_or_else(|| "Kasa light".to_owned(), |m| format!("Kasa {m}"));
        let info = DeviceInfo::new(
            c.id.clone(),
            DeviceKind::Light,
            "TP-Link",
            pick_name(c, si.alias.as_deref(), &fallback),
            c.host.clone(),
        )
        .with_serial(si.mac.clone())
        .with_zones(vec![Zone::single("Light")?])
        .with_caps(caps)
        .with_min_frame_interval(MIN_FRAME_INTERVAL)
        .with_keepalive_interval(Some(KEEPALIVE))
        .with_model(si.model.clone().or_else(|| c.model.clone()))
        .with_firmware_version(si.sw_ver);
        info.validate()?;
        tracing::info!(
            device_id = %info.id,
            bus = BUS,
            driver = DRIVER,
            host = %c.host,
            %addr,
            kind = ?kind,
            "opened Kasa light"
        );
        Ok(Self {
            info,
            host: c.host.clone(),
            addr,
            kind,
            stream: Some(stream),
            limiter: RateLimiter::new(5, Duration::from_secs(1)),
            last: None,
            pending: false,
        })
    }

    /// Send `json`, reconnecting once if the kept connection was closed by the device.
    fn send(&mut self, json: &str) -> Result<()> {
        for attempt in 0..2 {
            if self.stream.is_none() {
                // The device spoke the legacy protocol at open, so a refused reconnect means
                // it is going away or restarting, not that it needs KLAP.
                let stream =
                    connect(self.addr).map_err(|e| offline(Vendor::Kasa, &self.host, e))?;
                self.stream = Some(stream);
            }
            let Some(stream) = self.stream.as_mut() else {
                continue;
            };
            match exchange(stream, json) {
                Ok(_) => return Ok(()),
                Err(e) => {
                    self.stream = None;
                    if attempt == 1 {
                        return Err(offline(Vendor::Kasa, &self.host, e));
                    }
                }
            }
        }
        Ok(())
    }

    fn apply(&mut self, c: Rgb, now: Instant) -> Result<()> {
        if self.last == Some(c) && !self.pending {
            return Ok(());
        }
        if !self.limiter.try_take(1, now) {
            self.pending = true;
            return Ok(());
        }
        self.send(&light_state(self.kind, c).to_string())?;
        self.last = Some(c);
        self.pending = false;
        Ok(())
    }
}

impl Device for KasaDevice {
    fn info(&self) -> &DeviceInfo {
        &self.info
    }

    fn set_mode(&mut self, _index: usize, _settings: &ModeSettings) -> Result<()> {
        Err(Error::unsupported(format!(
            "Kasa device '{}' only supports direct colour",
            self.info.id
        )))
    }

    fn write_frame(&mut self, frame: Frame<'_>) -> Result<()> {
        check_frame_len(&self.info, &frame)?;
        let Frame::Rgb(colors) = frame else {
            return Err(Error::invalid_params("Kasa lights take RGB frames"));
        };
        self.apply(colors[0], Instant::now())
    }

    fn close(&mut self) -> Result<()> {
        self.stream = None;
        Ok(())
    }
}
