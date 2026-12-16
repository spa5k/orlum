// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! `[buses]`: which driver buses are scanned.

use orlum_proto::types::Warning;

use super::field::{boolean, table, unknown};

/// `[buses]`: which driver buses are scanned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BusesConfig {
    pub r#virtual: bool,
    pub hid: bool,
    pub wled: bool,
}

impl Default for BusesConfig {
    fn default() -> Self {
        Self {
            r#virtual: false,
            hid: true,
            wled: true,
        }
    }
}

pub(super) fn load(value: &toml::Value, out: &mut BusesConfig, warnings: &mut Vec<Warning>) {
    let Some(t) = table("buses", value, warnings) else {
        return;
    };
    for (k, v) in t {
        let (slot, default) = match k.as_str() {
            "virtual" => (&mut out.r#virtual, false),
            "hid" => (&mut out.hid, true),
            "wled" => (&mut out.wled, true),
            _ => {
                warnings.push(unknown(&format!("buses.{k}")));
                continue;
            }
        };
        if let Some(b) = boolean(&format!("buses.{k}"), v, default, warnings) {
            *slot = b;
        }
    }
}
