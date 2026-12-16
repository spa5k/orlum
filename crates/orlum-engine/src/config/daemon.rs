// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! `[daemon]`: daemon host settings.

use orlum_proto::types::Warning;

use super::field::{string, table, unknown};

/// `[daemon]`: daemon host settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DaemonConfig {
    /// Default log filter (overridden by `--log-level` and `ORLUM_LOG`).
    pub log_level: String,
}

impl Default for DaemonConfig {
    fn default() -> Self {
        Self {
            log_level: "info".to_owned(),
        }
    }
}

pub(super) fn load(value: &toml::Value, out: &mut DaemonConfig, warnings: &mut Vec<Warning>) {
    let Some(t) = table("daemon", value, warnings) else {
        return;
    };
    for (k, v) in t {
        match k.as_str() {
            "log_level" => {
                if let Some(s) = string(
                    "daemon.log_level",
                    v,
                    "a log filter string",
                    "info",
                    warnings,
                ) {
                    out.log_level = s;
                }
            }
            _ => warnings.push(unknown(&format!("daemon.{k}"))),
        }
    }
}
