// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! `[gigabyte_gpu]`: the experimental Gigabyte graphics-card lighting driver.

use orlum_drivers::gpu_i2c::gigabyte::{LayoutChoice, LayoutOverrides};
use orlum_drivers::gpu_i2c::parse_subsystem;
use orlum_proto::types::Warning;

use super::field::{WithHint, invalid, table, unknown, warning};

/// `[gigabyte_gpu]`: the experimental Gigabyte graphics-card lighting driver.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GigabyteGpuConfig {
    /// `[gigabyte_gpu.layout]`: `"<svid>:<ssid>" = "<layout>"`, valid entries only.
    pub layouts: LayoutOverrides,
}

pub(super) fn load(value: &toml::Value, out: &mut GigabyteGpuConfig, warnings: &mut Vec<Warning>) {
    let Some(t) = table("gigabyte_gpu", value, warnings) else {
        return;
    };
    for (k, v) in t {
        if k != "layout" {
            warnings.push(unknown(&format!("gigabyte_gpu.{k}")));
            continue;
        }
        let Some(layouts) = table("gigabyte_gpu.layout", v, warnings) else {
            continue;
        };
        for (sub, layout) in layouts {
            let key = format!("gigabyte_gpu.layout.\"{sub}\"");
            let Ok(id) = parse_subsystem(sub) else {
                warnings.push(
                    warning(
                        "config_invalid",
                        format!("{key}: not a PCI subsystem id; entry ignored"),
                    )
                    .with_hint(
                        "Keys are subsystem ids such as \"1458:4183\" (see the GPU's model).",
                    ),
                );
                continue;
            };
            match layout.as_str().and_then(LayoutChoice::from_name) {
                Some(choice) => {
                    out.layouts.insert(id, choice);
                }
                None => warnings.push(
                    invalid(&key, layout, "a layout name", "the built-in layout")
                        .with_hint(&format!("Layouts: {}.", LayoutChoice::names())),
                ),
            }
        }
    }
}
