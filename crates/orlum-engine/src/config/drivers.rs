// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! `[drivers]`: which drivers may open devices (add-broad-device-support design D2).

use orlum_proto::types::Warning;

use super::field::{boolean, string_list, table, unknown};

/// `[drivers]`: which drivers may open devices (add-broad-device-support design D2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriversSection {
    /// Allow every experimental driver. On by default.
    pub experimental: bool,
    /// Experimental drivers allowed by name.
    pub enable: Vec<String>,
    /// Drivers never used (verified ones too). Wins over `enable`.
    pub disable: Vec<String>,
    /// Load protocol packs from `<data_root>\protocols\*.toml`. On by default.
    pub user_packs: bool,
}

impl Default for DriversSection {
    fn default() -> Self {
        Self {
            experimental: true,
            enable: Vec::new(),
            disable: Vec::new(),
            user_packs: true,
        }
    }
}

impl DriversSection {
    /// The driver gate the buses apply.
    pub fn gate(&self) -> orlum_drivers::DriverGate {
        orlum_drivers::DriverGate {
            experimental: self.experimental,
            enable: self.enable.iter().cloned().collect(),
            disable: self.disable.iter().cloned().collect(),
        }
    }
}

pub(super) fn load(value: &toml::Value, out: &mut DriversSection, warnings: &mut Vec<Warning>) {
    let Some(t) = table("drivers", value, warnings) else {
        return;
    };
    // A bad list leaves no names (the default); empty names are dropped.
    let names = |key: &str, v: &toml::Value, warnings: &mut Vec<Warning>| -> Vec<String> {
        string_list(key, v, "an array of driver names", "none", warnings)
            .unwrap_or_default()
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect()
    };
    for (k, v) in t {
        match k.as_str() {
            "experimental" => {
                if let Some(b) = boolean("drivers.experimental", v, true, warnings) {
                    out.experimental = b;
                }
            }
            "user_packs" => {
                if let Some(b) = boolean("drivers.user_packs", v, true, warnings) {
                    out.user_packs = b;
                }
            }
            "enable" => out.enable = names("drivers.enable", v, warnings),
            "disable" => out.disable = names("drivers.disable", v, warnings),
            _ => warnings.push(unknown(&format!("drivers.{k}"))),
        }
    }
}
