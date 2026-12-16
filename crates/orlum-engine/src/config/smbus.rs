// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! `[smbus]`: the experimental SMBus (DRAM / motherboard) bus through PawnIO.

use std::path::PathBuf;

use orlum_drivers::smbus::SmbusConfig;
use orlum_proto::types::Warning;

use super::field::{boolean, invalid, table, unknown};

/// `[smbus]`: `enabled`, `allow_remap`, `piix4_aux_port` (all default false) and
/// `module_dirs` (absolute folders holding the PawnIO SMBus module files).
pub(super) fn load(value: &toml::Value, out: &mut SmbusConfig, warnings: &mut Vec<Warning>) {
    let Some(t) = table("smbus", value, warnings) else {
        return;
    };
    for (k, v) in t {
        let flag = match k.as_str() {
            "enabled" => &mut out.enabled,
            "allow_remap" => &mut out.allow_remap,
            "piix4_aux_port" => &mut out.piix4_aux_port,
            "module_dirs" => {
                load_module_dirs(v, out, warnings);
                continue;
            }
            _ => {
                warnings.push(unknown(&format!("smbus.{k}")));
                continue;
            }
        };
        if let Some(b) = boolean(&format!("smbus.{k}"), v, false, warnings) {
            *flag = b;
        }
    }
}

/// `module_dirs`: every entry must be an absolute path, or the whole list is rejected.
fn load_module_dirs(v: &toml::Value, out: &mut SmbusConfig, warnings: &mut Vec<Warning>) {
    let dirs: Option<Vec<PathBuf>> = v.as_array().and_then(|a| {
        a.iter()
            .map(|d| d.as_str().map(PathBuf::from).filter(|p| p.is_absolute()))
            .collect()
    });
    match dirs {
        Some(d) => out.module_dirs = d,
        None => warnings.push(invalid(
            "smbus.module_dirs",
            v,
            "an array of absolute folder paths",
            "[]",
        )),
    }
}
