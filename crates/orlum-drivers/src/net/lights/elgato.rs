// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Elgato lights (Key Light family and Light Strip) over their HTTP API on port 9123.
//!
//! Protocol notes: `docs/protocols/elgato.md`. Only `PUT /elgato/lights` is written; the
//! settings and accessory-info PUTs, which persist in the light, are never sent.

use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use mdns_sd::ResolvedService;
use orlum_core::{
    Caps, DeviceInfo, DeviceKind, Error, ModeSettings, OutputFormat, Result, Rgb, Zone, parse_color,
};
use serde_json::{Value, json};

use super::http::JsonHttp;
use super::{BUS, Found, NetLightCandidate, RateLimiter, Vendor, pick_name, ten_per_second};
use crate::net::http::normalize_mac;
use crate::net::mdns::host_of;
use crate::{Device, Frame, check_frame_len};

const DRIVER: &str = "elgato";
/// HTTP port of the lights API.
pub(crate) const PORT: u16 = 9123;
/// mDNS service of Elgato lights.
pub(crate) const MDNS_SERVICE: &str = "_elg._tcp.local.";
/// Colour temperature range of the Key Light family, in mireds (about 7000 K to 2900 K).
pub(crate) const MIRED_RANGE: std::ops::RangeInclusive<u16> = 143..=344;
/// `hardwareBoardType` of the Light Strip.
pub(crate) const BOARD_LIGHT_STRIP: i64 = 70;
/// Minimum interval between frames (at most ten requests per second).
pub(crate) const MIN_FRAME_INTERVAL: Duration = Duration::from_millis(100);
/// Re-apply interval, so a frame held back by the rate limit is sent later.
pub(crate) const KEEPALIVE: Duration = Duration::from_secs(1);

/// Which light API a device speaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Family {
    /// White light: brightness and colour temperature.
    KeyLight,
    /// Colour light: hue, saturation and brightness.
    LightStrip,
}

/// A discovered `_elg._tcp` service, or `None` for MK.2 units (mutual-TLS API, not usable).
pub(crate) fn from_mdns(r: &ResolvedService) -> Option<Found> {
    if r.get_property("tls").is_some() {
        tracing::info!(
            bus = BUS,
            driver = DRIVER,
            service = %r.get_fullname(),
            "skipping Elgato light that needs the TLS API (not supported)"
        );
        return None;
    }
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

/// Tell the family from `/elgato/accessory-info` and, as a fallback, the light state.
pub(crate) fn family(accessory: &Value, lights: &Value) -> Family {
    let product = accessory["productName"]
        .as_str()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let board = accessory["hardwareBoardType"].as_i64();
    let has_hue = lights["lights"][0].get("hue").is_some();
    if board == Some(BOARD_LIGHT_STRIP) || product.contains("strip") || has_hue {
        Family::LightStrip
    } else {
        Family::KeyLight
    }
}

/// Brightness percent (1-100) from the colour's value.
fn brightness_of(c: Rgb) -> u8 {
    let v = u32::from(c.r.max(c.g).max(c.b));
    ((v * 100 + 127) / 255).clamp(1, 100) as u8
}

/// `(mired, normalized colour)` for every mired in [`MIRED_RANGE`].
fn mired_table() -> &'static [(u16, [f32; 3])] {
    static TABLE: OnceLock<Vec<(u16, [f32; 3])>> = OnceLock::new();
    TABLE.get_or_init(|| {
        MIRED_RANGE
            .filter_map(|m| {
                let kelvin = (1_000_000 + u32::from(m) / 2) / u32::from(m);
                let c = parse_color(&format!("{kelvin}k")).ok()?;
                Some((m, normalized(c)?))
            })
            .collect()
    })
}

fn normalized(c: Rgb) -> Option<[f32; 3]> {
    let max = f32::from(c.r.max(c.g).max(c.b));
    (max > 0.0).then(|| {
        [
            f32::from(c.r) / max,
            f32::from(c.g) / max,
            f32::from(c.b) / max,
        ]
    })
}

/// The mired value in [`MIRED_RANGE`] whose white is nearest to the hue of `c`.
pub(crate) fn nearest_mired(c: Rgb) -> u16 {
    let Some(n) = normalized(c) else {
        return *MIRED_RANGE.start();
    };
    mired_table()
        .iter()
        .min_by(|a, b| {
            let d = |t: &[f32; 3]| (0..3).map(|i| (t[i] - n[i]).powi(2)).sum::<f32>();
            d(&a.1).total_cmp(&d(&b.1))
        })
        .map_or(*MIRED_RANGE.start(), |(m, _)| *m)
}

/// `(hue 0-360, saturation 0-100, brightness 0-100)` of `c`.
pub(crate) fn hsb(c: Rgb) -> (u16, u8, u8) {
    let (r, g, b) = (f32::from(c.r), f32::from(c.g), f32::from(c.b));
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    let hue = if delta == 0.0 {
        0.0
    } else if max == r {
        60.0 * ((g - b) / delta).rem_euclid(6.0)
    } else if max == g {
        60.0 * ((b - r) / delta + 2.0)
    } else {
        60.0 * ((r - g) / delta + 4.0)
    };
    let sat = if max == 0.0 { 0.0 } else { delta / max * 100.0 };
    let hue = (hue.round() as u16) % 360;
    (hue, sat.round() as u8, brightness_of(c))
}

/// The `PUT /elgato/lights` body for `c`, repeated for each of `count` lights.
pub(crate) fn lights_body(family: Family, c: Rgb, count: usize) -> Value {
    let light = if c == Rgb::BLACK {
        json!({"on": 0})
    } else {
        match family {
            Family::KeyLight => json!({
                "on": 1,
                "brightness": brightness_of(c),
                "temperature": nearest_mired(c),
            }),
            Family::LightStrip => {
                let (h, s, b) = hsb(c);
                json!({"on": 1, "hue": h, "saturation": s, "brightness": b})
            }
        }
    };
    let count = count.max(1);
    json!({"numberOfLights": count, "lights": vec![light; count]})
}

/// One Elgato light.
pub(crate) struct ElgatoDevice {
    info: DeviceInfo,
    host: String,
    http: Arc<dyn JsonHttp>,
    family: Family,
    count: usize,
    limiter: RateLimiter,
    last: Option<Value>,
    pending: bool,
}

impl ElgatoDevice {
    /// Read the accessory info and the light state, and describe the device.
    pub(crate) fn open(c: &NetLightCandidate, http: Arc<dyn JsonHttp>) -> Result<Self> {
        let accessory = http.get(Vendor::Elgato, &c.host, PORT, "/elgato/accessory-info")?;
        let lights = http.get(Vendor::Elgato, &c.host, PORT, "/elgato/lights")?;
        let family = family(&accessory, &lights);
        let count = lights["numberOfLights"]
            .as_u64()
            .map_or(1, |n| n.clamp(1, 16) as usize);
        let str_of = |k: &str| {
            accessory[k]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        };
        let mac = str_of("macAddress").and_then(|m| normalize_mac(&m));
        if let Some(mac) = &mac {
            c.record_mac(mac);
        }
        let product = str_of("productName").or_else(|| c.model.clone());
        let own = str_of("displayName").or_else(|| product.clone());
        let mut caps = Caps::default();
        caps.direct = true;
        caps.per_led = true;
        caps.output_format = OutputFormat::Rgb;
        let info = DeviceInfo::new(
            c.id.clone(),
            DeviceKind::Light,
            "Elgato",
            pick_name(c, own.as_deref(), "Elgato light"),
            c.host.clone(),
        )
        .with_serial(str_of("serialNumber").or(mac).or_else(|| c.mac.clone()))
        .with_zones(vec![Zone::single("Light")?])
        .with_caps(caps)
        .with_min_frame_interval(MIN_FRAME_INTERVAL)
        .with_keepalive_interval(Some(KEEPALIVE))
        .with_model(product)
        .with_firmware_version(str_of("firmwareVersion"));
        info.validate()?;
        tracing::info!(
            device_id = %info.id,
            bus = BUS,
            driver = DRIVER,
            host = %c.host,
            family = ?family,
            "opened Elgato light"
        );
        Ok(Self {
            info,
            host: c.host.clone(),
            http,
            family,
            count,
            limiter: ten_per_second(),
            last: None,
            pending: false,
        })
    }

    /// The device's light API family.
    #[cfg(test)]
    pub(crate) fn family(&self) -> Family {
        self.family
    }

    fn apply(&mut self, c: Rgb, now: Instant) -> Result<()> {
        let body = lights_body(self.family, c, self.count);
        if self.last.as_ref() == Some(&body) && !self.pending {
            return Ok(());
        }
        if !self.limiter.try_take(1, now) {
            self.pending = true;
            return Ok(());
        }
        self.http
            .put(Vendor::Elgato, &self.host, PORT, "/elgato/lights", &body)?;
        self.last = Some(body);
        self.pending = false;
        Ok(())
    }
}

impl Device for ElgatoDevice {
    fn info(&self) -> &DeviceInfo {
        &self.info
    }

    fn set_mode(&mut self, _index: usize, _settings: &ModeSettings) -> Result<()> {
        Err(Error::unsupported(format!(
            "Elgato device '{}' only supports direct colour",
            self.info.id
        )))
    }

    fn write_frame(&mut self, frame: Frame<'_>) -> Result<()> {
        check_frame_len(&self.info, &frame)?;
        let Frame::Rgb(colors) = frame else {
            return Err(Error::invalid_params("Elgato lights take RGB frames"));
        };
        self.apply(colors[0], Instant::now())
    }

    fn close(&mut self) -> Result<()> {
        // Nothing to release: the light keeps its last state.
        Ok(())
    }
}

#[cfg(test)]
impl ElgatoDevice {
    pub(crate) fn apply_at(&mut self, c: Rgb, now: Instant) -> Result<()> {
        self.apply(c, now)
    }
}
