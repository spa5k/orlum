// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! `[openrgb]`: the OpenRGB bridge (add-broad-device-support D7).

use orlum_drivers::net::openrgb::OpenRgbConfig;
use orlum_proto::types::Warning;

use super::field::{boolean, integer, string, table, unknown};

pub(super) fn load(value: &toml::Value, out: &mut OpenRgbConfig, warnings: &mut Vec<Warning>) {
    let Some(t) = table("openrgb", value, warnings) else {
        return;
    };
    let default = OpenRgbConfig::default();
    for (k, v) in t {
        match k.as_str() {
            "enabled" => {
                if let Some(b) = boolean("openrgb.enabled", v, false, warnings) {
                    out.enabled = b;
                }
            }
            "host" => {
                let expected = "a host name or IP address";
                if let Some(h) = string("openrgb.host", v, expected, &default.host, warnings) {
                    out.host = h;
                }
            }
            "port" => {
                if let Some(p) = integer(
                    "openrgb.port",
                    v,
                    "a port number from 1 to 65535",
                    &default.port.to_string(),
                    |p: &u16| *p > 0,
                    warnings,
                ) {
                    out.port = p;
                }
            }
            _ => warnings.push(unknown(&format!("openrgb.{k}"))),
        }
    }
}
