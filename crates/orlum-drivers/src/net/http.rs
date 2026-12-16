// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (c) 2026 Orlum contributors
//! WLED HTTP JSON API client (`/json/info`, `/json/state`, `/json/cfg`).

use std::time::Duration;

use orlum_core::{Error, Result};
use serde::Deserialize;

/// Default HTTP timeout for all WLED JSON API requests.
pub(crate) const HTTP_TIMEOUT: Duration = Duration::from_secs(2);

/// Subset of WLED `/json/info` used for identification and introspection.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub(crate) struct WledInfo {
    pub ver: String,
    pub name: String,
    pub mac: String,
    pub leds: WledLedsInfo,
}

impl WledInfo {
    /// Return the normalized 12-character lowercase hex MAC address if valid.
    pub(crate) fn normalized_mac(&self) -> Option<String> {
        normalize_mac(&self.mac)
    }

    /// Return `true` if this response looks like a real WLED controller.
    pub(crate) fn is_wled(&self) -> bool {
        !self.ver.is_empty() && (self.normalized_mac().is_some() || self.leds.count > 0)
    }
}

/// Subset of `info.leds` from `/json/info`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub(crate) struct WledLedsInfo {
    pub count: usize,
    pub rgbw: bool,
    /// Light capabilities bitmask (WLED 0.14+): bit 1 (`0x02`) indicates a white channel.
    pub lc: u32,
}

impl WledLedsInfo {
    /// Return `true` if the controller has a white channel (RGBW).
    pub(crate) fn is_rgbw(&self) -> bool {
        self.rgbw || (self.lc & 0x02) != 0
    }
}

/// Subset of WLED `/json/state`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub(crate) struct WledState {
    pub on: bool,
    pub bri: u8,
    pub seg: Vec<WledSegment>,
}

/// Subset of one segment entry in `/json/state`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub(crate) struct WledSegment {
    pub id: usize,
    pub start: usize,
    pub stop: usize,
    pub n: Option<String>,
}

/// Subset of WLED `/json/cfg`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub(crate) struct WledCfg {
    #[serde(rename = "if")]
    pub iface: Option<WledCfgIf>,
}

impl WledCfg {
    /// Return whether "Receive UDP realtime" (`if.live.en`) is enabled, if present.
    pub(crate) fn live_enabled(&self) -> Option<bool> {
        self.iface
            .as_ref()
            .and_then(|i| i.live.as_ref())
            .and_then(|l| l.en)
    }
}

/// Subset of `cfg.if`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub(crate) struct WledCfgIf {
    pub live: Option<WledCfgLive>,
}

/// Subset of `cfg.if.live`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub(crate) struct WledCfgLive {
    pub en: Option<bool>,
}

/// Normalize a MAC string (with or without `:`/`-` separators) to 12 lowercase hex digits.
pub(crate) fn normalize_mac(raw: &str) -> Option<String> {
    let hex: String = raw
        .chars()
        .filter(|c| *c != ':' && *c != '-')
        .map(|c| c.to_ascii_lowercase())
        .collect();
    if hex.len() == 12 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(hex)
    } else {
        None
    }
}

/// Build the offline `device_io` error with the spec hint for an unreachable WLED host.
pub(crate) fn offline_error(host: &str, detail: impl std::fmt::Display) -> Error {
    Error::device_io(format!("WLED at {host} is not reachable: {detail}"))
        .with_reason(orlum_core::reason::OFFLINE)
        .with_hint(format!(
            "WLED at {host} is not reachable; check power and network"
        ))
}

/// Abstraction over the WLED HTTP JSON API.
pub(crate) trait WledHttp: Send + Sync {
    fn get_info(&self, host: &str) -> Result<WledInfo>;
    fn get_state(&self, host: &str) -> Result<WledState>;
    fn get_cfg(&self, host: &str) -> Result<WledCfg>;
    fn post_state(&self, host: &str, body: &serde_json::Value) -> Result<()>;
}

/// Blocking `ureq` 3.x implementation of [`WledHttp`] with a 2-second global timeout.
#[derive(Debug, Clone)]
pub(crate) struct UreqWledHttp {
    agent: ureq::Agent,
}

impl UreqWledHttp {
    /// Construct a new HTTP client with the default 2-second timeout.
    pub(crate) fn new() -> Self {
        Self::with_timeout(HTTP_TIMEOUT)
    }

    /// Construct a new HTTP client with a custom timeout.
    pub(crate) fn with_timeout(timeout: Duration) -> Self {
        Self {
            agent: super::http_util::agent(timeout),
        }
    }

    fn url(host: &str, path: &str) -> String {
        let trimmed = host.trim().trim_end_matches('/');
        if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
            format!("{trimmed}{path}")
        } else {
            format!("http://{trimmed}{path}")
        }
    }

    fn get_json<T: serde::de::DeserializeOwned>(&self, host: &str, path: &str) -> Result<T> {
        let url = Self::url(host, path);
        let mut resp = self
            .agent
            .get(&url)
            .call()
            .map_err(|e| map_ureq_error(host, e))?;
        resp.body_mut().read_json::<T>().map_err(|e| {
            Error::device_io(format!("invalid JSON from WLED at {host}{path}")).with_source(e)
        })
    }
}

impl Default for UreqWledHttp {
    fn default() -> Self {
        Self::new()
    }
}

impl WledHttp for UreqWledHttp {
    fn get_info(&self, host: &str) -> Result<WledInfo> {
        self.get_json(host, "/json/info")
    }

    fn get_state(&self, host: &str) -> Result<WledState> {
        self.get_json(host, "/json/state")
    }

    fn get_cfg(&self, host: &str) -> Result<WledCfg> {
        self.get_json(host, "/json/cfg")
    }

    fn post_state(&self, host: &str, body: &serde_json::Value) -> Result<()> {
        let url = Self::url(host, "/json/state");
        self.agent
            .post(&url)
            .send_json(body)
            .map_err(|e| map_ureq_error(host, e))?;
        Ok(())
    }
}

fn map_ureq_error(host: &str, err: ureq::Error) -> Error {
    match err {
        ureq::Error::StatusCode(code) => {
            super::http_util::status_error(&format!("WLED at {host}"), code)
        }
        other => offline_error(host, other),
    }
}
