// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! WiZ lights: JSON datagrams on UDP 38899 (`getSystemConfig`, `setPilot`).
//!
//! Protocol notes: `docs/protocols/wiz.md`. Written from protocol facts (pywizlight, MIT, and
//! OpenRGB's `PhilipsWizController`, GPL-2.0-or-later); no code was copied.

use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::Arc;
use std::time::{Duration, Instant};

use lightsmith_core::{
    Caps, DeviceInfo, DeviceKind, Error, ModeSettings, OutputFormat, Result, Rgb, Zone,
};
use serde_json::{Value, json};

use super::udp::{self, ParseReply, ScanSetup};
use super::{
    BUS, Discovery, Found, LightTable, NetLightCandidate, NotifierSlot, RateLimiter, Vendor,
    offline, pick_name, resolve, ten_per_second,
};
use crate::{Device, Frame, check_frame_len};

const DRIVER: &str = "wiz";
/// UDP port of every WiZ light.
pub const PORT: u16 = 38899;
/// Frames at most every 100 ms (ten per second).
pub const MIN_FRAME_INTERVAL: Duration = Duration::from_millis(100);
/// Re-apply interval, so a frame held back by the rate limit is sent later.
pub const KEEPALIVE: Duration = Duration::from_secs(1);
/// Lowest `dimming` value WiZ lights accept by default.
pub const MIN_DIMMING: u8 = 10;

/// `getSystemConfig` request.
pub fn get_system_config() -> Value {
    json!({"method": "getSystemConfig", "params": {}})
}

/// Discovery broadcast (`registration` with `register` false, the form pywizlight uses).
pub fn registration() -> Value {
    json!({"method": "registration", "params": {
        "phoneMac": "AAAAAAAAAAAA", "register": false, "phoneIp": "1.2.3.4", "id": "1"
    }})
}

/// `setPilot` for `c`: black turns the light off; other colours are scaled to full range
/// with the brightness carried in `dimming` (10-100 %).
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub fn set_pilot(c: Rgb) -> Value {
    let v = c.r.max(c.g).max(c.b);
    if v == 0 {
        return json!({"method": "setPilot", "params": {"state": false}});
    }
    let scale = |x: u8| ((f32::from(x) * 255.0 / f32::from(v)).round()) as u8;
    let dimming = ((f32::from(v) * 100.0 / 255.0).round() as u8).clamp(MIN_DIMMING, 100);
    json!({"method": "setPilot", "params": {
        "state": true,
        "r": scale(c.r), "g": scale(c.g), "b": scale(c.b),
        "c": 0, "w": 0,
        "dimming": dimming
    }})
}

fn result_of(bytes: &[u8], method: &str) -> Option<Value> {
    let v: Value = serde_json::from_slice(bytes).ok()?;
    if v.get("method").and_then(Value::as_str) != Some(method) {
        return None;
    }
    v.get("result").cloned()
}

/// Parse a discovery reply.
pub(crate) fn parse_registration(bytes: &[u8], from: SocketAddr) -> Option<Found> {
    let r = result_of(bytes, "registration").or_else(|| result_of(bytes, "getPilot"))?;
    let mac = udp::mac12(r.get("mac")?.as_str()?)?;
    Some(Found {
        host: from.ip().to_string(),
        mac,
        name: None,
        model: None,
    })
}

pub(crate) fn start_discovery(
    table: Arc<LightTable>,
    notifier: NotifierSlot,
) -> Option<Box<dyn Discovery>> {
    let parse: ParseReply = Arc::new(parse_registration);
    udp::start_scanner(
        Vendor::Wiz,
        ScanSetup::to(SocketAddr::from((Ipv4Addr::BROADCAST, PORT))),
        registration().to_string().into_bytes(),
        parse,
        table,
        notifier,
    )
}

/// One WiZ bulb or strip (one colour).
pub struct WizDevice {
    info: DeviceInfo,
    host: String,
    addr: SocketAddr,
    socket: UdpSocket,
    limiter: RateLimiter,
    last: Option<Rgb>,
    pending: bool,
}

impl WizDevice {
    /// Open a candidate: ask `getSystemConfig` for its MAC and module name.
    pub fn open(c: &NetLightCandidate) -> Result<Self> {
        let addr = resolve(Vendor::Wiz, &c.host, PORT)?;
        Self::open_at(c, addr, 3, Duration::from_millis(300))
    }

    pub(crate) fn open_at(
        c: &NetLightCandidate,
        addr: SocketAddr,
        tries: u32,
        timeout: Duration,
    ) -> Result<Self> {
        let socket = udp::bind_for(Vendor::Wiz, addr)?;
        let req = get_system_config().to_string();
        let cfg = udp::request(&socket, addr, req.as_bytes(), tries, timeout, |b| {
            result_of(b, "getSystemConfig")
        })
        .map_err(|e| offline(Vendor::Wiz, &c.host, e))?
        .ok_or_else(|| offline(Vendor::Wiz, &c.host, "no reply to getSystemConfig"))?;
        let mac = cfg.get("mac").and_then(Value::as_str).and_then(udp::mac12);
        if let Some(mac) = &mac {
            c.record_mac(mac);
        }
        let module = cfg
            .get("moduleName")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let fw = cfg
            .get("fwVersion")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let mut caps = Caps::default();
        caps.direct = true;
        caps.per_led = true;
        caps.output_format = OutputFormat::Rgb;
        let info = DeviceInfo {
            id: c.id.clone(),
            kind: DeviceKind::Light,
            vendor: "WiZ".to_owned(),
            name: pick_name(c, None, "WiZ light"),
            location: c.host.clone(),
            serial: mac,
            zones: vec![Zone::single("Light")?],
            modes: Vec::new(),
            caps,
            min_frame_interval: MIN_FRAME_INTERVAL,
            keepalive_interval: Some(KEEPALIVE),
            model: module.or_else(|| c.model.clone()),
            firmware_version: fw,
            properties: Vec::new(),
        };
        info.validate()?;
        tracing::info!(
            device_id = %info.id,
            bus = BUS,
            driver = DRIVER,
            host = %c.host,
            %addr,
            "opened WiZ light"
        );
        Ok(Self {
            info,
            host: c.host.clone(),
            addr,
            socket,
            limiter: ten_per_second(),
            last: None,
            pending: false,
        })
    }

    fn apply(&mut self, c: Rgb, now: Instant) -> Result<()> {
        if self.last == Some(c) && !self.pending {
            return Ok(());
        }
        if !self.limiter.try_take(1, now) {
            self.pending = true;
            return Ok(());
        }
        let bytes = set_pilot(c).to_string();
        self.socket
            .send_to(bytes.as_bytes(), self.addr)
            .map_err(|e| offline(Vendor::Wiz, &self.host, e))?;
        self.last = Some(c);
        self.pending = false;
        Ok(())
    }
}

impl Device for WizDevice {
    fn info(&self) -> &DeviceInfo {
        &self.info
    }

    fn set_mode(&mut self, _index: usize, _settings: &ModeSettings) -> Result<()> {
        Err(Error::unsupported(format!(
            "WiZ device '{}' only supports direct colour",
            self.info.id
        )))
    }

    fn write_frame(&mut self, frame: Frame<'_>) -> Result<()> {
        check_frame_len(&self.info, &frame)?;
        let Frame::Rgb(colors) = frame else {
            return Err(Error::invalid_params("WiZ lights take RGB frames"));
        };
        self.apply(colors[0], Instant::now())
    }

    fn close(&mut self) -> Result<()> {
        Ok(())
    }
}

#[cfg(test)]
impl WizDevice {
    pub(crate) fn apply_at(&mut self, c: Rgb, now: Instant) -> Result<()> {
        self.apply(c, now)
    }
}
