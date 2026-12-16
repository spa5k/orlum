// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! The `ureq` agent and HTTP status errors shared by the plain-HTTP light drivers (WLED,
//! Elgato, Nanoleaf, Twinkly).

use std::time::Duration;

use orlum_core::Error;

/// A blocking agent whose requests each take at most `timeout`. HTTP error statuses come
/// back as `ureq::Error::StatusCode`.
pub(crate) fn agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .build()
        .into()
}

/// `device_io`: "<what> returned HTTP status <code>".
pub(crate) fn status_error(what: &str, code: u16) -> Error {
    Error::device_io(format!("{what} returned HTTP status {code}"))
}

/// [`status_error`], except that 401 and 403 are `permission_denied` with reason
/// `access_denied`: "<what> refused the request (HTTP <code>)".
pub(crate) fn auth_status_error(what: &str, code: u16) -> Error {
    match code {
        401 | 403 => Error::permission_denied(format!("{what} refused the request (HTTP {code})"))
            .with_reason(orlum_core::reason::ACCESS_DENIED),
        _ => status_error(what, code),
    }
}
