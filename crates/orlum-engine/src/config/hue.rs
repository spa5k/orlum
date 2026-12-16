// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! `[hue]`: Philips Hue bridges (add-smbus-gpu-hue-devices).

use orlum_drivers::net::hue::{HueBridgeConfig, HueConfig};
use orlum_proto::types::Warning;

use super::field::{array, boolean, required_host, table, unknown};

/// `[hue]` as documented. `HueConfig`'s derived `Default` gives `discovery = false`, which
/// is not the documented default; the key store folder is set by the engine.
pub(super) fn default_hue() -> HueConfig {
    HueConfig {
        enabled: false,
        discovery: true,
        bridges: Vec::new(),
        store_dir: std::path::PathBuf::default(),
    }
}

pub(super) fn load(value: &toml::Value, out: &mut HueConfig, warnings: &mut Vec<Warning>) {
    let Some(t) = table("hue", value, warnings) else {
        return;
    };
    for (k, v) in t {
        match k.as_str() {
            "enabled" => {
                if let Some(b) = boolean("hue.enabled", v, false, warnings) {
                    out.enabled = b;
                }
            }
            "discovery" => {
                if let Some(b) = boolean("hue.discovery", v, true, warnings) {
                    out.discovery = b;
                }
            }
            "bridge" => {
                let Some(entries) = array("hue.bridge", v, "an array of tables", "none", warnings)
                else {
                    continue;
                };
                for (i, entry) in entries.iter().enumerate() {
                    if let Some(b) = load_bridge(i, entry, warnings) {
                        out.bridges.push(b);
                    }
                }
            }
            _ => warnings.push(unknown(&format!("hue.{k}"))),
        }
    }
}

fn load_bridge(
    index: usize,
    value: &toml::Value,
    warnings: &mut Vec<Warning>,
) -> Option<HueBridgeConfig> {
    let key = format!("hue.bridge[{index}]");
    let t = table(&key, value, warnings)?;
    let host = required_host(&key, "hue.bridge", t, warnings)?;
    for k in t.keys() {
        if k != "host" {
            warnings.push(unknown(&format!("{key}.{k}")));
        }
    }
    Some(HueBridgeConfig { host })
}
