// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! `[virtual]`: the virtual devices, read with the driver's own serde shape.

use orlum_drivers::virt::VirtualConfig;
use orlum_proto::types::Warning;
use serde::Deserialize;

use super::field::{table, warning};

pub(super) fn load(value: &toml::Value, out: &mut VirtualConfig, warnings: &mut Vec<Warning>) {
    if table("virtual", value, warnings).is_none() {
        return;
    }
    match VirtualConfig::deserialize(value.clone()) {
        Ok(cfg) => match cfg.validate() {
            Ok(()) => *out = cfg,
            Err(err) => warnings.push(warning(
                "config_invalid",
                format!(
                    "virtual: {}; using the default virtual configuration",
                    err.message()
                ),
            )),
        },
        Err(err) => warnings.push(warning(
            "config_invalid",
            format!(
                "virtual: {}; using the default virtual configuration",
                err.to_string().trim()
            ),
        )),
    }
}
