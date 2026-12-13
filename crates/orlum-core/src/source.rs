// SPDX-License-Identifier: GPL-3.0-or-later
//! Desired-state `Source` model shared across IPC, `state.toml`, and profiles.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::color::Rgb;
use crate::device::DeviceInfo;
use crate::error::{Error, Result};
use crate::mode::ModeSettings;
use crate::params::ParamValue;

/// Desired lighting source for a managed device.
///
/// Serializes internally tagged by `kind` in snake_case across JSON and TOML.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Source {
    Off,
    Static {
        colors: Vec<Rgb>,
    },
    HardwareMode {
        mode_name: String,
        #[serde(default)]
        params: ModeSettings,
    },
    Effect {
        effect_id: String,
        #[serde(default)]
        params: BTreeMap<String, ParamValue>,
    },
    External,
}

impl Source {
    /// Validate this source against a concrete [`DeviceInfo`].
    pub fn validate(&self, device: &DeviceInfo) -> Result<()> {
        match self {
            Self::Off => Ok(()),
            Self::Static { colors } => {
                let expected = device.led_count();
                if colors.len() != 1 && colors.len() != expected {
                    return Err(Error::invalid_params(format!(
                        "static source for device '{}' requires 1 or {expected} colors, got {}",
                        device.id,
                        colors.len()
                    )));
                }
                Ok(())
            }
            Self::HardwareMode { mode_name, params } => {
                let (_, mode) = device.mode_by_name(mode_name)?;
                mode.params.validate(params)
            }
            Self::Effect { effect_id, .. } => {
                if effect_id.trim().is_empty() {
                    return Err(Error::invalid_params("effect_id cannot be empty"));
                }
                Ok(())
            }
            Self::External => Err(Error::unsupported(
                "external source is reserved and not supported in this version",
            )),
        }
    }
}
