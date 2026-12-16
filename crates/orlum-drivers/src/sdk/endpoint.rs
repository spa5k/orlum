// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! The loopback rule for HTTP bridges (design D6): the Chroma session URI and the GameSense
//! address must name `localhost`, `127.0.0.1` or `::1`, otherwise the bridge reports
//! `error` and sends nothing.
//!
//! [`LocalHttp`] is the small HTTP client both HTTP bridges use: no proxy, no redirects,
//! short connect and overall timeouts, and every URL checked with [`require_loopback`]
//! before anything is sent.

use std::time::Duration;

use orlum_core::{Error, Result};

/// Whether `host` (a URI host part, with or without `[...]` around an IPv6 address) is
/// `localhost`, `127.0.0.1` or `::1`. Nothing is resolved: other loopback spellings
/// (`127.0.0.2`, `0:0::1`, `LOCALHOST.`) are refused as well, on purpose.
pub(crate) fn is_loopback_host(host: &str) -> bool {
    let h = host
        .strip_prefix('[')
        .and_then(|h| h.strip_suffix(']'))
        .unwrap_or(host);
    h.eq_ignore_ascii_case("localhost") || h == "127.0.0.1" || h == "::1"
}

/// The host part of an `http://` URI, or of a bare `host:port` address as GameSense writes
/// it in `coreProps.json`. `None` when it cannot be parsed or carries user info.
pub(crate) fn host_of(address: &str) -> Option<&str> {
    let rest = address
        .strip_prefix("http://")
        .or_else(|| address.strip_prefix("https://"))
        .unwrap_or(address);
    let authority = rest.split(['/', '?', '#']).next()?;
    if authority.is_empty() || authority.contains('@') {
        return None;
    }
    if let Some(v6) = authority.strip_prefix('[') {
        let end = v6.find(']')?;
        let tail = &v6[end + 1..];
        if !(tail.is_empty() || tail.starts_with(':')) {
            return None;
        }
        return Some(&authority[..end + 2]);
    }
    let host = match authority.rsplit_once(':') {
        Some((h, port)) if port.bytes().all(|b| b.is_ascii_digit()) => h,
        Some(_) => return None,
        None => authority,
    };
    (!host.is_empty() && !host.contains(':')).then_some(host)
}

/// Check that `address` points at this machine; otherwise `invalid_params` (state `error`).
pub(crate) fn require_loopback(address: &str) -> Result<()> {
    match host_of(address) {
        Some(h) if is_loopback_host(h) => Ok(()),
        _ => Err(Error::invalid_params(
            "the vendor application named an address that is not on this computer; nothing was sent",
        )
        .with_reason(orlum_core::reason::NOT_LOOPBACK)
        .with_hint("Restart the vendor application. Orlum talks to vendor SDKs on this computer only.")),
    }
}

/// TCP connect timeout of [`LocalHttp`]: a loopback connect is answered at once, so a slow
/// one means the vendor application hangs.
pub(crate) const CONNECT_TIMEOUT: Duration = Duration::from_millis(1000);
/// Overall timeout of one [`LocalHttp`] request (connect, send, answer).
pub(crate) const REQUEST_TIMEOUT: Duration = Duration::from_millis(2500);

/// HTTP method of a [`LocalHttp`] request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Method {
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "general HTTP client: no SDK backend reads with GET yet"
        )
    )]
    Get,
    Post,
    Put,
    Delete,
}

/// Status and body of an answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Reply {
    pub status: u16,
    pub body: String,
}

impl Reply {
    /// The body as JSON; `Null` when it is empty, `device_io` when it is not JSON.
    pub(crate) fn json(&self) -> Result<serde_json::Value> {
        if self.body.trim().is_empty() {
            return Ok(serde_json::Value::Null);
        }
        serde_json::from_str(&self.body).map_err(|e| {
            Error::device_io("the vendor application answered with invalid JSON").with_source(e)
        })
    }
}

/// Blocking HTTP client for vendor services on this computer (design D6). Proxies from
/// the environment are ignored, redirects are not followed, every request is bounded by
/// [`CONNECT_TIMEOUT`] and [`REQUEST_TIMEOUT`], and a non-2xx status is returned, not
/// raised, so the caller can read the vendor's error body.
#[derive(Debug, Clone)]
pub(crate) struct LocalHttp {
    agent: ureq::Agent,
}

impl Default for LocalHttp {
    fn default() -> Self {
        Self::new(CONNECT_TIMEOUT, REQUEST_TIMEOUT)
    }
}

impl LocalHttp {
    pub(crate) fn new(connect: Duration, overall: Duration) -> Self {
        let config = ureq::Agent::config_builder()
            .proxy(None)
            .max_redirects(0)
            .http_status_as_error(false)
            .timeout_connect(Some(connect))
            .timeout_global(Some(overall))
            .build();
        Self {
            agent: config.into(),
        }
    }

    /// Send one request (a JSON body when `body` is given). Errors: `invalid_params` with
    /// reason `not_loopback` when `url` is not on this computer (nothing is sent);
    /// `device_io` with reason [`UNREACHABLE`] when nothing answered in time.
    pub(crate) fn call(
        &self,
        method: Method,
        url: &str,
        body: Option<&serde_json::Value>,
    ) -> Result<Reply> {
        require_loopback(url)?;
        if !url.starts_with("http://") {
            return Err(Error::invalid_params(format!(
                "the vendor service URL {url} is not plain http on this computer"
            ))
            .with_reason(orlum_core::reason::NOT_LOOPBACK));
        }
        let text = body.map(serde_json::Value::to_string);
        let result = match (method, text) {
            (Method::Get, _) => self.agent.get(url).call(),
            (Method::Delete, _) => self.agent.delete(url).call(),
            (Method::Post, Some(t)) => self
                .agent
                .post(url)
                .header("Content-Type", "application/json")
                .send(t),
            (Method::Put, Some(t)) => self
                .agent
                .put(url)
                .header("Content-Type", "application/json")
                .send(t),
            (Method::Post, None) => self.agent.post(url).send_empty(),
            (Method::Put, None) => self.agent.put(url).send_empty(),
        };
        let mut resp = result.map_err(|e| unreachable(url, &e))?;
        let status = resp.status().as_u16();
        let body = resp
            .body_mut()
            .read_to_string()
            .map_err(|e| unreachable(url, &e))?;
        Ok(Reply { status, body })
    }
}

fn unreachable(url: &str, e: &ureq::Error) -> Error {
    Error::device_io(format!("no answer from {url}: {e}"))
        .with_reason(orlum_core::reason::UNREACHABLE)
}

/// A scripted HTTP/1.1 server on 127.0.0.1 with an OS-assigned port, for the HTTP
/// backends' tests. Every request is recorded; answers come from a handler.
#[cfg(test)]
pub(crate) mod fake {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::{Arc, Mutex};

    /// One recorded request.
    #[derive(Debug, Clone, PartialEq)]
    pub(crate) struct Seen {
        pub method: String,
        pub path: String,
        pub body: serde_json::Value,
    }

    type Handler = dyn Fn(&Seen) -> (u16, String) + Send + Sync;

    pub(crate) struct FakeServer {
        pub port: u16,
        seen: Arc<Mutex<Vec<Seen>>>,
    }

    impl FakeServer {
        /// Start a server; `handler` answers each request with a status and a body.
        pub(crate) fn start(
            handler: impl Fn(&Seen) -> (u16, String) + Send + Sync + 'static,
        ) -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
            let port = listener.local_addr().expect("addr").port();
            let seen = Arc::new(Mutex::new(Vec::new()));
            let handler: Arc<Handler> = Arc::new(handler);
            let log = Arc::clone(&seen);
            std::thread::spawn(move || {
                for stream in listener.incoming().flatten() {
                    let log = Arc::clone(&log);
                    let handler = Arc::clone(&handler);
                    std::thread::spawn(move || serve(stream, &log, &*handler));
                }
            });
            Self { port, seen }
        }

        pub(crate) fn base(&self) -> String {
            format!("http://127.0.0.1:{}", self.port)
        }

        pub(crate) fn seen(&self) -> Vec<Seen> {
            self.seen.lock().expect("lock").clone()
        }
    }

    fn serve(stream: TcpStream, log: &Mutex<Vec<Seen>>, handler: &Handler) {
        let mut reader = BufReader::new(stream.try_clone().expect("clone"));
        let mut out = stream;
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line).unwrap_or(0) == 0 {
                return;
            }
            let mut parts = line.split_whitespace();
            let method = parts.next().unwrap_or_default().to_owned();
            let path = parts.next().unwrap_or_default().to_owned();
            let mut len = 0usize;
            loop {
                let mut h = String::new();
                if reader.read_line(&mut h).unwrap_or(0) == 0 {
                    return;
                }
                let h = h.trim_end();
                if h.is_empty() {
                    break;
                }
                if let Some((k, v)) = h.split_once(':')
                    && k.eq_ignore_ascii_case("content-length")
                {
                    len = v.trim().parse().unwrap_or(0);
                }
            }
            let mut body = vec![0u8; len];
            if reader.read_exact(&mut body).is_err() {
                return;
            }
            let body = if body.is_empty() {
                serde_json::Value::Null
            } else {
                serde_json::from_slice(&body).unwrap_or_else(|_| {
                    serde_json::Value::String(String::from_utf8_lossy(&body).into_owned())
                })
            };
            let seen = Seen { method, path, body };
            log.lock().expect("lock").push(seen.clone());
            let (status, text) = handler(&seen);
            let reply = format!(
                "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{text}",
                text.len()
            );
            if out.write_all(reply.as_bytes()).is_err() {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_http_refuses_remote_and_reports_unreachable() {
        let http = LocalHttp::default();
        let e = http
            .call(Method::Get, "http://192.0.2.1:80/", None)
            .expect_err("remote");
        assert_eq!(e.reason(), Some("not_loopback"));
        let e = http
            .call(Method::Get, "https://localhost:1/", None)
            .expect_err("https");
        assert_eq!(e.reason(), Some("not_loopback"));
        // A port nobody listens on, held for the test so no parallel test can take it.
        let closed = crate::test_net::ClosedPort::new();
        let port = closed.port();
        let e = http
            .call(Method::Get, &format!("http://127.0.0.1:{port}/"), None)
            .expect_err("closed");
        assert_eq!(e.reason(), Some(orlum_core::reason::UNREACHABLE));
    }

    #[test]
    fn local_http_returns_status_and_body() {
        let server = fake::FakeServer::start(|s| match s.method.as_str() {
            "POST" => (200, "{\"ok\":1}".into()),
            _ => (400, "bad".into()),
        });
        let http = LocalHttp::default();
        let r = http
            .call(
                Method::Post,
                &format!("{}/x", server.base()),
                Some(&serde_json::json!({"a": 1})),
            )
            .expect("post");
        assert_eq!(r.status, 200);
        assert_eq!(r.json().expect("json"), serde_json::json!({"ok": 1}));
        let r = http
            .call(Method::Delete, &format!("{}/y", server.base()), None)
            .expect("delete");
        assert_eq!((r.status, r.body.as_str()), (400, "bad"));
        let seen = server.seen();
        assert_eq!(seen[0].path, "/x");
        assert_eq!(seen[0].body, serde_json::json!({"a": 1}));
        assert_eq!(seen[1].method, "DELETE");
    }

    #[test]
    fn loopback_rule() {
        for ok in [
            "http://localhost:54235/razer/chromasdk",
            "http://127.0.0.1:51234",
            "127.0.0.1:51234",
            "http://[::1]:80/x",
            "LocalHost:1",
        ] {
            assert!(require_loopback(ok).is_ok(), "{ok}");
        }
        for bad in [
            "http://192.168.1.10:54235/",
            "http://localhost.evil.com/",
            "http://user@127.0.0.1/",
            "http://127.0.0.2/",
            "http://[::2]:80/",
            "http://127.0.0.1:80x/",
            "",
            "http://[::1]x/",
        ] {
            assert!(require_loopback(bad).is_err(), "{bad}");
        }
    }
}
