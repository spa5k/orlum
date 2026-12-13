// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! The loopback rule for HTTP bridges (design D6): the Chroma session URI and the GameSense
//! address must name `localhost`, `127.0.0.1` or `::1`, otherwise the bridge reports
//! `error` and sends nothing.

use lightsmith_core::{Error, Result};

/// Whether `host` (a URI host part, with or without `[...]` around an IPv6 address) is
/// `localhost`, `127.0.0.1` or `::1`. Nothing is resolved: other loopback spellings
/// (`127.0.0.2`, `0:0::1`, `LOCALHOST.`) are refused as well, on purpose.
pub fn is_loopback_host(host: &str) -> bool {
    let h = host
        .strip_prefix('[')
        .and_then(|h| h.strip_suffix(']'))
        .unwrap_or(host);
    h.eq_ignore_ascii_case("localhost") || h == "127.0.0.1" || h == "::1"
}

/// The host part of an `http://` URI, or of a bare `host:port` address as GameSense writes
/// it in `coreProps.json`. `None` when it cannot be parsed or carries user info.
pub fn host_of(address: &str) -> Option<&str> {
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
pub fn require_loopback(address: &str) -> Result<()> {
    match host_of(address) {
        Some(h) if is_loopback_host(h) => Ok(()),
        _ => Err(Error::invalid_params(
            "the vendor application named an address that is not on this computer; nothing was sent",
        )
        .with_reason("not_loopback")
        .with_hint("Restart the vendor application. Lightsmith talks to vendor SDKs on this computer only.")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
