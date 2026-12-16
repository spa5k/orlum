// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! `[hid]`: the HID bus (also kept raw for [`super::EngineConfig::section`]).

use orlum_drivers::hid::HidConfig;
use orlum_proto::types::Warning;

use super::field::{integer, table, unknown};

pub(super) fn load(value: &toml::Value, out: &mut HidConfig, warnings: &mut Vec<Warning>) {
    let Some(t) = table("hid", value, warnings) else {
        return;
    };
    let default = HidConfig::default();
    for (k, v) in t {
        match k.as_str() {
            "debounce_ms" => {
                if let Some(n) = integer(
                    "hid.debounce_ms",
                    v,
                    "a non-negative integer",
                    &default.debounce_ms.to_string(),
                    |_: &u64| true,
                    warnings,
                ) {
                    out.debounce_ms = n;
                }
            }
            "msi_mysticlight" => {
                let Some(zones) = table("hid.msi_mysticlight", v, warnings) else {
                    continue;
                };
                for (zone, n) in zones {
                    if let Some(n) = integer(
                        &format!("hid.msi_mysticlight.{zone}"),
                        n,
                        "an LED count from 0 to 240",
                        "the count read from the controller",
                        |n: &usize| *n <= 240,
                        warnings,
                    ) {
                        out.msi_mysticlight.insert(zone.clone(), n);
                    }
                }
            }
            _ => warnings.push(unknown(&format!("hid.{k}"))),
        }
    }
}
