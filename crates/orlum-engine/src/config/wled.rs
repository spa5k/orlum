// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! `[wled]`: WLED discovery and static devices (also kept raw for
//! [`super::EngineConfig::section`]).

use orlum_drivers::net::{WledConfig, WledDeviceConfig};
use orlum_proto::types::Warning;

use super::field::{array, boolean, integer, required_host, string, table, unknown};

pub(super) fn load(value: &toml::Value, out: &mut WledConfig, warnings: &mut Vec<Warning>) {
    let Some(t) = table("wled", value, warnings) else {
        return;
    };
    for (k, v) in t {
        match k.as_str() {
            "discovery" => {
                if let Some(b) = boolean("wled.discovery", v, true, warnings) {
                    out.discovery = b;
                }
            }
            "device" => {
                let Some(entries) = array("wled.device", v, "an array of tables", "none", warnings)
                else {
                    continue;
                };
                for (i, entry) in entries.iter().enumerate() {
                    if let Some(d) = load_device(i, entry, warnings) {
                        out.device.push(d);
                    }
                }
            }
            _ => warnings.push(unknown(&format!("wled.{k}"))),
        }
    }
}

fn load_device(
    index: usize,
    value: &toml::Value,
    warnings: &mut Vec<Warning>,
) -> Option<WledDeviceConfig> {
    let key = format!("wled.device[{index}]");
    let t = table(&key, value, warnings)?;
    let host = required_host(&key, "wled.device", t, warnings)?;
    let mut d = WledDeviceConfig {
        host,
        name: None,
        keepalive_ms: None,
    };
    for (k, v) in t {
        match k.as_str() {
            "host" => {}
            "name" => {
                if let Some(n) = string(&format!("{key}.name"), v, "a string", "none", warnings) {
                    d.name = Some(n);
                }
            }
            "keepalive_ms" => {
                if let Some(n) = integer(
                    &format!("{key}.keepalive_ms"),
                    v,
                    "a positive integer",
                    "the driver default",
                    |n: &u64| *n > 0,
                    warnings,
                ) {
                    d.keepalive_ms = Some(n);
                }
            }
            _ => warnings.push(unknown(&format!("{key}.{k}"))),
        }
    }
    Some(d)
}
