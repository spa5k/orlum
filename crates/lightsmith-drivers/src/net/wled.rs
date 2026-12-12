// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (c) 2026 Lightsmith contributors
//! WLED `Device` implementation, zone introspection, and acquire/release lifecycle.

use std::collections::HashSet;
use std::net::{SocketAddr, ToSocketAddrs, UdpSocket};
use std::ops::Range;
use std::sync::Arc;
use std::time::{Duration, Instant};

use lightsmith_core::{
    Caps, DeviceInfo, DeviceKind, Error, ModeSettings, OutputFormat, Result, Zone,
};
use serde_json::{Map, Value};

use crate::net::NetCandidate;
use crate::net::ddp::{DDP_PORT, DdpPacketizer};
use crate::net::http::{WledHttp, WledSegment, offline_error};
use crate::{Device, Frame, check_frame_len};

/// Default minimum frame interval for WLED DDP streaming (~60 fps).
pub const DEFAULT_MIN_FRAME_INTERVAL: Duration = Duration::from_millis(16);

/// Default keepalive interval (1 s, well under WLED's 2.5 s realtime timeout).
pub const DEFAULT_KEEPALIVE_MS: u64 = 1000;

/// Interval between HTTP `/json/info` health checks while streaming.
pub const HEALTH_CHECK_INTERVAL: Duration = Duration::from_secs(10);

/// Number of consecutive health-check failures before marking the device offline.
pub const MAX_HEALTH_FAILURES: u32 = 3;

/// Live WLED controller driven over UDP DDP and configured over HTTP JSON API.
pub struct WledDevice {
    info: DeviceInfo,
    host: String,
    udp_addr: SocketAddr,
    socket: UdpSocket,
    http: Arc<dyn WledHttp>,
    packetizer: DdpPacketizer,
    total_leds: usize,
    zone_ranges: Vec<Range<usize>>,
    orig_on: Option<bool>,
    orig_bri: Option<u8>,
    last_health_check: Instant,
    consecutive_health_failures: u32,
    closed: bool,
}

impl WledDevice {
    /// Probe, introspect, and acquire a WLED controller from `candidate`.
    pub fn open(candidate: &NetCandidate, http: Arc<dyn WledHttp>) -> Result<Self> {
        let host = &candidate.host;

        let info_resp = http.get_info(host)?;
        let state_resp = http.get_state(host)?;
        let cfg_resp = http.get_cfg(host)?;

        if cfg_resp.live_enabled() == Some(false) {
            return Err(
                Error::device_io(format!("WLED at {host} has UDP realtime disabled"))
                    .with_hint("enable Sync Interfaces > Realtime > Receive UDP realtime in WLED"),
            );
        }

        let mac = info_resp.normalized_mac();
        if candidate.manual
            && let (Some(mac_str), Some(table)) = (&mac, &candidate.table)
        {
            table.record_manual_mac(mac_str, &candidate.id);
        }

        let total_leds = info_resp.leds.count;
        if total_leds == 0 {
            return Err(Error::device_io(format!("WLED at {host} reported 0 LEDs")));
        }

        let (zones, zone_ranges) = build_zones(total_leds, &state_resp.seg)?;

        let output_format = if info_resp.leds.is_rgbw() {
            OutputFormat::Rgbw
        } else {
            OutputFormat::Rgb
        };

        let name = candidate
            .name
            .clone()
            .filter(|n| !n.trim().is_empty())
            .or_else(|| {
                let n = info_resp.name.trim();
                (!n.is_empty()).then(|| n.to_owned())
            })
            .unwrap_or_else(|| host.clone());

        let keepalive_ms = candidate
            .keepalive_ms
            .unwrap_or(DEFAULT_KEEPALIVE_MS)
            .max(DEFAULT_MIN_FRAME_INTERVAL.as_millis() as u64);

        let mut caps = Caps::default();
        caps.direct = true;
        caps.per_led = true;
        caps.output_format = output_format;

        let device_info = DeviceInfo {
            id: candidate.id.clone(),
            kind: DeviceKind::LedStrip,
            vendor: "WLED".to_owned(),
            name,
            location: host.clone(),
            serial: mac.or_else(|| candidate.mac.clone()),
            zones,
            modes: Vec::new(),
            caps,
            min_frame_interval: DEFAULT_MIN_FRAME_INTERVAL,
            keepalive_interval: Some(Duration::from_millis(keepalive_ms)),
            model: None,
            firmware_version: None,
            properties: Vec::new(),
        };
        device_info.validate()?;

        let udp_addr = resolve_ddp_addr(host)?;
        let bind_addr = if udp_addr.is_ipv6() {
            "[::]:0"
        } else {
            "0.0.0.0:0"
        };
        let socket = UdpSocket::bind(bind_addr).map_err(|e| {
            Error::device_io(format!("failed to bind UDP socket for WLED at {host}: {e}"))
        })?;

        // Acquire: record original on/bri and set on=true, bri=255 only if they differ.
        let mut orig_on = None;
        let mut orig_bri = None;
        let mut patch = Map::new();
        if !state_resp.on {
            orig_on = Some(false);
            patch.insert("on".to_owned(), Value::Bool(true));
        }
        if state_resp.bri != 255 {
            orig_bri = Some(state_resp.bri);
            patch.insert("bri".to_owned(), Value::from(255u8));
        }
        if !patch.is_empty() {
            http.post_state(host, &Value::Object(patch))?;
        }

        tracing::info!(
            device_id = %device_info.id,
            bus = "net",
            driver = "wled",
            host = %host,
            udp_addr = %udp_addr,
            leds = total_leds,
            zones = device_info.zones.len(),
            rgbw = info_resp.leds.is_rgbw(),
            "acquired WLED device"
        );

        Ok(Self {
            info: device_info,
            host: host.clone(),
            udp_addr,
            socket,
            http,
            packetizer: DdpPacketizer::new(),
            total_leds,
            zone_ranges,
            orig_on,
            orig_bri,
            last_health_check: Instant::now(),
            consecutive_health_failures: 0,
            closed: false,
        })
    }

    fn run_health_check_if_due(&mut self) -> Result<()> {
        if self.last_health_check.elapsed() < HEALTH_CHECK_INTERVAL {
            return Ok(());
        }
        self.last_health_check = Instant::now();

        match self.http.get_info(&self.host) {
            Ok(_) => {
                self.consecutive_health_failures = 0;
                Ok(())
            }
            Err(err) => {
                self.consecutive_health_failures += 1;
                tracing::debug!(
                    device_id = %self.info.id,
                    bus = "net",
                    driver = "wled",
                    host = %self.host,
                    failures = self.consecutive_health_failures,
                    %err,
                    "WLED health check failed"
                );
                if self.consecutive_health_failures >= MAX_HEALTH_FAILURES {
                    Err(offline_error(&self.host, err))
                } else {
                    Ok(())
                }
            }
        }
    }
}

impl Device for WledDevice {
    fn info(&self) -> &DeviceInfo {
        &self.info
    }

    fn set_mode(&mut self, _index: usize, _settings: &ModeSettings) -> Result<()> {
        Err(Error::unsupported(format!(
            "WLED device '{}' only supports direct streaming",
            self.info.id
        )))
    }

    fn write_frame(&mut self, frame: Frame<'_>) -> Result<()> {
        check_frame_len(&self.info, &frame)?;
        self.run_health_check_if_due()?;

        let packets = self
            .packetizer
            .packetize(frame, self.total_leds, &self.zone_ranges);
        for pkt in &packets {
            self.socket
                .send_to(pkt, self.udp_addr)
                .map_err(|e| offline_error(&self.host, e))?;
        }

        Ok(())
    }

    fn close(&mut self) -> Result<()> {
        if self.closed {
            return Ok(());
        }
        self.closed = true;

        // Exit realtime mode immediately (best-effort).
        let live_off = serde_json::json!({ "live": false });
        if let Err(err) = self.http.post_state(&self.host, &live_off) {
            tracing::debug!(
                device_id = %self.info.id,
                bus = "net",
                driver = "wled",
                host = %self.host,
                %err,
                "failed to exit WLED realtime mode on close"
            );
        }

        // Restore only the fields we changed on acquire (best-effort).
        let mut restore = Map::new();
        if let Some(on) = self.orig_on.take() {
            restore.insert("on".to_owned(), Value::Bool(on));
        }
        if let Some(bri) = self.orig_bri.take() {
            restore.insert("bri".to_owned(), Value::from(bri));
        }
        if !restore.is_empty()
            && let Err(err) = self.http.post_state(&self.host, &Value::Object(restore))
        {
            tracing::debug!(
                device_id = %self.info.id,
                bus = "net",
                driver = "wled",
                host = %self.host,
                %err,
                "failed to restore WLED state on close"
            );
        }

        Ok(())
    }
}

impl Drop for WledDevice {
    fn drop(&mut self) {
        if !self.closed {
            let _ = self.close();
        }
    }
}

/// Map WLED segments to linear [`Zone`]s and their LED index ranges on the strip.
///
/// Falls back to a single `"Strip"` zone covering `0..led_count` when there are no valid
/// segments or when any two segments overlap.
pub fn build_zones(
    led_count: usize,
    segments: &[WledSegment],
) -> Result<(Vec<Zone>, Vec<Range<usize>>)> {
    let mut valid: Vec<(usize, usize, usize, Option<&str>)> = segments
        .iter()
        .filter_map(|seg| {
            let start = seg.start;
            let stop = seg.stop.min(led_count);
            if stop > start {
                Some((start, stop, seg.id, seg.n.as_deref()))
            } else {
                None
            }
        })
        .collect();

    if valid.is_empty() {
        return Ok((
            vec![Zone::linear("Strip", led_count, None)?],
            std::iter::once(0..led_count).collect(),
        ));
    }

    valid.sort_by_key(|&(start, stop, id, _)| (start, stop, id));

    let overlaps = valid.windows(2).any(|w| w[0].1 > w[1].0);
    if overlaps {
        return Ok((
            vec![Zone::linear("Strip", led_count, None)?],
            std::iter::once(0..led_count).collect(),
        ));
    }

    let mut zones = Vec::with_capacity(valid.len());
    let mut ranges = Vec::with_capacity(valid.len());
    let mut used_names = HashSet::with_capacity(valid.len());

    for (start, stop, id, raw_name) in valid {
        let base_name = raw_name
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| format!("Segment {id}"));

        let name = if used_names.insert(base_name.clone()) {
            base_name
        } else {
            let disambiguated = format!("{base_name} ({id})");
            used_names.insert(disambiguated.clone());
            disambiguated
        };

        zones.push(Zone::linear(name, stop - start, None)?);
        ranges.push(start..stop);
    }

    Ok((zones, ranges))
}

/// Extract the host/IP portion from a configured host string (which may include `:port` or scheme).
pub(crate) fn strip_host_port(raw: &str) -> &str {
    let s = raw.trim();
    let s = s
        .strip_prefix("http://")
        .or_else(|| s.strip_prefix("https://"))
        .unwrap_or(s);
    let s = s.split('/').next().unwrap_or(s);

    if let Some(rest) = s.strip_prefix('[') {
        // IPv6 literal: `[::1]` or `[::1]:8080`
        rest.split(']').next().unwrap_or(rest)
    } else if let Some((host, port)) = s.rsplit_once(':') {
        // Single colon with numeric port -> strip port; multiple colons -> bare IPv6.
        if !host.contains(':') && port.chars().all(|c| c.is_ascii_digit()) {
            host
        } else {
            s
        }
    } else {
        s
    }
}

fn resolve_ddp_addr(host: &str) -> Result<SocketAddr> {
    let host_only = strip_host_port(host);
    let addrs: Vec<SocketAddr> = (host_only, DDP_PORT)
        .to_socket_addrs()
        .map_err(|e| offline_error(host, e))?
        .collect();

    addrs
        .iter()
        .copied()
        .find(SocketAddr::is_ipv4)
        .or_else(|| addrs.first().copied())
        .ok_or_else(|| offline_error(host, "no addresses resolved"))
}
