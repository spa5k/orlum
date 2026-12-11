// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! The `[effects]` section of `config.toml`: `fps` (1-240, default 60) and `layout_order`.

use std::sync::Arc;

use lightsmith_core::DeviceId;
use lightsmith_engine::EngineConfig;
use lightsmith_proto::types::Warning;

use crate::EffectHost;

/// Default software-effect frame rate.
pub const DEFAULT_FPS: u32 = 60;

/// Build the effect host from `[effects]`. Invalid values fall back to their defaults and are
/// reported as `config_invalid` warnings.
pub fn host_from_config(config: &EngineConfig) -> (Arc<EffectHost>, Vec<Warning>) {
    let mut warnings = Vec::new();
    let mut warn = |message: String| {
        warnings.push(Warning {
            code: "config_invalid".to_owned(),
            message,
            hint: None,
        });
    };
    let mut fps = DEFAULT_FPS;
    let mut order = Vec::new();
    if let Some(section) = config.section("effects") {
        match section.get("fps") {
            None => {}
            Some(v) => match v.as_integer() {
                Some(n) if (1..=240).contains(&n) => fps = n as u32,
                _ => warn(format!(
                    "[effects] fps must be an integer from 1 to 240; using {DEFAULT_FPS}"
                )),
            },
        }
        match section.get("layout_order") {
            None => {}
            Some(toml::Value::Array(items)) => {
                for item in items {
                    match item.as_str().map(str::parse::<DeviceId>) {
                        Some(Ok(id)) => order.push(id),
                        _ => warn(format!(
                            "[effects] layout_order entry {item} is not a device id; ignored"
                        )),
                    }
                }
            }
            Some(_) => warn("[effects] layout_order must be a list of device ids".to_owned()),
        }
    }
    (EffectHost::new(fps, order), warnings)
}
