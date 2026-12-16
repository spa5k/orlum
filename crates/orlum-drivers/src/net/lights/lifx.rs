// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! LIFX LAN protocol: binary UDP messages on port 56700.
//!
//! Protocol notes: `docs/protocols/lifx.md`. Written from the official LIFX LAN protocol
//! documentation; no code was copied.

use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::Arc;
use std::time::{Duration, Instant};

use orlum_core::hex;
use orlum_core::{
    Caps, DeviceInfo, DeviceKind, Error, ModeSettings, OutputFormat, Result, Rgb, Zone,
};

use super::udp::{self, ParseReply, ScanSetup};
use super::{
    BUS, Discovery, Found, LightTable, NetLightCandidate, NotifierSlot, RateLimiter, Vendor,
    offline, pick_name, resolve,
};
use crate::{Device, Frame, check_frame_len};

const DRIVER: &str = "lifx";
/// UDP port of every LIFX device.
pub(crate) const PORT: u16 = 56700;
/// Protocol number carried in every header.
pub(crate) const PROTOCOL: u16 = 1024;
/// Header length in bytes.
pub(crate) const HEADER_LEN: usize = 36;
/// Source id Orlum puts in its headers (any value other than 0 and 1).
pub(crate) const SOURCE: u32 = 0x4C53_0001;
/// Kelvin sent with colours (ignored by the bulb when saturation is above zero).
pub(crate) const KELVIN: u16 = 3500;
/// Frames at most every 50 ms; together with the window below, at most 20 messages per second.
pub(crate) const MIN_FRAME_INTERVAL: Duration = Duration::from_millis(50);
/// Re-apply interval, so a frame held back by the rate limit is sent later.
pub(crate) const KEEPALIVE: Duration = Duration::from_secs(1);
/// Colours per `SetExtendedColorZones` message.
pub(crate) const EXTENDED_ZONES_PER_MESSAGE: usize = 82;

/// Message numbers used by Orlum.
pub(crate) mod msg {
    pub(crate) const GET_SERVICE: u16 = 2;
    pub(crate) const STATE_SERVICE: u16 = 3;
    pub(crate) const SET_POWER: u16 = 21;
    pub(crate) const GET_LABEL: u16 = 23;
    pub(crate) const STATE_LABEL: u16 = 25;
    pub(crate) const GET_VERSION: u16 = 32;
    pub(crate) const STATE_VERSION: u16 = 33;
    pub(crate) const SET_COLOR: u16 = 102;
    pub(crate) const STATE_UNHANDLED: u16 = 223;
    pub(crate) const SET_EXTENDED_COLOR_ZONES: u16 = 510;
    pub(crate) const GET_EXTENDED_COLOR_ZONES: u16 = 511;
    pub(crate) const STATE_EXTENDED_COLOR_ZONES: u16 = 512;
    pub(crate) const GET_DEVICE_CHAIN: u16 = 701;
    pub(crate) const STATE_DEVICE_CHAIN: u16 = 702;
    pub(crate) const SET_64: u16 = 715;
}

/// Frame, frame address and protocol header fields Orlum sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Header {
    pub tagged: bool,
    pub source: u32,
    /// Six MAC bytes and two zero bytes; all zero means every device.
    pub target: [u8; 8],
    pub ack_required: bool,
    pub res_required: bool,
    pub sequence: u8,
    pub msg_type: u16,
}

impl Header {
    /// A header for `msg_type` to `target` (all zero sets `tagged`).
    pub(crate) fn to(target: [u8; 8], msg_type: u16, sequence: u8, res_required: bool) -> Self {
        Self {
            tagged: target == [0; 8],
            source: SOURCE,
            target,
            ack_required: false,
            res_required,
            sequence,
            msg_type,
        }
    }
}

/// Encode one message: 36-byte header (little-endian) followed by `payload`.
pub(crate) fn encode(h: &Header, payload: &[u8]) -> Vec<u8> {
    let size = u16::try_from(HEADER_LEN + payload.len()).unwrap_or(u16::MAX);
    let mut out = Vec::with_capacity(HEADER_LEN + payload.len());
    out.extend_from_slice(&size.to_le_bytes());
    // protocol (12 bits) | addressable (bit 12, always 1) | tagged (bit 13) | origin 0.
    let flags = PROTOCOL | 0x1000 | if h.tagged { 0x2000 } else { 0 };
    out.extend_from_slice(&flags.to_le_bytes());
    out.extend_from_slice(&h.source.to_le_bytes());
    out.extend_from_slice(&h.target);
    out.extend_from_slice(&[0; 6]);
    out.push(u8::from(h.res_required) | (u8::from(h.ack_required) << 1));
    out.push(h.sequence);
    out.extend_from_slice(&[0; 8]);
    out.extend_from_slice(&h.msg_type.to_le_bytes());
    out.extend_from_slice(&[0; 2]);
    out.extend_from_slice(payload);
    out
}

/// Decode a datagram: its header and payload, when size and protocol are right.
pub(crate) fn decode(bytes: &[u8]) -> Option<(Header, &[u8])> {
    if bytes.len() < HEADER_LEN {
        return None;
    }
    let size = usize::from(u16::from_le_bytes([bytes[0], bytes[1]]));
    let flags = u16::from_le_bytes([bytes[2], bytes[3]]);
    if size != bytes.len() || flags & 0x0FFF != PROTOCOL {
        return None;
    }
    let mut target = [0u8; 8];
    target.copy_from_slice(&bytes[8..16]);
    let h = Header {
        tagged: flags & 0x2000 != 0,
        source: u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]),
        target,
        res_required: bytes[22] & 1 != 0,
        ack_required: bytes[22] & 2 != 0,
        sequence: bytes[23],
        msg_type: u16::from_le_bytes([bytes[32], bytes[33]]),
    };
    Some((h, &bytes[HEADER_LEN..]))
}

/// Hue, saturation, brightness, kelvin (each 0-65535 except kelvin).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Hsbk {
    pub hue: u16,
    pub saturation: u16,
    pub brightness: u16,
    pub kelvin: u16,
}

impl Hsbk {
    fn write(self, out: &mut Vec<u8>) {
        for v in [self.hue, self.saturation, self.brightness, self.kelvin] {
            out.extend_from_slice(&v.to_le_bytes());
        }
    }
}

/// Hue in degrees `[0, 360)`, saturation and value in `[0, 1]`.
pub(crate) fn rgb_to_hsv(c: Rgb) -> (f32, f32, f32) {
    let r = f32::from(c.r) / 255.0;
    let g = f32::from(c.g) / 255.0;
    let b = f32::from(c.b) / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let h = if d <= 0.0 {
        0.0
    } else if (max - r).abs() < f32::EPSILON {
        60.0 * ((g - b) / d).rem_euclid(6.0)
    } else if (max - g).abs() < f32::EPSILON {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    let s = if max <= 0.0 { 0.0 } else { d / max };
    (h.rem_euclid(360.0), s, max)
}

/// RGB to LIFX HSBK: hue and saturation scaled to 16 bits, brightness from the largest
/// channel, kelvin [`KELVIN`].
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub(crate) fn rgb_to_hsbk(c: Rgb) -> Hsbk {
    let (h, s, _) = rgb_to_hsv(c);
    let hue = ((h / 360.0 * 65536.0).round() as u32 % 65536) as u16;
    Hsbk {
        hue,
        saturation: (s * 65535.0).round() as u16,
        brightness: u16::from(c.r.max(c.g).max(c.b)) * 257,
        kelvin: KELVIN,
    }
}

/// `SetPower` (21) payload: level 0 or 65535.
pub(crate) fn set_power_payload(on: bool) -> Vec<u8> {
    (if on { u16::MAX } else { 0 }).to_le_bytes().to_vec()
}

/// `SetColor` (102) payload: reserved byte, HSBK, duration in ms.
pub(crate) fn set_color_payload(c: Hsbk, duration_ms: u32) -> Vec<u8> {
    let mut p = vec![0u8];
    c.write(&mut p);
    p.extend_from_slice(&duration_ms.to_le_bytes());
    p
}

/// `SetExtendedColorZones` (510) payload: up to 82 colours from `zone_index`.
pub(crate) fn set_extended_color_zones_payload(
    zone_index: u16,
    colors: &[Hsbk],
    apply: bool,
) -> Vec<u8> {
    let n = colors.len().min(EXTENDED_ZONES_PER_MESSAGE);
    let mut p = Vec::with_capacity(664);
    p.extend_from_slice(&0u32.to_le_bytes());
    p.push(u8::from(apply));
    p.extend_from_slice(&zone_index.to_le_bytes());
    p.push(u8::try_from(n).unwrap_or(u8::MAX));
    for i in 0..EXTENDED_ZONES_PER_MESSAGE {
        colors.get(i).copied().unwrap_or_default().write(&mut p);
    }
    p
}

/// `Set64` (715) payload: one tile's 64-colour buffer, row-major, `width` cells per row.
pub(crate) fn set64_payload(tile_index: u8, width: u8, colors: &[Hsbk]) -> Vec<u8> {
    let mut p = Vec::with_capacity(522);
    p.extend_from_slice(&[tile_index, 1, 0, 0, 0, width]);
    p.extend_from_slice(&0u32.to_le_bytes());
    for i in 0..64 {
        colors.get(i).copied().unwrap_or_default().write(&mut p);
    }
    p
}

/// The `GetService` discovery broadcast.
pub(crate) fn get_service() -> Vec<u8> {
    encode(&Header::to([0; 8], msg::GET_SERVICE, 0, true), &[])
}

/// Parse a `StateService` reply to discovery.
pub(crate) fn parse_state_service(bytes: &[u8], from: SocketAddr) -> Option<Found> {
    let (h, p) = decode(bytes)?;
    if h.msg_type != msg::STATE_SERVICE || p.first() != Some(&1) || h.target[..6] == [0; 6] {
        return None;
    }
    Some(Found {
        host: from.ip().to_string(),
        mac: hex::encode(&h.target[..6]),
        name: None,
        model: None,
    })
}

pub(crate) fn start_discovery(
    table: Arc<LightTable>,
    notifier: NotifierSlot,
) -> Option<Box<dyn Discovery>> {
    let target = SocketAddr::from((Ipv4Addr::BROADCAST, PORT));
    let parse: ParseReply = Arc::new(parse_state_service);
    udp::start_scanner(
        Vendor::Lifx,
        ScanSetup::to(target),
        get_service(),
        parse,
        table,
        notifier,
    )
}

/// One tile of a matrix device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Tile {
    pub width: u8,
    pub height: u8,
}

/// How a device takes colours.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Layout {
    /// One colour (`SetColor`).
    Bulb,
    /// Extended multizone strip: one LED per zone (`SetExtendedColorZones`).
    Strip { zones: usize },
    /// Matrix chain: one LED per pixel, one zone per tile (`Set64`).
    Matrix { tiles: Vec<Tile> },
}

/// Parse a `StateDeviceChain` payload into its tiles (start index 0 only).
pub(crate) fn parse_device_chain(p: &[u8]) -> Option<Vec<Tile>> {
    const TILE: usize = 55;
    if p.len() < 1 + 16 * TILE + 1 {
        return None;
    }
    let count = usize::from(p[1 + 16 * TILE]).min(16);
    Some(
        (0..count)
            .map(|i| {
                let t = &p[(1 + i * TILE)..=((i + 1) * TILE)];
                Tile {
                    width: t[16],
                    height: t[17],
                }
            })
            .collect(),
    )
}

/// Request timing (shortened in tests).
#[derive(Debug, Clone, Copy)]
pub(crate) struct Timing {
    pub tries: u32,
    pub timeout: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            tries: 3,
            timeout: Duration::from_millis(300),
        }
    }
}

/// One LIFX bulb, strip or matrix chain.
pub(crate) struct LifxDevice {
    info: DeviceInfo,
    host: String,
    addr: SocketAddr,
    socket: UdpSocket,
    target: [u8; 8],
    layout: Layout,
    sequence: u8,
    limiter: RateLimiter,
    last: Option<Vec<Rgb>>,
    pending: bool,
    powered: bool,
}

struct Probe<'a> {
    socket: &'a UdpSocket,
    addr: SocketAddr,
    target: [u8; 8],
    sequence: u8,
}

impl Probe<'_> {
    /// Ask `msg_type` and wait for `want` (or `StateUnhandled`, which gives `None`).
    fn ask(&mut self, msg_type: u16, want: u16, tries: u32, timeout: Duration) -> Option<Vec<u8>> {
        self.sequence = self.sequence.wrapping_add(1);
        let req = encode(&Header::to(self.target, msg_type, self.sequence, true), &[]);
        let got = udp::request(self.socket, self.addr, &req, tries, timeout, |b| {
            let (h, p) = decode(b)?;
            if h.msg_type == want {
                if self.target == [0; 8] {
                    self.target = h.target;
                }
                Some(Some(p.to_vec()))
            } else if h.msg_type == msg::STATE_UNHANDLED {
                Some(None)
            } else {
                None
            }
        });
        got.ok().flatten().flatten()
    }
}

impl LifxDevice {
    /// Open a candidate: ask its version, label and layout on UDP 56700.
    pub(crate) fn open(c: &NetLightCandidate) -> Result<Self> {
        let addr = resolve(Vendor::Lifx, &c.host, PORT)?;
        Self::open_at(c, addr, Timing::default())
    }

    pub(crate) fn open_at(c: &NetLightCandidate, addr: SocketAddr, timing: Timing) -> Result<Self> {
        let socket = udp::bind_for(Vendor::Lifx, addr)?;
        let mut target = [0u8; 8];
        if let Some(mac) = c.mac.as_deref() {
            for (i, chunk) in mac.as_bytes().chunks(2).take(6).enumerate() {
                let s = std::str::from_utf8(chunk).unwrap_or("00");
                target[i] = u8::from_str_radix(s, 16).unwrap_or(0);
            }
        }
        let mut probe = Probe {
            socket: &socket,
            addr,
            target,
            sequence: 0,
        };
        let version = probe
            .ask(
                msg::GET_VERSION,
                msg::STATE_VERSION,
                timing.tries,
                timing.timeout,
            )
            .ok_or_else(|| offline(Vendor::Lifx, &c.host, "no reply to GetVersion"))?;
        let product = version
            .get(4..8)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        let mac = hex::encode(&probe.target[..6]);
        c.record_mac(&mac);
        let label = probe
            .ask(msg::GET_LABEL, msg::STATE_LABEL, 1, timing.timeout)
            .map(|p| {
                let end = p.iter().position(|&b| b == 0).unwrap_or(p.len()).min(32);
                String::from_utf8_lossy(&p[..end]).trim().to_owned()
            });
        let layout = Self::probe_layout(&mut probe, timing.timeout);
        let target = probe.target;
        let sequence = probe.sequence;

        let zones = match &layout {
            Layout::Bulb => vec![Zone::single("Light")?],
            Layout::Strip { zones } => vec![Zone::linear("Strip", *zones, None)?],
            Layout::Matrix { tiles } => tiles
                .iter()
                .enumerate()
                .map(|(i, t)| {
                    let (w, h) = (usize::from(t.width), usize::from(t.height));
                    Zone::matrix(
                        format!("Tile {}", i + 1),
                        w,
                        h,
                        (0..w * h).map(Some).collect(),
                        (0..w * h).map(|n| format!("Pixel {}", n + 1)).collect(),
                    )
                })
                .collect::<Result<Vec<_>>>()?,
        };
        let mut caps = Caps::default();
        caps.direct = true;
        caps.per_led = true;
        caps.output_format = OutputFormat::Rgb;
        let model = product.map(|p| format!("product {p}"));
        let info = DeviceInfo::new(
            c.id.clone(),
            DeviceKind::Light,
            "LIFX",
            pick_name(c, label.as_deref(), "LIFX light"),
            c.host.clone(),
        )
        .with_serial(Some(mac))
        .with_zones(zones)
        .with_caps(caps)
        .with_min_frame_interval(MIN_FRAME_INTERVAL)
        .with_keepalive_interval(Some(KEEPALIVE))
        .with_model(model);
        info.validate()?;
        tracing::info!(
            device_id = %info.id,
            bus = BUS,
            driver = DRIVER,
            host = %c.host,
            %addr,
            layout = ?layout,
            "opened LIFX light"
        );
        Ok(Self {
            info,
            host: c.host.clone(),
            addr,
            socket,
            target,
            layout,
            sequence,
            limiter: RateLimiter::new(20, Duration::from_secs(1)),
            last: None,
            pending: false,
            powered: false,
        })
    }

    fn probe_layout(probe: &mut Probe<'_>, timeout: Duration) -> Layout {
        if let Some(tiles) = probe
            .ask(msg::GET_DEVICE_CHAIN, msg::STATE_DEVICE_CHAIN, 1, timeout)
            .and_then(|p| parse_device_chain(&p))
        {
            let usable = !tiles.is_empty()
                && tiles.iter().all(|t| {
                    t.width > 0
                        && t.height > 0
                        && usize::from(t.width) * usize::from(t.height) <= 64
                });
            if usable {
                return Layout::Matrix { tiles };
            }
        }
        if let Some(p) = probe.ask(
            msg::GET_EXTENDED_COLOR_ZONES,
            msg::STATE_EXTENDED_COLOR_ZONES,
            1,
            timeout,
        ) && p.len() >= 2
        {
            let zones = usize::from(u16::from_le_bytes([p[0], p[1]]));
            if zones > 1 {
                return Layout::Strip { zones };
            }
        }
        Layout::Bulb
    }

    /// The layout found at open.
    #[cfg(test)]
    pub(crate) fn layout(&self) -> &Layout {
        &self.layout
    }

    fn message(&mut self, msg_type: u16, payload: &[u8]) -> Vec<u8> {
        self.sequence = self.sequence.wrapping_add(1);
        encode(
            &Header::to(self.target, msg_type, self.sequence, false),
            payload,
        )
    }

    /// The messages that show `colors`.
    fn messages_for(&mut self, colors: &[Rgb]) -> Vec<Vec<u8>> {
        let hsbk: Vec<Hsbk> = colors.iter().copied().map(rgb_to_hsbk).collect();
        let mut out = Vec::new();
        if !self.powered {
            out.push(self.message(msg::SET_POWER, &set_power_payload(true)));
        }
        match self.layout.clone() {
            Layout::Bulb => {
                let p = set_color_payload(hsbk[0], 0);
                out.push(self.message(msg::SET_COLOR, &p));
            }
            Layout::Strip { .. } => {
                let chunks: Vec<&[Hsbk]> = hsbk.chunks(EXTENDED_ZONES_PER_MESSAGE).collect();
                let n = chunks.len();
                for (i, chunk) in chunks.into_iter().enumerate() {
                    let index = u16::try_from(i * EXTENDED_ZONES_PER_MESSAGE).unwrap_or(u16::MAX);
                    let p = set_extended_color_zones_payload(index, chunk, i + 1 == n);
                    out.push(self.message(msg::SET_EXTENDED_COLOR_ZONES, &p));
                }
            }
            Layout::Matrix { tiles } => {
                let mut at = 0;
                for (i, t) in tiles.iter().enumerate() {
                    let n = usize::from(t.width) * usize::from(t.height);
                    let p = set64_payload(
                        u8::try_from(i).unwrap_or(u8::MAX),
                        t.width,
                        &hsbk[at..at + n],
                    );
                    at += n;
                    out.push(self.message(msg::SET_64, &p));
                }
            }
        }
        out
    }

    fn apply(&mut self, colors: &[Rgb], now: Instant) -> Result<()> {
        if self.last.as_deref() == Some(colors) && !self.pending {
            return Ok(());
        }
        let count = usize::from(!self.powered)
            + match &self.layout {
                Layout::Bulb => 1,
                Layout::Strip { zones } => zones.div_ceil(EXTENDED_ZONES_PER_MESSAGE),
                Layout::Matrix { tiles } => tiles.len(),
            };
        if !self.limiter.try_take(count, now) {
            self.pending = true;
            return Ok(());
        }
        for m in self.messages_for(colors) {
            self.socket
                .send_to(&m, self.addr)
                .map_err(|e| offline(Vendor::Lifx, &self.host, e))?;
        }
        self.powered = true;
        self.last = Some(colors.to_vec());
        self.pending = false;
        Ok(())
    }
}

impl Device for LifxDevice {
    fn info(&self) -> &DeviceInfo {
        &self.info
    }

    fn set_mode(&mut self, _index: usize, _settings: &ModeSettings) -> Result<()> {
        Err(Error::unsupported(format!(
            "LIFX device '{}' only supports direct colour",
            self.info.id
        )))
    }

    fn write_frame(&mut self, frame: Frame<'_>) -> Result<()> {
        check_frame_len(&self.info, &frame)?;
        let Frame::Rgb(colors) = frame else {
            return Err(Error::invalid_params("LIFX lights take RGB frames"));
        };
        self.apply(colors, Instant::now())
    }

    fn close(&mut self) -> Result<()> {
        Ok(())
    }
}

#[cfg(test)]
impl LifxDevice {
    pub(crate) fn apply_at(&mut self, colors: &[Rgb], now: Instant) -> Result<()> {
        self.apply(colors, now)
    }
}
