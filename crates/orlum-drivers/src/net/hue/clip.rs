// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Requests to a Hue bridge: the unauthenticated `/api/config` read, pairing (`POST /api`)
//! and CLIP v2 (`/clip/v2/resource/...` with the `hue-application-key` header).
//!
//! Transport: HTTPS to port 443. The bridge certificate is self-signed per bridge (older
//! firmware) or issued by Signify's private CA with the bridge id as its name, and the bridge
//! is reached by IP address, so normal verification cannot succeed: this client (and only
//! this client) turns certificate verification off. What limits the exposure: requests only
//! go to private, link-local or unique-local addresses; proxies from the environment are not
//! used; redirects are not followed; the application key is only sent to the address stored
//! with it.
//!
//! All requests to one bridge share a token bucket of 10 requests per second (burst 10).

use std::collections::HashMap;
use std::fmt;
use std::net::{IpAddr, ToSocketAddrs};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use orlum_core::{Error, Result};
use serde_json::Value;

use super::dtls::DtlsConfig;
use super::keystore::Secret;
use crate::net::lights::lock;

/// Timeout of each request.
pub(super) const HTTP_TIMEOUT: Duration = Duration::from_secs(3);
/// Requests per second per bridge.
pub(super) const RATE_PER_SECOND: f64 = 10.0;
/// Bucket size.
pub(super) const BURST: f64 = 10.0;
/// Longest wait for a token before a request fails with `rate_limited`.
pub(super) const MAX_TOKEN_WAIT: Duration = Duration::from_secs(2);
/// UDP port of Entertainment streaming.
pub(super) const STREAM_PORT: u16 = 2100;
/// Largest response body read.
const MAX_BODY: u64 = 4 * 1024 * 1024;

/// Hint for a bridge that no longer accepts the stored application key.
pub(super) const REPAIR_HINT: &str = "The Hue bridge no longer accepts Orlum's key (it may have \
     been removed in the Hue app). Pair again: press the link button on the bridge and run \
     `orlum hue pair` within 30 seconds.";

/// How bridges are reached. Production: HTTPS on 443 and DTLS on 2100 to local addresses
/// only. Tests: plain HTTP on a loopback port.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NetOpts {
    pub https: bool,
    pub http_port: Option<u16>,
    pub stream_port: u16,
    pub allow_loopback: bool,
    pub dtls: DtlsConfig,
}

impl Default for NetOpts {
    fn default() -> Self {
        Self {
            https: true,
            http_port: None,
            stream_port: STREAM_PORT,
            allow_loopback: false,
            dtls: DtlsConfig::default(),
        }
    }
}

impl NetOpts {
    pub(crate) fn target(&self, ip: IpAddr) -> Target {
        Target {
            ip,
            https: self.https,
            port: self.http_port,
        }
    }
}

/// Where requests to one bridge go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Target {
    pub ip: IpAddr,
    pub https: bool,
    pub port: Option<u16>,
}

impl Target {
    pub(crate) fn base(&self) -> String {
        let host = match self.ip {
            IpAddr::V4(v4) => v4.to_string(),
            IpAddr::V6(v6) => format!("[{v6}]"),
        };
        let scheme = if self.https { "https" } else { "http" };
        match self.port {
            Some(p) => format!("{scheme}://{host}:{p}"),
            None => format!("{scheme}://{host}"),
        }
    }
}

/// Whether Orlum may send requests to `ip`: RFC 1918 private and 169.254/16 link-local
/// IPv4, fc00::/7 unique-local and fe80::/10 link-local IPv6; loopback only in tests.
pub(crate) fn is_local_address(ip: IpAddr, allow_loopback: bool) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            v4.is_private() || v4.is_link_local() || (allow_loopback && v4.is_loopback())
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_local_address(IpAddr::V4(v4), allow_loopback);
            }
            let s0 = v6.segments()[0];
            (s0 & 0xfe00) == 0xfc00
                || (s0 & 0xffc0) == 0xfe80
                || (allow_loopback && v6.is_loopback())
        }
    }
}

fn not_local(host: &str, ip: IpAddr) -> Error {
    Error::invalid_params(format!(
        "'{host}' is {ip}, which is not a private, link-local or unique-local address"
    ))
    .with_hint(
        "Orlum only talks to Hue bridges on the local network. Give the bridge's local IP \
         address (for example 192.168.x.x), which the Hue app shows under Settings > Bridges.",
    )
}

/// Resolve `host` (a name or an IP address, no scheme, port or path) to an address Orlum
/// may contact. Requests then go to that address, never to the name, so the check cannot be
/// bypassed by a name that resolves differently later.
pub(crate) fn resolve_private(host: &str, allow_loopback: bool) -> Result<IpAddr> {
    let h = host.trim();
    if h.is_empty() {
        return Err(Error::invalid_params("the bridge address is empty"));
    }
    let bare = h
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or(h);
    if let Ok(ip) = bare.parse::<IpAddr>() {
        return if is_local_address(ip, allow_loopback) {
            Ok(ip)
        } else {
            Err(not_local(h, ip))
        };
    }
    if h.contains(|c: char| {
        matches!(c, ':' | '/' | '@' | '?' | '#' | '[' | ']' | '\\') || c.is_whitespace()
    }) {
        return Err(Error::invalid_params(format!(
            "'{h}' is not a host name or IP address; give it without scheme, port or path"
        )));
    }
    let addrs: Vec<IpAddr> = (h, 443)
        .to_socket_addrs()
        .map_err(|e| {
            Error::not_found(format!("cannot resolve the Hue bridge name '{h}'"))
                .with_source(e)
                .with_reason(orlum_core::reason::NO_BRIDGE)
        })?
        .map(|a| a.ip())
        .collect();
    let allowed = |ip: &&IpAddr| is_local_address(**ip, allow_loopback);
    addrs
        .iter()
        .filter(allowed)
        .find(|ip| ip.is_ipv4())
        .or_else(|| addrs.iter().find(allowed))
        .copied()
        .ok_or_else(|| match addrs.first() {
            Some(ip) => not_local(h, *ip),
            None => Error::not_found(format!("'{h}' did not resolve to any address"))
                .with_reason(orlum_core::reason::NO_BRIDGE),
        })
}

/// Token bucket: `RATE_PER_SECOND` tokens per second, at most `BURST`.
#[derive(Debug)]
pub(crate) struct TokenBucket {
    tokens: f64,
    last: Instant,
}

impl TokenBucket {
    pub(crate) fn new(now: Instant) -> Self {
        Self {
            tokens: BURST,
            last: now,
        }
    }

    /// Take a token at `now`. `None`: taken. `Some(wait)`: try again after `wait`.
    pub(crate) fn take(&mut self, now: Instant) -> Option<Duration> {
        let elapsed = now.saturating_duration_since(self.last).as_secs_f64();
        self.last = now;
        self.tokens = (self.tokens + elapsed * RATE_PER_SECOND).min(BURST);
        if self.tokens >= 1.0 {
            self.tokens -= 1.0;
            None
        } else {
            Some(Duration::from_secs_f64(
                (1.0 - self.tokens) / RATE_PER_SECOND,
            ))
        }
    }
}

/// The bucket of one bridge (by bridge id, or by address before the id is known).
fn bucket_for(key: &str) -> Arc<Mutex<TokenBucket>> {
    static BUCKETS: OnceLock<Mutex<HashMap<String, Arc<Mutex<TokenBucket>>>>> = OnceLock::new();
    let map = BUCKETS.get_or_init(|| Mutex::new(HashMap::new()));
    Arc::clone(
        lock(map)
            .entry(key.to_ascii_lowercase())
            .or_insert_with(|| Arc::new(Mutex::new(TokenBucket::new(Instant::now())))),
    )
}

/// The bridge's answer to the unauthenticated config read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BridgeConfig {
    pub bridge_id: String,
    pub name: Option<String>,
    pub model: Option<String>,
}

/// Bridge config from `GET /api/config`, or `None` when the document is not a bridge's.
pub(crate) fn parse_config(v: &Value) -> Option<BridgeConfig> {
    let id = super::keystore::normalize_bridge_id(v.get("bridgeid")?.as_str()?)?;
    let text = |k: &str| {
        v.get(k)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    };
    Some(BridgeConfig {
        bridge_id: id,
        name: text("name"),
        model: text("modelid"),
    })
}

/// HTTP client of one bridge.
pub(crate) struct Clip {
    agent: ureq::Agent,
    target: Target,
    key: Option<Secret>,
    bucket: Arc<Mutex<TokenBucket>>,
}

impl fmt::Debug for Clip {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Clip")
            .field("target", &self.target)
            .field("key", &self.key)
            .finish_non_exhaustive()
    }
}

impl Clip {
    /// A client for `target`. `key` is the application key (none for `/api/config` and
    /// pairing); `limit_key` names the token bucket (the bridge id when known).
    pub(crate) fn new(target: Target, key: Option<Secret>, limit_key: &str) -> Self {
        Self::with_timeout(target, key, limit_key, HTTP_TIMEOUT)
    }

    /// [`Clip::new`] with another request timeout.
    pub(crate) fn with_timeout(
        target: Target,
        key: Option<Secret>,
        limit_key: &str,
        timeout: Duration,
    ) -> Self {
        let tls = ureq::tls::TlsConfig::builder()
            .disable_verification(true)
            .build();
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(timeout))
            .http_status_as_error(false)
            .max_redirects(0)
            .proxy(None)
            .tls_config(tls)
            .build();
        Self {
            agent: config.into(),
            target,
            key,
            bucket: bucket_for(limit_key),
        }
    }

    fn acquire(&self) -> Result<()> {
        let deadline = Instant::now() + MAX_TOKEN_WAIT;
        loop {
            let wait = lock(&self.bucket).take(Instant::now());
            let Some(wait) = wait else {
                return Ok(());
            };
            if Instant::now() + wait > deadline {
                return Err(Error::rate_limited(format!(
                    "too many requests to the Hue bridge at {}",
                    self.target.ip
                )));
            }
            std::thread::sleep(wait);
        }
    }

    fn offline(&self, e: impl fmt::Display) -> Error {
        Error::device_io(format!(
            "the Hue bridge at {} is not reachable: {e}",
            self.target.ip
        ))
        .with_reason(orlum_core::reason::OFFLINE)
    }

    fn request(&self, method: &str, path: &str, body: Option<&Value>) -> Result<(u16, Value)> {
        self.acquire()?;
        let url = format!("{}{path}", self.target.base());
        let key = self.key.as_ref().map(Secret::expose);
        let result = match (method, body) {
            ("GET", _) => {
                let mut r = self.agent.get(&url);
                if let Some(k) = key {
                    r = r.header("hue-application-key", k);
                }
                r.call()
            }
            ("POST" | "PUT", Some(b)) => {
                let mut r = if method == "POST" {
                    self.agent.post(&url)
                } else {
                    self.agent.put(&url)
                };
                if let Some(k) = key {
                    r = r.header("hue-application-key", k);
                }
                r.send_json(b)
            }
            _ => return Err(Error::internal("unsupported Hue request")),
        };
        let mut resp = result.map_err(|e| self.offline(e))?;
        let status = resp.status().as_u16();
        let text = resp
            .body_mut()
            .with_config()
            .limit(MAX_BODY)
            .read_to_string()
            .map_err(|e| self.offline(e))?;
        let value = if text.trim().is_empty() {
            Value::Null
        } else {
            serde_json::from_str(&text).map_err(|e| {
                Error::device_io(format!(
                    "invalid JSON from the Hue bridge at {}",
                    self.target.ip
                ))
                .with_source(e)
            })?
        };
        tracing::trace!(method, path, status, "Hue bridge request");
        Ok((status, value))
    }

    fn checked(&self, method: &str, path: &str, body: Option<&Value>) -> Result<Value> {
        let (status, value) = self.request(method, path, body)?;
        if (200..300).contains(&status) {
            return Ok(value);
        }
        let ip = self.target.ip;
        let detail = error_descriptions(&value).map_or_default(|d| format!(": {d}"));
        Err(match status {
            401 | 403 => Error::permission_denied(format!(
                "the Hue bridge at {ip} refused the request (HTTP {status}){detail}"
            ))
            .with_reason(orlum_core::reason::ACCESS_DENIED)
            .with_hint(REPAIR_HINT),
            429 => Error::rate_limited(format!(
                "the Hue bridge at {ip} is rate limiting requests{detail}"
            )),
            503 => Error::device_io(format!("the Hue bridge at {ip} is busy{detail}"))
                .with_reason(orlum_core::reason::BUSY),
            _ => Error::device_io(format!(
                "the Hue bridge at {ip} answered HTTP {status} to {method} {path}{detail}"
            )),
        })
    }

    pub(crate) fn get(&self, path: &str) -> Result<Value> {
        self.checked("GET", path, None)
    }

    pub(crate) fn post(&self, path: &str, body: &Value) -> Result<Value> {
        self.checked("POST", path, Some(body))
    }

    pub(crate) fn put(&self, path: &str, body: &Value) -> Result<Value> {
        self.checked("PUT", path, Some(body))
    }

    /// `GET /clip/v2/resource/<rtype>`: the `data` array.
    pub(crate) fn resources(&self, rtype: &str) -> Result<Vec<Value>> {
        let v = self.get(&format!("/clip/v2/resource/{rtype}"))?;
        if let Some(d) = error_descriptions(&v) {
            return Err(Error::device_io(format!(
                "the Hue bridge at {} reported errors for {rtype}: {d}",
                self.target.ip
            )));
        }
        match v.get("data").and_then(Value::as_array) {
            Some(a) => Ok(a.clone()),
            None => Err(Error::device_io(format!(
                "the Hue bridge at {} sent no {rtype} list",
                self.target.ip
            ))),
        }
    }

    /// `PUT /clip/v2/resource/<rtype>/<id>`.
    pub(crate) fn put_resource(&self, rtype: &str, id: &str, body: &Value) -> Result<()> {
        let v = self.put(&format!("/clip/v2/resource/{rtype}/{id}"), body)?;
        if let Some(d) = error_descriptions(&v) {
            return Err(Error::device_io(format!(
                "the Hue bridge at {} refused the {rtype} update: {d}",
                self.target.ip
            )));
        }
        Ok(())
    }

    /// The unauthenticated `GET /api/config`.
    pub(crate) fn config(&self) -> Result<BridgeConfig> {
        let v = self.get("/api/config")?;
        parse_config(&v).ok_or_else(|| {
            Error::not_found(format!(
                "the device at {} does not answer like a Hue bridge",
                self.target.ip
            ))
            .with_reason(orlum_core::reason::NO_BRIDGE)
        })
    }
}

/// The `description`s of a CLIP v2 `errors` array, joined, if any.
fn error_descriptions(v: &Value) -> Option<String> {
    let errs = v.get("errors")?.as_array()?;
    let texts: Vec<&str> = errs
        .iter()
        .filter_map(|e| e.get("description").and_then(Value::as_str))
        .collect();
    (!texts.is_empty()).then(|| texts.join("; "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_addresses() {
        let ok = |s: &str| is_local_address(s.parse().unwrap(), false);
        assert!(ok("10.1.2.3"));
        assert!(ok("172.16.0.1"));
        assert!(ok("172.31.255.254"));
        assert!(ok("192.168.1.20"));
        assert!(ok("169.254.10.10"));
        assert!(ok("fd12:3456::1"));
        assert!(ok("fe80::1"));
        assert!(ok("::ffff:192.168.0.2"));
        assert!(!ok("172.32.0.1"));
        assert!(!ok("8.8.8.8"));
        assert!(!ok("100.64.0.1"));
        assert!(!ok("127.0.0.1"));
        assert!(!ok("::1"));
        assert!(!ok("2001:db8::1"));
        assert!(!ok("::ffff:8.8.8.8"));
        assert!(is_local_address("127.0.0.1".parse().unwrap(), true));
    }

    #[test]
    fn resolve_rejects_without_network() {
        use orlum_core::ErrorCode;
        for h in [
            "8.8.8.8",
            "127.0.0.1",
            "[2001:db8::1]",
            "192.168.1.2:80",
            "http://192.168.1.2",
            "bridge/api",
            "",
        ] {
            let e = resolve_private(h, false).expect_err(h);
            assert_eq!(e.code(), ErrorCode::InvalidParams, "{h}");
        }
        assert_eq!(
            resolve_private(" 192.168.1.2 ", false).unwrap().to_string(),
            "192.168.1.2"
        );
        assert_eq!(
            resolve_private("[fe80::2]", false).unwrap().to_string(),
            "fe80::2"
        );
    }

    #[test]
    fn token_bucket_limits_to_ten_per_second() {
        let t0 = Instant::now();
        let mut b = TokenBucket::new(t0);
        for _ in 0..10 {
            assert!(b.take(t0).is_none());
        }
        let wait = b.take(t0).expect("empty bucket");
        assert!(wait <= Duration::from_millis(100) && wait > Duration::ZERO);
        assert!(b.take(t0 + Duration::from_millis(100)).is_none());
        assert!(b.take(t0 + Duration::from_millis(100)).is_some());
        // A long pause refills to the burst size only.
        let later = t0 + Duration::from_secs(10);
        for _ in 0..10 {
            assert!(b.take(later).is_none());
        }
        assert!(b.take(later).is_some());
    }

    #[test]
    fn targets_and_config() {
        let t = Target {
            ip: "192.168.1.2".parse().unwrap(),
            https: true,
            port: None,
        };
        assert_eq!(t.base(), "https://192.168.1.2");
        let t = Target {
            ip: "fe80::1".parse().unwrap(),
            https: false,
            port: Some(8080),
        };
        assert_eq!(t.base(), "http://[fe80::1]:8080");
        let cfg = parse_config(&serde_json::json!({
            "name": "Bridge", "bridgeid": "AABBCCFFFE000001", "modelid": "BSB002"
        }))
        .unwrap();
        assert_eq!(cfg.bridge_id, "aabbccfffe000001");
        assert_eq!(cfg.model.as_deref(), Some("BSB002"));
        assert!(parse_config(&serde_json::json!({"name": "x"})).is_none());
    }
}
