// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! `[sensors]`: the read-only `os` bus (add-device-capabilities design D10).

use orlum_proto::types::Warning;

use super::field::{WithHint, boolean, invalid, table, unknown, warning};

/// Default `[sensors] interval_ms`.
pub const SENSORS_DEFAULT_INTERVAL_MS: u64 = 2000;
/// Floor for `[sensors] interval_ms`.
pub const SENSORS_MIN_INTERVAL_MS: u64 = 1000;

/// `[sensors]`: the read-only `os` bus (add-device-capabilities design D10).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SensorsConfig {
    /// `enabled` as written; `None` when absent. Absent means on, except in a named test
    /// instance, which scans the `os` bus only when `enabled = true` is written explicitly.
    pub enabled: Option<bool>,
    /// Read NVIDIA GPUs through the system's NVML library.
    pub nvml: bool,
    /// Look for NVIDIA illumination zones through the system's NVAPI library (experimental
    /// driver `nvapi_illum`; also needs `[drivers]` to allow it).
    pub nvapi: bool,
    /// Look for AMD GPUs through the system's ADLX library (experimental driver `adlx`; also
    /// needs `[drivers]` to allow `adlx` or a GPU I2C lighting driver).
    pub adlx: bool,
    /// Sensor poll interval in milliseconds (at least 1000).
    pub interval_ms: u64,
}

impl Default for SensorsConfig {
    fn default() -> Self {
        Self {
            enabled: None,
            nvml: true,
            nvapi: true,
            adlx: true,
            interval_ms: SENSORS_DEFAULT_INTERVAL_MS,
        }
    }
}

impl SensorsConfig {
    /// Whether the `os` bus is scanned (`named_instance`: a `ORLUM_INSTANCE` test run).
    pub fn is_enabled(&self, named_instance: bool) -> bool {
        self.enabled.unwrap_or(!named_instance)
    }
}

pub(super) fn load(value: &toml::Value, out: &mut SensorsConfig, warnings: &mut Vec<Warning>) {
    let Some(t) = table("sensors", value, warnings) else {
        return;
    };
    for (k, v) in t {
        let flag = match k.as_str() {
            "enabled" => {
                if let Some(b) = boolean("sensors.enabled", v, true, warnings) {
                    out.enabled = Some(b);
                }
                continue;
            }
            "nvml" => &mut out.nvml,
            "nvapi" => &mut out.nvapi,
            "adlx" => &mut out.adlx,
            "interval_ms" => {
                load_interval(v, out, warnings);
                continue;
            }
            _ => {
                warnings.push(unknown(&format!("sensors.{k}")));
                continue;
            }
        };
        if let Some(b) = boolean(&format!("sensors.{k}"), v, true, warnings) {
            *flag = b;
        }
    }
}

/// `interval_ms`: below the floor is raised to it (with a warning), not reset.
fn load_interval(v: &toml::Value, out: &mut SensorsConfig, warnings: &mut Vec<Warning>) {
    match v.as_integer().and_then(|n| u64::try_from(n).ok()) {
        Some(n) if n >= SENSORS_MIN_INTERVAL_MS => out.interval_ms = n,
        Some(n) => {
            out.interval_ms = SENSORS_MIN_INTERVAL_MS;
            warnings.push(
                warning(
                    "config_invalid",
                    format!(
                        "sensors.interval_ms: {n} is below the minimum {SENSORS_MIN_INTERVAL_MS}; using {SENSORS_MIN_INTERVAL_MS}"
                    ),
                )
                .with_hint("Set [sensors] interval_ms to 1000 or more."),
            );
        }
        None => warnings.push(invalid(
            "sensors.interval_ms",
            v,
            "a whole number of milliseconds",
            &SENSORS_DEFAULT_INTERVAL_MS.to_string(),
        )),
    }
}
