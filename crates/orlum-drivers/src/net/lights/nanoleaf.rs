// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Nanoleaf panels over the OpenAPI (HTTP port 16021) and external control v2 (UDP 60222).
//!
//! Protocol notes: `docs/protocols/nanoleaf.md`. A user-supplied token is required;
//! Orlum does not pair by itself.

use std::net::{SocketAddr, UdpSocket};
use std::sync::Arc;
use std::time::Duration;

use mdns_sd::ResolvedService;
use orlum_core::{
    Caps, DeviceInfo, DeviceKind, Error, LedPos, ModeSettings, OutputFormat, Result, Rgb, Zone,
};
use serde_json::{Value, json};

use super::http::JsonHttp;
use super::{BUS, Found, NetLightCandidate, Vendor, offline, pick_name, resolve};
use crate::net::http::normalize_mac;
use crate::net::mdns::host_of;
use crate::{Device, Frame, check_frame_len};

const DRIVER: &str = "nanoleaf";
/// HTTP port of the OpenAPI.
pub(crate) const PORT: u16 = 16021;
/// UDP port of external control streaming.
pub(crate) const STREAM_PORT: u16 = 60222;
/// mDNS service of Nanoleaf controllers.
pub(crate) const MDNS_SERVICE: &str = "_nanoleafapi._tcp.local.";
/// Minimum interval between frames (20 fps).
pub(crate) const MIN_FRAME_INTERVAL: Duration = Duration::from_millis(50);
/// Transition time sent with each panel colour, in 100 ms units.
pub(crate) const TRANSITION: u16 = 0;
/// Shape types without a light: Rhythm module, Shapes controller, Lines connector,
/// controller cap, power connector.
pub(crate) const NON_LIGHT_SHAPES: &[u64] = &[1, 12, 16, 19, 20];

/// Reason and hint of a Nanoleaf device without a token.
pub(crate) fn missing_token(host: &str) -> Error {
    Error::permission_denied(format!("no token configured for the Nanoleaf at {host}"))
        .with_reason(orlum_core::reason::ACCESS_DENIED)
        .with_hint(format!(
            "Nanoleaf needs a token. Hold the controller's power button for 5 to 7 seconds until \
             the lights flash, then within 30 seconds send `POST http://{host}:16021/api/v1/new`; \
             the reply holds `auth_token`. Put it in config.toml as `token = \"...\"` in the \
             [[nanoleaf.device]] entry with host = \"{host}\" and restart Orlum. Orlum \
             does not pair by itself."
        ))
}

/// A discovered `_nanoleafapi._tcp` service.
pub(crate) fn from_mdns(r: &ResolvedService) -> Option<Found> {
    let mac = normalize_mac(r.get_property_val_str("id")?)?;
    let model = r
        .get_property_val_str("md")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    Some(Found {
        host: host_of(r, PORT)?,
        mac,
        name: None,
        model,
    })
}

/// One light panel from the layout.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Panel {
    pub id: u16,
    pub x: f32,
    pub y: f32,
    pub shape: u64,
}

/// The light panels of a `panelLayout/layout` document, in layout order.
pub(crate) fn parse_layout(layout: &Value) -> Result<Vec<Panel>> {
    let data = layout["positionData"]
        .as_array()
        .ok_or_else(|| Error::device_io("Nanoleaf layout has no positionData"))?;
    let mut out = Vec::new();
    for p in data {
        let shape = p["shapeType"].as_u64().unwrap_or(0);
        if NON_LIGHT_SHAPES.contains(&shape) {
            continue;
        }
        let Some(id) = p["panelId"].as_u64().and_then(|v| u16::try_from(v).ok()) else {
            continue;
        };
        if out.iter().any(|q: &Panel| q.id == id) {
            continue;
        }
        out.push(Panel {
            id,
            x: p["x"].as_f64().unwrap_or(0.0) as f32,
            y: p["y"].as_f64().unwrap_or(0.0) as f32,
            shape,
        });
    }
    Ok(out)
}

/// One zone with an LED per panel. Layout y grows upwards; LED positions grow downwards.
pub(crate) fn panels_zone(panels: &[Panel]) -> Result<Zone> {
    let top = panels.iter().map(|p| p.y).fold(f32::MIN, f32::max);
    Zone::linear_at(
        "Panels",
        panels
            .iter()
            .map(|p| {
                (
                    format!("Panel {}", p.id),
                    LedPos {
                        x: p.x,
                        y: top - p.y,
                    },
                )
            })
            .collect(),
    )
}

/// External control v2 frame: u16 BE panel count, then per panel u16 BE id, r, g, b, w,
/// u16 BE transition time.
pub(crate) fn encode_v2(panels: &[(u16, Rgb)], transition: u16) -> Vec<u8> {
    let mut out = Vec::with_capacity(2 + panels.len() * 8);
    out.extend_from_slice(&(panels.len() as u16).to_be_bytes());
    for (id, c) in panels {
        out.extend_from_slice(&id.to_be_bytes());
        out.extend_from_slice(&[c.r, c.g, c.b, 0]);
        out.extend_from_slice(&transition.to_be_bytes());
    }
    out
}

/// The body that switches the controller to external control v2.
pub(crate) fn ext_control_body() -> Value {
    json!({"write": {"command": "display", "animType": "extControl", "extControlVersion": "v2"}})
}

/// One Nanoleaf controller with its panels.
pub(crate) struct NanoleafDevice {
    info: DeviceInfo,
    host: String,
    token: String,
    http: Arc<dyn JsonHttp>,
    socket: UdpSocket,
    addr: SocketAddr,
    panel_ids: Vec<u16>,
    ext_control: bool,
    buf: Vec<(u16, Rgb)>,
}

impl NanoleafDevice {
    /// Open with the token from config. Without a token nothing is sent.
    pub(crate) fn open(c: &NetLightCandidate, http: Arc<dyn JsonHttp>) -> Result<Self> {
        Self::open_with(c, http, None)
    }

    /// Open with an explicit stream address (tests use a loopback socket).
    pub(crate) fn open_with(
        c: &NetLightCandidate,
        http: Arc<dyn JsonHttp>,
        stream_addr: Option<SocketAddr>,
    ) -> Result<Self> {
        let Some(token) = c.token.clone() else {
            return Err(missing_token(crate::net::wled::strip_host_port(&c.host)));
        };
        let base = format!("/api/v1/{token}");
        let add_hint = |e: Error| {
            if e.reason() == Some(orlum_core::reason::ACCESS_DENIED) {
                e.with_hint(
                    "The Nanoleaf refused the configured token. Pair again (hold the power \
                     button 5 to 7 seconds, then POST /api/v1/new) and update `token` in \
                     config.toml.",
                )
            } else {
                e
            }
        };
        let about = http
            .get(Vendor::Nanoleaf, &c.host, PORT, &format!("{base}/"))
            .map_err(add_hint)?;
        let layout = http
            .get(
                Vendor::Nanoleaf,
                &c.host,
                PORT,
                &format!("{base}/panelLayout/layout"),
            )
            .map_err(add_hint)?;
        let panels = parse_layout(&layout)?;
        if panels.is_empty() {
            return Err(Error::device_io(format!(
                "the Nanoleaf at {} reports no light panels",
                c.host
            )));
        }
        let addr = match stream_addr {
            Some(a) => a,
            None => resolve(Vendor::Nanoleaf, &c.host, STREAM_PORT)?,
        };
        let bind = if addr.is_ipv6() {
            "[::]:0"
        } else {
            "0.0.0.0:0"
        };
        let socket = UdpSocket::bind(bind).map_err(|e| {
            Error::device_io(format!(
                "failed to bind a UDP socket for the Nanoleaf at {}",
                c.host
            ))
            .with_source(e)
        })?;
        let str_of = |k: &str| {
            about[k]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        };
        let mut caps = Caps::default();
        caps.direct = true;
        caps.per_led = true;
        caps.output_format = OutputFormat::Rgb;
        let info = DeviceInfo::new(
            c.id.clone(),
            DeviceKind::Light,
            "Nanoleaf",
            pick_name(c, str_of("name").as_deref(), "Nanoleaf"),
            c.host.clone(),
        )
        .with_serial(str_of("serialNo").or_else(|| c.mac.clone()))
        .with_zones(vec![panels_zone(&panels)?])
        .with_caps(caps)
        .with_min_frame_interval(MIN_FRAME_INTERVAL)
        .with_model(str_of("model").or_else(|| c.model.clone()))
        .with_firmware_version(str_of("firmwareVersion"));
        info.validate()?;
        tracing::info!(
            device_id = %info.id,
            bus = BUS,
            driver = DRIVER,
            host = %c.host,
            panels = panels.len(),
            "opened Nanoleaf"
        );
        Ok(Self {
            info,
            host: c.host.clone(),
            token,
            http,
            socket,
            addr,
            panel_ids: panels.iter().map(|p| p.id).collect(),
            ext_control: false,
            buf: Vec::new(),
        })
    }
}

impl Device for NanoleafDevice {
    fn info(&self) -> &DeviceInfo {
        &self.info
    }

    fn set_mode(&mut self, _index: usize, _settings: &ModeSettings) -> Result<()> {
        Err(Error::unsupported(format!(
            "Nanoleaf device '{}' only supports direct streaming",
            self.info.id
        )))
    }

    fn write_frame(&mut self, frame: Frame<'_>) -> Result<()> {
        check_frame_len(&self.info, &frame)?;
        let Frame::Rgb(colors) = frame else {
            return Err(Error::invalid_params("Nanoleaf panels take RGB frames"));
        };
        if !self.ext_control {
            self.http.put(
                Vendor::Nanoleaf,
                &self.host,
                PORT,
                &format!("/api/v1/{}/effects", self.token),
                &ext_control_body(),
            )?;
            self.ext_control = true;
        }
        self.buf.clear();
        self.buf
            .extend(self.panel_ids.iter().copied().zip(colors.iter().copied()));
        let packet = encode_v2(&self.buf, TRANSITION);
        self.socket
            .send_to(&packet, self.addr)
            .map_err(|e| offline(Vendor::Nanoleaf, &self.host, e))?;
        Ok(())
    }

    fn close(&mut self) -> Result<()> {
        // External control ends when the controller gets another command; nothing is sent
        // and nothing persistent was changed.
        Ok(())
    }
}
