// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! Map `lightsmith_core::Error` to an `isError` tool result with per-code default hints.

use lightsmith_core::{Error, ErrorCode};
use serde_json::{Map, Value, json};

use crate::text::{COLOR_HINT, SELECTOR_HINT};

/// What the failing call was about, to pick a fitting default hint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Topic {
    General,
    Color,
    Effect,
    Profile,
}

pub const DAEMON_UNAVAILABLE_HINT: &str = "The Lightsmith service is not running. Ask the user to start it with `lightsmithd start` or install it with `lightsmithd install` (both from an elevated prompt), or to run `lightsmith mcp --standalone` on a machine without the service. Developers can run `lightsmithd run`.";

pub const UNTRUSTED_SERVER_HINT: &str = "The Lightsmith pipe is served by a process that is neither the Lightsmith service nor the current user, so nothing was sent to it. Ask the user to check for a rogue process and reinstall the service (`lightsmithd install --force` from an elevated prompt).";

/// Build the JSON error object `{"ok":false,"error":{code,message,hint,...}}`.
///
/// `extra_hint` (computed by the tool, e.g. the list of profiles) wins over the error's own hint,
/// which wins over the per-code default.
pub fn error_json(err: &Error, topic: Topic, extra_hint: Option<String>) -> Value {
    let code = err.code();
    // The CLI's usage code maps to invalid_params for agents (same exit code).
    let wire_code = if code == ErrorCode::Usage {
        ErrorCode::InvalidParams
    } else {
        code
    };
    let hint = extra_hint.unwrap_or_else(|| hint_for(err, topic));
    let mut obj = Map::new();
    obj.insert("code".into(), json!(wire_code.as_str()));
    obj.insert("message".into(), json!(err.message()));
    obj.insert("hint".into(), json!(hint));
    if let Some(reason) = err.reason() {
        obj.insert("reason".into(), json!(reason));
    }
    json!({ "ok": false, "error": Value::Object(obj) })
}

fn is_selector_error(err: &Error) -> bool {
    err.message().starts_with("selector")
}

fn hint_for(err: &Error, topic: Topic) -> String {
    let own = err.hint().map(str::to_owned);
    match err.code() {
        ErrorCode::DaemonUnavailable => match err.reason() {
            Some("timeout") => "The Lightsmith service is not responding (no answer within 5 seconds). Retry shortly; if it persists, ask the user to restart it with `lightsmithd stop` and `lightsmithd start` from an elevated prompt.".to_owned(),
            Some("busy") => own.unwrap_or_else(|| "The service is busy; retry in a moment.".into()),
            _ => DAEMON_UNAVAILABLE_HINT.to_owned(),
        },
        ErrorCode::PermissionDenied if err.reason() == Some("untrusted_server") => {
            UNTRUSTED_SERVER_HINT.to_owned()
        }
        ErrorCode::PermissionDenied => own.unwrap_or_else(|| {
            "The service refused this request for the current user; it is not something an agent can fix.".into()
        }),
        ErrorCode::InvalidParams | ErrorCode::Usage if is_selector_error(err) => match own {
            Some(h) if h.contains("kind:") && h.starts_with("Did you mean") => {
                format!("{h} {SELECTOR_HINT}")
            }
            _ => SELECTOR_HINT.to_owned(),
        },
        ErrorCode::InvalidParams | ErrorCode::Usage => own.unwrap_or_else(|| match topic {
            Topic::Color => COLOR_HINT.to_owned(),
            Topic::Profile => {
                "Profile names are 1-64 characters from a-z, 0-9, '-' and '_', starting with a letter or digit.".into()
            }
            Topic::Effect => {
                "Check the effect's parameters, ranges and defaults in the apply_effect description.".into()
            }
            Topic::General => "Check the arguments against the tool description.".into(),
        }),
        ErrorCode::NotFound if is_selector_error(err) => {
            "No device matched. Call list_devices for valid ids, names and kinds, then retry.".into()
        }
        ErrorCode::NotFound => own.unwrap_or_else(|| match topic {
            Topic::Profile => "Call load_profile with an existing profile name.".into(),
            _ => "Call list_devices for valid device ids and names.".into(),
        }),
        ErrorCode::AlreadyExists => {
            "A profile with this name already exists. Retry with `overwrite: true` only if the user agreed to replace it, otherwise pick another name.".into()
        }
        ErrorCode::RateLimited => own.unwrap_or_else(|| {
            "Too many lighting changes; wait and batch targets with comma-separated selectors.".into()
        }),
        ErrorCode::DeviceIo => own.unwrap_or_else(|| {
            "Writing to the device failed. Call list_devices to check its status and hint; it may be unplugged or in use by other software.".into()
        }),
        ErrorCode::OwnershipConflict => own.unwrap_or_else(|| {
            "Another Lightsmith instance owns the hardware. Use the Lightsmith service instead of standalone mode.".into()
        }),
        ErrorCode::Unsupported => own.unwrap_or_else(|| {
            "This device or service does not support the request. Call list_devices to check device capabilities.".into()
        }),
        ErrorCode::Internal => own.unwrap_or_else(|| {
            "An internal error occurred in Lightsmith. Retry once; if it persists, ask the user to check the Lightsmith logs.".into()
        }),
    }
}
