// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! Hue devices: an entertainment area streamed over the Entertainment API v2, and a single
//! light driven over CLIP v2 REST.

use std::fmt;
use std::net::{SocketAddr, UdpSocket};
use std::sync::Arc;
use std::time::Duration;

use lightsmith_core::{
    Caps, DeviceInfo, DeviceKind, Error, LedPos, ModeSettings, OutputFormat, Result, Rgb, Zone,
};
use serde_json::{Value, json};

use super::clip::{Clip, REPAIR_HINT};
use super::dtls::DtlsClient;
use super::keystore::client_key_bytes;
use super::model::{Area, Light};
use super::stream::encode_v2_all;
use super::{BridgeHandle, DRIVER};
use crate::net::lights::BUS;
use crate::{Device, Frame, check_frame_len};

/// Vendor name of Hue devices.
pub const VENDOR: &str = "Philips Hue";
/// Shortest interval between streamed frames (50 Hz; the bridge forwards 25 Hz to Zigbee).
pub const AREA_FRAME_INTERVAL: Duration = Duration::from_millis(20);
/// The last frame is repeated this often while nothing changes: lost datagrams are repaired
/// quickly and the bridge does not end the stream for lack of data (it does after ~10 s).
pub const AREA_KEEPALIVE: Duration = Duration::from_millis(100);
/// Shortest interval between REST writes to one light.
pub const LIGHT_FRAME_INTERVAL: Duration = Duration::from_secs(1);

fn with_repair_hint(e: Error) -> Error {
    if e.reason() == Some("access_denied") && e.hint().is_none() {
        e.with_hint(REPAIR_HINT)
    } else {
        e
    }
}

/// One entertainment configuration: one LED per channel.
pub(crate) struct AreaDevice {
    info: DeviceInfo,
    bridge: Arc<BridgeHandle>,
    area: Area,
    clip: Clip,
    stream: Option<DtlsClient>,
    started: bool,
    seq: u8,
    buf: Vec<(u8, Rgb)>,
}

impl fmt::Debug for AreaDevice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AreaDevice")
            .field("id", &self.info.id)
            .field("bridge", &self.bridge)
            .field("area", &self.area.id)
            .field("clip", &self.clip)
            .field("stream", &self.stream)
            .field("started", &self.started)
            .finish_non_exhaustive()
    }
}

/// LED positions of the channels: a top view of the area, x left to right, y front (top) to
/// back (bottom), shifted to start at 0.
pub(crate) fn area_zone(area: &Area) -> Result<Zone> {
    Zone::linear_at(
        "Channels",
        area.channels
            .iter()
            .map(|c| {
                (
                    c.name.clone(),
                    LedPos {
                        x: c.x + 1.0,
                        y: 1.0 - c.y,
                    },
                )
            })
            .collect(),
    )
}

fn caps() -> Caps {
    let mut caps = Caps::default();
    caps.direct = true;
    caps.per_led = true;
    caps.output_format = OutputFormat::Rgb;
    caps
}

impl AreaDevice {
    pub(crate) fn open(
        id: lightsmith_core::DeviceId,
        bridge: Arc<BridgeHandle>,
        area: &Area,
    ) -> Result<Self> {
        if bridge.client_key.is_none() {
            return Err(Error::unsupported(
                "the Hue bridge was paired without a client key; streaming is not available",
            )
            .with_reason("unsupported")
            .with_hint(REPAIR_HINT));
        }
        let info = DeviceInfo {
            id,
            kind: DeviceKind::Light,
            vendor: VENDOR.to_owned(),
            name: area.name.clone(),
            location: bridge.host.clone(),
            serial: None,
            zones: vec![area_zone(area)?],
            modes: Vec::new(),
            caps: caps(),
            min_frame_interval: AREA_FRAME_INTERVAL,
            keepalive_interval: Some(AREA_KEEPALIVE),
            model: None,
            firmware_version: None,
            properties: Vec::new(),
        };
        info.validate()?;
        let clip = bridge.clip();
        tracing::info!(
            device_id = %info.id,
            bus = BUS,
            driver = DRIVER,
            bridge_id = %bridge.bridge_id,
            channels = area.channels.len(),
            "opened Hue entertainment area"
        );
        Ok(Self {
            info,
            clip,
            area: area.clone(),
            bridge,
            stream: None,
            started: false,
            seq: 0,
            buf: Vec::new(),
        })
    }

    fn put_action(&self, action: &str) -> Result<()> {
        self.clip
            .put_resource(
                "entertainment_configuration",
                &self.area.id,
                &json!({"action": action}),
            )
            .map_err(with_repair_hint)
    }

    /// Start the area over REST and complete the DTLS handshake.
    fn ensure_stream(&mut self) -> Result<()> {
        if self.stream.is_some() {
            return Ok(());
        }
        let Some(client_key) = self.bridge.client_key.as_ref() else {
            return Err(Error::unsupported("no Hue client key"));
        };
        let psk = client_key_bytes(client_key)?;
        self.put_action("start")?;
        self.started = true;
        let addr = SocketAddr::new(self.bridge.ip, self.bridge.opts.stream_port);
        let bind = if addr.is_ipv6() {
            "[::]:0"
        } else {
            "0.0.0.0:0"
        };
        let socket = UdpSocket::bind(bind)
            .and_then(|s| s.connect(addr).map(|()| s))
            .map_err(|e| {
                Error::device_io(format!(
                    "cannot open a UDP socket to the Hue bridge at {}: {e}",
                    self.bridge.ip
                ))
                .with_reason("offline")
            })?;
        match DtlsClient::connect(
            socket,
            self.bridge.app_key.expose().as_bytes(),
            &psk,
            &self.bridge.opts.dtls,
        ) {
            Ok(c) => {
                tracing::info!(
                    device_id = %self.info.id,
                    bus = BUS,
                    driver = DRIVER,
                    "Hue entertainment stream connected"
                );
                self.stream = Some(c);
                Ok(())
            }
            Err(e) => {
                let _ = self.stop();
                Err(with_repair_hint(e))
            }
        }
    }

    fn stop(&mut self) -> Result<()> {
        if let Some(mut s) = self.stream.take() {
            let _ = s.close();
        }
        if self.started {
            self.started = false;
            self.put_action("stop")?;
            tracing::info!(
                device_id = %self.info.id,
                bus = BUS,
                driver = DRIVER,
                "Hue entertainment stream stopped"
            );
        }
        Ok(())
    }
}

impl Device for AreaDevice {
    fn info(&self) -> &DeviceInfo {
        &self.info
    }

    fn set_mode(&mut self, _index: usize, _settings: &ModeSettings) -> Result<()> {
        Err(Error::unsupported(format!(
            "Hue entertainment area '{}' only takes direct frames",
            self.info.id
        )))
    }

    fn write_frame(&mut self, frame: Frame<'_>) -> Result<()> {
        check_frame_len(&self.info, &frame)?;
        let Frame::Rgb(colors) = frame else {
            return Err(Error::invalid_params("Hue areas take RGB frames"));
        };
        self.ensure_stream()?;
        self.buf.clear();
        self.buf.extend(
            self.area
                .channels
                .iter()
                .map(|c| c.id)
                .zip(colors.iter().copied()),
        );
        let messages = encode_v2_all(&self.area.id, self.seq, &self.buf)?;
        self.seq = self.seq.wrapping_add(1);
        let Some(stream) = self.stream.as_mut() else {
            return Err(Error::internal("Hue stream vanished"));
        };
        let sent = stream
            .poll()
            .and_then(|()| messages.iter().try_for_each(|m| stream.send(m)));
        if let Err(e) = sent {
            // The bridge ended the stream (another app, timeout, bridge restart). `close`
            // still sends `stop`; reopening starts the stream again.
            self.stream = None;
            return Err(e);
        }
        Ok(())
    }

    fn close(&mut self) -> Result<()> {
        self.stop()
    }
}

/// CIE 1931 xy of an sRGB colour (D65), for CLIP `color.xy`.
pub fn rgb_to_xy(c: Rgb) -> (f64, f64) {
    fn lin(v: u8) -> f64 {
        let v = f64::from(v) / 255.0;
        if v <= 0.040_45 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    }
    let (r, g, b) = (lin(c.r), lin(c.g), lin(c.b));
    let x = 0.4124 * r + 0.3576 * g + 0.1805 * b;
    let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    let z = 0.0193 * r + 0.1192 * g + 0.9505 * b;
    let sum = x + y + z;
    if sum <= 0.0 {
        // D65 white point.
        return (0.3127, 0.3290);
    }
    let round = |v: f64| (v * 10_000.0).round() / 10_000.0;
    (round(x / sum), round(y / sum))
}

/// The CLIP v2 light update for one colour.
pub fn light_body(light: &Light, c: Rgb) -> Value {
    let max = c.r.max(c.g).max(c.b);
    if max == 0 {
        return json!({"on": {"on": false}});
    }
    let brightness = ((f64::from(max) / 255.0) * 100.0).clamp(1.0, 100.0);
    let brightness = (brightness * 10.0).round() / 10.0;
    let mut body = json!({"on": {"on": true}});
    if light.dimming {
        body["dimming"] = json!({"brightness": brightness});
    }
    if light.color {
        let (x, y) = rgb_to_xy(c);
        body["color"] = json!({"xy": {"x": x, "y": y}});
    }
    body
}

/// One light over REST (lights in no entertainment configuration).
pub(crate) struct LightDevice {
    info: DeviceInfo,
    light: Light,
    clip: Clip,
    last: Option<Value>,
}

impl fmt::Debug for LightDevice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LightDevice")
            .field("id", &self.info.id)
            .field("light", &self.light.id)
            .field("clip", &self.clip)
            .finish_non_exhaustive()
    }
}

impl LightDevice {
    pub(crate) fn open(
        id: lightsmith_core::DeviceId,
        bridge: &BridgeHandle,
        light: &Light,
    ) -> Result<Self> {
        let info = DeviceInfo {
            id,
            kind: DeviceKind::Light,
            vendor: VENDOR.to_owned(),
            name: if light.name.is_empty() {
                "Hue light".to_owned()
            } else {
                light.name.clone()
            },
            location: bridge.host.clone(),
            serial: None,
            zones: vec![Zone::single("Light")?],
            modes: Vec::new(),
            caps: caps(),
            min_frame_interval: LIGHT_FRAME_INTERVAL,
            keepalive_interval: None,
            model: None,
            firmware_version: None,
            properties: Vec::new(),
        };
        info.validate()?;
        tracing::info!(
            device_id = %info.id,
            bus = BUS,
            driver = DRIVER,
            bridge_id = %bridge.bridge_id,
            "opened Hue light"
        );
        Ok(Self {
            info,
            light: light.clone(),
            clip: bridge.clip(),
            last: None,
        })
    }
}

impl Device for LightDevice {
    fn info(&self) -> &DeviceInfo {
        &self.info
    }

    fn set_mode(&mut self, _index: usize, _settings: &ModeSettings) -> Result<()> {
        Err(Error::unsupported(format!(
            "Hue light '{}' only takes direct frames",
            self.info.id
        )))
    }

    fn write_frame(&mut self, frame: Frame<'_>) -> Result<()> {
        check_frame_len(&self.info, &frame)?;
        let Frame::Rgb(colors) = frame else {
            return Err(Error::invalid_params("Hue lights take RGB frames"));
        };
        let body = light_body(&self.light, colors[0]);
        if self.last.as_ref() == Some(&body) {
            return Ok(());
        }
        self.clip
            .put_resource("light", &self.light.id, &body)
            .map_err(with_repair_hint)?;
        self.last = Some(body);
        Ok(())
    }

    fn close(&mut self) -> Result<()> {
        Ok(())
    }
}
