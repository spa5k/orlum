// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! PCI ids from ADLX getters and PnP hardware ids, and the I2C line names.

use super::*;
use crate::gpu_i2c::PciIds;

/// `"0x1002"`, `"1002"` → `0x1002`. At most four hex digits.
pub(super) fn parse_hex16(s: &str) -> Option<u16> {
    let s = s.trim();
    let s = s
        .strip_prefix("0x")
        .or_else(|| s.strip_prefix("0X"))
        .unwrap_or(s);
    if s.is_empty() || s.len() > 4 {
        return None;
    }
    u16::from_str_radix(s, 16).ok()
}

/// PCI ids from a Windows hardware id such as
/// `PCI\VEN_1002&DEV_7550&SUBSYS_E4891DA2&REV_C0` (`SUBSYS_` is subsystem device, then
/// subsystem vendor).
pub(super) fn ids_from_hardware_id(
    pnp: &str,
) -> (Option<u16>, Option<u16>, Option<u16>, Option<u16>) {
    let up = pnp.to_ascii_uppercase();
    let field = |key: &str, skip: usize| -> Option<u16> {
        let at = up.find(key)? + key.len() + skip;
        up.get(at..at + 4)
            .and_then(|h| u16::from_str_radix(h, 16).ok())
    };
    (
        field("VEN_", 0),
        field("DEV_", 0),
        field("SUBSYS_", 4),
        field("SUBSYS_", 0),
    )
}

/// The hardware-id part of a PnP string (up to the instance path), for display.
pub(super) fn hardware_id(pnp: &str) -> String {
    pnp.split('\\').take(2).collect::<Vec<_>>().join("\\")
}

/// Merge the id getters with the PnP fallback; `None` without vendor and device.
pub(super) fn merge_ids(
    getters: [Option<u16>; 4],
    pnp: (Option<u16>, Option<u16>, Option<u16>, Option<u16>),
) -> Option<PciIds> {
    Some(PciIds {
        vendor: getters[0].or(pnp.0)?,
        device: getters[1].or(pnp.1)?,
        subsystem_vendor: getters[2].or(pnp.2).unwrap_or(0),
        subsystem_device: getters[3].or(pnp.3).unwrap_or(0),
    })
}

/// Human-readable name of an `ADLX_I2C_LINE`.
pub fn line_name(line: AdlxI2cLine) -> &'static str {
    match line {
        I2C_LINE_OEM => "OEM",
        I2C_LINE_OD_CONTROL => "OD control",
        I2C_LINE_OEM2 => "OEM2",
        I2C_LINE_OEM3 => "OEM3",
        I2C_LINE_OEM4 => "OEM4",
        I2C_LINE_OEM5 => "OEM5",
        I2C_LINE_OEM6 => "OEM6",
        _ => "unknown",
    }
}

/// Parse an ADLX I2C line for the probe: `1`..`7` or `oem`, `od`, `oem2`..`oem6`.
pub fn parse_line(s: &str) -> Option<AdlxI2cLine> {
    let s = s.trim().to_ascii_lowercase();
    let line = match s.as_str() {
        "oem" => I2C_LINE_OEM,
        "od" | "od_control" => I2C_LINE_OD_CONTROL,
        "oem2" => I2C_LINE_OEM2,
        "oem3" => I2C_LINE_OEM3,
        "oem4" => I2C_LINE_OEM4,
        "oem5" => I2C_LINE_OEM5,
        "oem6" => I2C_LINE_OEM6,
        n => n.parse::<i32>().ok()?,
    };
    (I2C_LINE_OEM..=I2C_LINE_OEM6)
        .contains(&line)
        .then_some(line)
}
