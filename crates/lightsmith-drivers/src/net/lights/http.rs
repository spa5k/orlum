// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! Small JSON-over-HTTP client for the Elgato and Nanoleaf lights (a trait, so tests use a
//! fake).

use std::time::Duration;

use lightsmith_core::{Error, Result};
use serde_json::Value;

use super::{Vendor, offline};

/// Timeout of each request.
pub const HTTP_TIMEOUT: Duration = Duration::from_secs(2);

/// Plain HTTP with JSON bodies. `host` may carry a port; `port` is used when it does not.
pub trait JsonHttp: Send + Sync {
    /// `GET` and parse the JSON body.
    fn get(&self, vendor: Vendor, host: &str, port: u16, path: &str) -> Result<Value>;
    /// `PUT` a JSON body; returns the response body (`Null` when empty).
    fn put(&self, vendor: Vendor, host: &str, port: u16, path: &str, body: &Value)
    -> Result<Value>;
}

/// `host:port` for a URL: keeps an explicit port, brackets a bare IPv6 address.
pub fn authority(host: &str, port: u16) -> String {
    let s = host.trim().trim_end_matches('/');
    let s = s
        .strip_prefix("http://")
        .or_else(|| s.strip_prefix("https://"))
        .unwrap_or(s);
    let s = s.split('/').next().unwrap_or(s);
    if let Some(rest) = s.strip_prefix('[') {
        if rest.contains("]:") {
            return s.to_owned();
        }
        return format!("{s}:{port}");
    }
    match s.matches(':').count() {
        0 => format!("{s}:{port}"),
        1 => s.to_owned(),
        _ => format!("[{s}]:{port}"),
    }
}

/// Blocking `ureq` implementation of [`JsonHttp`].
#[derive(Debug, Clone)]
pub struct UreqJsonHttp {
    agent: ureq::Agent,
}

impl UreqJsonHttp {
    pub fn new() -> Self {
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(HTTP_TIMEOUT))
            .build();
        Self {
            agent: config.into(),
        }
    }

    fn map_err(vendor: Vendor, host: &str, err: ureq::Error) -> Error {
        match err {
            ureq::Error::StatusCode(code @ (401 | 403)) => Error::permission_denied(format!(
                "{} light at {host} refused the request (HTTP {code})",
                vendor.name()
            ))
            .with_reason("access_denied"),
            ureq::Error::StatusCode(code) => Error::device_io(format!(
                "{} light at {host} returned HTTP status {code}",
                vendor.name()
            )),
            other => offline(vendor, host, other),
        }
    }

    fn parse(vendor: Vendor, host: &str, text: &str) -> Result<Value> {
        if text.trim().is_empty() {
            return Ok(Value::Null);
        }
        serde_json::from_str(text).map_err(|e| {
            Error::device_io(format!(
                "invalid JSON from the {} light at {host}: {e}",
                vendor.name()
            ))
        })
    }
}

impl Default for UreqJsonHttp {
    fn default() -> Self {
        Self::new()
    }
}

impl JsonHttp for UreqJsonHttp {
    fn get(&self, vendor: Vendor, host: &str, port: u16, path: &str) -> Result<Value> {
        let url = format!("http://{}{path}", authority(host, port));
        let mut resp = self
            .agent
            .get(&url)
            .call()
            .map_err(|e| Self::map_err(vendor, host, e))?;
        let text = resp
            .body_mut()
            .read_to_string()
            .map_err(|e| Self::map_err(vendor, host, e))?;
        Self::parse(vendor, host, &text)
    }

    fn put(
        &self,
        vendor: Vendor,
        host: &str,
        port: u16,
        path: &str,
        body: &Value,
    ) -> Result<Value> {
        let url = format!("http://{}{path}", authority(host, port));
        let mut resp = self
            .agent
            .put(&url)
            .send_json(body)
            .map_err(|e| Self::map_err(vendor, host, e))?;
        let text = resp
            .body_mut()
            .read_to_string()
            .map_err(|e| Self::map_err(vendor, host, e))?;
        Self::parse(vendor, host, &text)
    }
}
