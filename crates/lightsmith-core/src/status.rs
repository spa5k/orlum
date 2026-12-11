// SPDX-License-Identifier: GPL-3.0-or-later
//! Device availability status and wire status record.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize};

use crate::error::{Error, Result};

/// Operational status of a device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceStatus {
    #[default]
    Ok,
    Offline,
    Busy,
    AccessDenied,
    Unsupported,
    #[serde(other)]
    Error,
}

impl DeviceStatus {
    /// All known device statuses.
    pub const ALL: &'static [Self] = &[
        Self::Ok,
        Self::Offline,
        Self::Busy,
        Self::AccessDenied,
        Self::Unsupported,
        Self::Error,
    ];

    /// Snake_case wire string for this status.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Offline => "offline",
            Self::Busy => "busy",
            Self::AccessDenied => "access_denied",
            Self::Unsupported => "unsupported",
            Self::Error => "error",
        }
    }

    fn parse_known(s: &str) -> Option<Self> {
        match s {
            "ok" => Some(Self::Ok),
            "offline" => Some(Self::Offline),
            "busy" => Some(Self::Busy),
            "access_denied" => Some(Self::AccessDenied),
            "unsupported" => Some(Self::Unsupported),
            "error" => Some(Self::Error),
            _ => None,
        }
    }
}

impl fmt::Display for DeviceStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for DeviceStatus {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self> {
        Self::parse_known(s).ok_or_else(|| {
            Error::invalid_params(format!("unknown device status '{s}'")).with_hint(
                "Valid device statuses: ok, offline, busy, access_denied, unsupported, error.",
            )
        })
    }
}

/// Device status paired with an optional human-readable hint.
///
/// Deserialization is lenient: an unknown status string from a newer peer becomes
/// [`DeviceStatus::Error`] with the unrecognized status preserved in `hint` when no hint
/// was supplied.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct StatusInfo {
    pub status: DeviceStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

impl StatusInfo {
    pub fn new(status: DeviceStatus) -> Self {
        Self { status, hint: None }
    }

    pub fn ok() -> Self {
        Self::new(DeviceStatus::Ok)
    }

    pub fn with_hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }
}

impl<'de> Deserialize<'de> for StatusInfo {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct RawStatusInfo {
            status: String,
            #[serde(default)]
            hint: Option<String>,
        }

        let raw = RawStatusInfo::deserialize(deserializer)?;
        match DeviceStatus::parse_known(&raw.status) {
            Some(status) => Ok(Self {
                status,
                hint: raw.hint,
            }),
            None => Ok(Self {
                status: DeviceStatus::Error,
                hint: raw
                    .hint
                    .or_else(|| Some(format!("unknown status '{}'", raw.status))),
            }),
        }
    }
}
