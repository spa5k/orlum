// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! `[on_exit]`: what devices do when the engine shuts down.

use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

use orlum_core::{DeviceId, Error, Result};
use orlum_proto::types::Warning;

use super::field::{WithHint, parsed, table, unknown, warning};

/// What a device does when the engine shuts down.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum OnExit {
    /// Leave the device as it is.
    #[default]
    Keep,
    /// Turn the device off (black frame or "Off" mode).
    Off,
    /// Switch to the named hardware mode.
    Mode(String),
}

impl fmt::Display for OnExit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Keep => f.write_str("keep"),
            Self::Off => f.write_str("off"),
            Self::Mode(name) => write!(f, "mode:{name}"),
        }
    }
}

impl FromStr for OnExit {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self> {
        match s.trim() {
            "keep" => Ok(Self::Keep),
            "off" => Ok(Self::Off),
            other => match other.strip_prefix("mode:") {
                Some(name) if !name.trim().is_empty() => Ok(Self::Mode(name.trim().to_owned())),
                _ => Err(
                    Error::invalid_params(format!("invalid on-exit behavior '{s}'"))
                        .with_hint("Valid values: keep, off, mode:<name>."),
                ),
            },
        }
    }
}

/// `[on_exit]`: default behavior plus per-device overrides.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OnExitConfig {
    pub default: OnExit,
    pub devices: BTreeMap<DeviceId, OnExit>,
}

impl OnExitConfig {
    /// Effective on-exit behavior for one device.
    pub fn for_device(&self, id: &DeviceId) -> &OnExit {
        self.devices.get(id).unwrap_or(&self.default)
    }
}

const BEHAVIORS: &str = "one of keep, off, mode:<name>";

pub(super) fn load(value: &toml::Value, out: &mut OnExitConfig, warnings: &mut Vec<Warning>) {
    let Some(t) = table("on_exit", value, warnings) else {
        return;
    };
    for (k, v) in t {
        match k.as_str() {
            "default" => {
                if let Some(b) = parsed("on_exit.default", v, BEHAVIORS, "keep", warnings) {
                    out.default = b;
                }
            }
            "devices" => {
                let Some(devices) = table("on_exit.devices", v, warnings) else {
                    continue;
                };
                for (id, behavior) in devices {
                    let key = format!("on_exit.devices.\"{id}\"");
                    let Ok(device_id) = DeviceId::from_str(id) else {
                        warnings.push(
                            warning(
                                "config_invalid",
                                format!("{key}: '{id}' is not a valid device id; entry ignored"),
                            )
                            .with_hint("Device ids look like virtual:0000:0001:strip0."),
                        );
                        continue;
                    };
                    if let Some(b) =
                        parsed(&key, behavior, BEHAVIORS, "the [on_exit] default", warnings)
                    {
                        out.devices.insert(device_id, b);
                    }
                }
            }
            _ => warnings.push(unknown(&format!("on_exit.{k}"))),
        }
    }
}
