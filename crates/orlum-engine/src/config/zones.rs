// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! `[zones."<device-id>"]`: configured LED count per zone (zone-resize D2).

use std::collections::BTreeMap;

use orlum_proto::types::Warning;

use super::field::{integer, table};

/// `[zones."<device-id>"]` tables: device id (as written, unknown ids kept) to zone name
/// to LED count. Counts are kept as written; the engine clamps them to the zone's range.
pub type ZonesConfig = BTreeMap<String, BTreeMap<String, usize>>;

pub(super) fn load(value: &toml::Value, out: &mut ZonesConfig, warnings: &mut Vec<Warning>) {
    let Some(t) = table("zones", value, warnings) else {
        return;
    };
    for (id, zones) in t {
        let key = format!("zones.\"{id}\"");
        let Some(zones) = table(&key, zones, warnings) else {
            continue;
        };
        let entry = out.entry(id.clone()).or_default();
        for (zone, n) in zones {
            if let Some(n) = integer(
                &format!("{key}.\"{zone}\""),
                n,
                "a non-negative LED count",
                "the driver default",
                |_: &usize| true,
                warnings,
            ) {
                entry.insert(zone.clone(), n);
            }
        }
    }
}
