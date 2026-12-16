// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Small JSON-over-HTTP client for the Elgato and Nanoleaf lights (a trait, so tests use a
//! fake).

use std::time::Duration;

use orlum_core::{Error, Result};
use serde_json::Value;

use super::{Vendor, offline};
use crate::net::http_util;

/// Timeout of each request.
pub(crate) const HTTP_TIMEOUT: Duration = Duration::from_secs(2);

/// Plain HTTP with JSON bodies. `host` may carry a port; `port` is used when it does not.
pub(crate) trait JsonHttp: Send + Sync {
    /// `GET` and parse the JSON body.
    fn get(&self, vendor: Vendor, host: &str, port: u16, path: &str) -> Result<Value>;
    /// `PUT` a JSON body; returns the response body (`Null` when empty).
    fn put(&self, vendor: Vendor, host: &str, port: u16, path: &str, body: &Value)
    -> Result<Value>;
}

/// `host:port` for a URL: keeps an explicit port, brackets a bare IPv6 address.
pub(crate) fn authority(host: &str, port: u16) -> String {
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
pub(crate) struct UreqJsonHttp {
    agent: ureq::Agent,
}

impl UreqJsonHttp {
    pub(crate) fn new() -> Self {
        Self {
            agent: http_util::agent(HTTP_TIMEOUT),
        }
    }

    fn map_err(vendor: Vendor, host: &str, err: ureq::Error) -> Error {
        match err {
            ureq::Error::StatusCode(code) => {
                http_util::auth_status_error(&format!("{} light at {host}", vendor.name()), code)
            }
            other => offline(vendor, host, other),
        }
    }

    fn parse(vendor: Vendor, host: &str, text: &str) -> Result<Value> {
        if text.trim().is_empty() {
            return Ok(Value::Null);
        }
        serde_json::from_str(text).map_err(|e| {
            Error::device_io(format!(
                "invalid JSON from the {} light at {host}",
                vendor.name()
            ))
            .with_source(e)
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
