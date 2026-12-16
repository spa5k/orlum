// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! `[rongyuan]`: per-VID:PID colour-source flag overrides for `rongyuan_keyboard`.

use orlum_drivers::hid::rongyuan::{RongyuanConfig, parse_vid_pid};
use orlum_proto::types::Warning;

use super::field::{WithHint, array, table, unknown, warning};

pub(super) fn load(value: &toml::Value, out: &mut RongyuanConfig, warnings: &mut Vec<Warning>) {
    let Some(t) = table("rongyuan", value, warnings) else {
        return;
    };
    for (k, v) in t {
        if k != "swap_color_flag" {
            warnings.push(unknown(&format!("rongyuan.{k}")));
            continue;
        }
        let Some(entries) = array(
            "rongyuan.swap_color_flag",
            v,
            "an array of \"vid:pid\" strings",
            "[]",
            warnings,
        ) else {
            continue;
        };
        for (i, entry) in entries.iter().enumerate() {
            let key = format!("rongyuan.swap_color_flag[{i}]");
            match entry.as_str().map(parse_vid_pid) {
                Some(Ok(vp)) => {
                    out.swap_color_flag.insert(vp);
                }
                _ => warnings.push(
                    warning(
                        "config_invalid",
                        format!("{key}: not a USB \"vid:pid\" string; entry ignored"),
                    )
                    .with_hint("Write entries as \"<vid>:<pid>\" in hex, e.g. \"3151:4015\"."),
                ),
            }
        }
    }
}
