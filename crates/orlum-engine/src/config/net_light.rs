// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! `[govee]`, `[elgato]`, `[nanoleaf]` (add-broad-device-support D9) and the LAN light
//! sections `[lifx]`, `[wiz]`, `[yeelight]`, `[kasa]`, `[twinkly]`
//! (add-native-drivers-round-3 D5): one shape for all of them.

use orlum_drivers::net::lights::{NetLightConfig, NetLightDeviceConfig};
use orlum_proto::types::Warning;

use super::field::{array, boolean, required_host, string, table, unknown};

pub(super) fn load(
    section: &str,
    value: &toml::Value,
    out: &mut NetLightConfig,
    warnings: &mut Vec<Warning>,
) {
    let Some(t) = table(section, value, warnings) else {
        return;
    };
    for (k, v) in t {
        match k.as_str() {
            "enabled" => {
                if let Some(b) = boolean(&format!("{section}.enabled"), v, false, warnings) {
                    out.enabled = b;
                }
            }
            "discovery" => {
                if let Some(b) = boolean(&format!("{section}.discovery"), v, true, warnings) {
                    out.discovery = b;
                }
            }
            "device" => {
                let key = format!("{section}.device");
                let Some(entries) = array(&key, v, "an array of tables", "none", warnings) else {
                    continue;
                };
                for (i, entry) in entries.iter().enumerate() {
                    if let Some(d) = load_device(section, i, entry, warnings) {
                        out.device.push(d);
                    }
                }
            }
            _ => warnings.push(unknown(&format!("{section}.{k}"))),
        }
    }
}

fn load_device(
    section: &str,
    index: usize,
    value: &toml::Value,
    warnings: &mut Vec<Warning>,
) -> Option<NetLightDeviceConfig> {
    let key = format!("{section}.device[{index}]");
    let t = table(&key, value, warnings)?;
    let host = required_host(&key, &format!("{section}.device"), t, warnings)?;
    let mut d = NetLightDeviceConfig {
        host,
        name: None,
        token: None,
    };
    for (k, v) in t {
        match k.as_str() {
            "host" => {}
            "name" => {
                if let Some(n) = string(&format!("{key}.name"), v, "a string", "none", warnings) {
                    d.name = Some(n);
                }
            }
            "token" if section == "nanoleaf" => {
                let token_key = format!("{key}.token");
                if let Some(s) = string(&token_key, v, "a non-empty string", "none", warnings) {
                    d.token = Some(s);
                }
            }
            _ => warnings.push(unknown(&format!("{key}.{k}"))),
        }
    }
    Some(d)
}
