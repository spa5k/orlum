// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! `daemon.*` wire types: client identity, `daemon.hello` and `daemon.status`.

use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

use orlum_core::{DeviceId, Error};
use serde::{Deserialize, Serialize};

/// Client category reported during `daemon.hello`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClientKind {
    Ui,
    Cli,
    Mcp,
    Other,
    /// The SDK bridge host (`orlum bridge run`, add-sdk-bridges).
    Bridge,
}

impl ClientKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ui => "ui",
            Self::Cli => "cli",
            Self::Mcp => "mcp",
            Self::Other => "other",
            Self::Bridge => "bridge",
        }
    }
}

impl fmt::Display for ClientKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for ClientKind {
    type Err = Error;

    fn from_str(s: &str) -> orlum_core::Result<Self> {
        match s {
            "ui" => Ok(Self::Ui),
            "cli" => Ok(Self::Cli),
            "mcp" => Ok(Self::Mcp),
            "other" => Ok(Self::Other),
            "bridge" => Ok(Self::Bridge),
            _ => Err(Error::invalid_params(format!("unknown client kind '{s}'"))
                .with_hint("Valid client kinds: ui, cli, mcp, other, bridge.")),
        }
    }
}

/// Validated client identity after `daemon.hello`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientInfo {
    pub name: String,
    pub kind: ClientKind,
    /// Daemon-assigned id of the connection (session) this client arrived on.
    #[serde(default)]
    pub connection: u64,
}

impl ClientInfo {
    /// Attribution string in `<kind>:<name>` form (e.g. `mcp:claude-code`).
    pub fn attribution(&self) -> String {
        format!("{}:{}", self.kind, self.name)
    }
}

/// Raw client identity in `daemon.hello` params before validation.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HelloClient {
    pub name: String,
    pub kind: String,
}

/// Parameters for `daemon.hello`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HelloParams {
    pub protocol: u32,
    pub client: HelloClient,
}

/// Result of `daemon.hello`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HelloResult {
    pub protocol: u32,
    pub daemon_version: String,
    pub capabilities: Vec<String>,
}

/// Parameters for `daemon.status`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatusParams {}

/// Device count summary in `daemon.status`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceCounts {
    pub total: u32,
    #[serde(default)]
    pub by_status: BTreeMap<String, u32>,
}

/// Connected client entry in `daemon.status`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectedClient {
    pub name: String,
    pub kind: ClientKind,
    pub connected_at: String,
}

/// Per-device attribution entry in `daemon.status`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LastChange {
    pub device_id: DeviceId,
    pub client: String,
    pub method: String,
    pub at: String,
}

/// Non-fatal daemon warning entry in `daemon.status`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Warning {
    pub code: String,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

/// Result of `daemon.status`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatusResult {
    pub daemon_version: String,
    pub protocol: u32,
    pub pid: u32,
    pub mode: String,
    pub started_at: String,
    pub uptime_s: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instance: Option<String>,
    pub data_dir: String,
    pub log_dir: String,
    pub scan: String,
    pub devices: DeviceCounts,
    #[serde(default)]
    pub clients: Vec<ConnectedClient>,
    #[serde(default)]
    pub last_changes: Vec<LastChange>,
    #[serde(default)]
    pub warnings: Vec<Warning>,
}
