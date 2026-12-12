// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! Zone LED counts: precedence resolver, `[zones."<device-id>"]` writer and desired-state
//! refit (openspec change add-zone-resize-cli, design D2, D4, D5).

use std::collections::BTreeMap;
use std::path::Path;

use lightsmith_core::{DeviceId, Error, Result, Rgb, Zone};
use lightsmith_proto::session::CallerPrivilege;

use crate::config::ZonesConfig;
use crate::engine::HostMode;
use crate::persist::atomic_write;

/// Top-level `config.toml` table written by `devices.resize_zone`.
pub const ZONES_TABLE: &str = "zones";

/// Driver whose legacy `[hid.msi_mysticlight]` section is still honoured.
pub const LEGACY_DRIVER: &str = "msi_mysticlight";

/// Where a resolved LED count came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CountOrigin {
    /// `[zones."<device-id>"]`.
    Zones,
    /// The legacy driver section (`[hid.msi_mysticlight]`).
    Legacy,
    /// The driver's hard-coded default.
    Default,
    /// What the controller reported when it was opened.
    Controller,
}

/// A resolved LED count for one resizable zone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Resolved {
    pub count: usize,
    pub origin: CountOrigin,
    /// The configured value before clamping, when it was outside the resizable range.
    pub clamped_from: Option<usize>,
}

/// Resolve the LED count of a resizable zone (design D4): `[zones]` > legacy section >
/// driver default > the controller-reported count (`zone`'s current length). The result is
/// clamped to the zone's resizable range. Returns `None` for zones that are not resizable.
pub fn resolve(zone: &Zone, configured: Option<usize>, legacy: Option<usize>) -> Option<Resolved> {
    let range = zone.resizable()?;
    let (raw, origin) = if let Some(n) = configured {
        (n, CountOrigin::Zones)
    } else if let Some(n) = legacy {
        (n, CountOrigin::Legacy)
    } else if let Some(n) = zone.default_led_count() {
        (n, CountOrigin::Default)
    } else {
        (zone.len(), CountOrigin::Controller)
    };
    let count = raw.clamp(*range.start(), *range.end());
    Some(Resolved {
        count,
        origin,
        clamped_from: (count != raw).then_some(raw),
    })
}

/// Start of the `config_invalid` warning for a configured count outside a zone's range.
pub fn clamp_warning_prefix(raw: usize, id: &DeviceId, zone: &str) -> String {
    format!("LED count {raw} for zone '{zone}' of device '{id}'")
}

/// Whether a warning is the clamp warning of `zone` on `id` (any configured value).
pub fn is_clamp_warning(message: &str, id: &DeviceId, zone: &str) -> bool {
    message.starts_with("LED count ")
        && message.contains(&format!(" for zone '{zone}' of device '{id}' is outside "))
}

/// Whether `id` names the device of a `[zones]` table key (case-insensitive, trimmed).
pub fn key_matches(key: &str, id: &DeviceId) -> bool {
    key.trim().eq_ignore_ascii_case(&id.to_string())
}

/// Configured count of `zone` (case-insensitive) on device `id` in `[zones]`.
pub fn configured(zones: &ZonesConfig, id: &DeviceId, zone: &str) -> Option<usize> {
    zones
        .iter()
        .filter(|(key, _)| key_matches(key, id))
        .flat_map(|(_, table)| table.iter())
        .find(|(name, _)| name.trim().eq_ignore_ascii_case(zone))
        .map(|(_, n)| *n)
}

/// Legacy `[hid.msi_mysticlight]` count of `zone` (case-insensitive), only for that driver.
pub fn legacy(legacy: &BTreeMap<String, usize>, driver: &str, zone: &str) -> Option<usize> {
    if driver != LEGACY_DRIVER {
        return None;
    }
    legacy
        .iter()
        .find(|(name, _)| name.trim().eq_ignore_ascii_case(zone))
        .map(|(_, n)| *n)
}

/// Update the in-memory `[zones]` map the same way [`write_zone_count`] updates the file.
pub fn set_in_memory(zones: &mut ZonesConfig, id: &DeviceId, zone: &str, count: Option<usize>) {
    let keys: Vec<String> = zones
        .keys()
        .filter(|k| key_matches(k, id))
        .cloned()
        .collect();
    for k in &keys {
        if let Some(t) = zones.get_mut(k) {
            t.retain(|name, _| !name.trim().eq_ignore_ascii_case(zone));
            if t.is_empty() {
                zones.remove(k);
            }
        }
    }
    if let Some(n) = count {
        zones
            .entry(id.to_string())
            .or_default()
            .insert(zone.to_owned(), n);
    }
}

/// Set (`Some`) or remove (`None`) `"<zone>" = <count>` under `[zones."<id>"]` in the
/// `config.toml` at `path`, preserving every other key, table and comment, and replacing
/// the file atomically. Removing the last key removes the table (and an empty `[zones]`).
/// Fails closed (nothing written) when the file cannot be read or parsed. Every failure is
/// `internal` with a hint naming the path.
pub fn write_zone_count(
    path: &Path,
    id: &DeviceId,
    zone: &str,
    count: Option<usize>,
) -> Result<()> {
    let fail = |msg: String| {
        Error::internal(msg).with_hint(format!(
            "Check that {} is a valid TOML file the daemon can replace.",
            path.display()
        ))
    };
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(fail(format!("cannot read {}: {e}", path.display()))),
    };
    let updated = edit_zone_count(&text, id, zone, count)
        .map_err(|e| fail(format!("cannot update {}: {}", path.display(), e.message())))?;
    if updated == text {
        return Ok(());
    }
    atomic_write(path, updated.as_bytes()).map_err(|e| fail(e.message().to_owned()))
}

/// Apply the [`write_zone_count`] edit to `config.toml` text.
pub fn edit_zone_count(
    text: &str,
    id: &DeviceId,
    zone: &str,
    count: Option<usize>,
) -> Result<String> {
    let mut doc: toml_edit::DocumentMut = text.parse().map_err(|e: toml_edit::TomlError| {
        Error::internal(format!("not valid TOML: {}", e.message().trim()))
    })?;

    if doc.get(ZONES_TABLE).is_none() {
        if count.is_none() {
            return Ok(doc.to_string());
        }
        let mut t = toml_edit::Table::new();
        t.set_implicit(true);
        doc.insert(ZONES_TABLE, toml_edit::Item::Table(t));
    }
    let zones = doc
        .get_mut(ZONES_TABLE)
        .and_then(toml_edit::Item::as_table_mut)
        .ok_or_else(|| Error::internal("[zones] in config.toml is not a table"))?;

    let id_keys: Vec<String> = zones
        .iter()
        .filter(|(k, _)| key_matches(k, id))
        .map(|(k, _)| k.to_owned())
        .collect();
    for k in &id_keys {
        let table = zones
            .get_mut(k)
            .and_then(toml_edit::Item::as_table_like_mut)
            .ok_or_else(|| {
                Error::internal(format!("[zones.\"{k}\"] in config.toml is not a table"))
            })?;
        let names: Vec<String> = table
            .iter()
            .filter(|(name, _)| name.trim().eq_ignore_ascii_case(zone))
            .map(|(name, _)| name.to_owned())
            .collect();
        for name in names {
            table.remove(&name);
        }
        if count.is_none() && table.is_empty() {
            zones.remove(k);
        }
    }

    if let Some(n) = count {
        let n = i64::try_from(n).map_err(|_| Error::invalid_params("LED count is too large"))?;
        let key = id_keys.first().cloned().unwrap_or_else(|| id.to_string());
        if zones.get(&key).is_none() {
            zones.insert(&key, toml_edit::Item::Table(toml_edit::Table::new()));
        }
        let table = zones
            .get_mut(&key)
            .and_then(toml_edit::Item::as_table_like_mut)
            .ok_or_else(|| {
                Error::internal(format!("[zones.\"{key}\"] in config.toml is not a table"))
            })?;
        table.insert(zone, toml_edit::value(n));
    } else if zones.is_empty() {
        doc.remove(ZONES_TABLE);
    }
    Ok(doc.to_string())
}

/// Whether `devices.resize_zone` is allowed (design D3): any caller in `run` and standalone
/// mode (the current user owns the data directory), only elevated Administrators in service
/// scope.
pub fn resize_allowed(mode: HostMode, privilege: CallerPrivilege) -> bool {
    mode != HostMode::Service || privilege.elevated
}

/// Fit a whole-device static colour list to `n` LEDs: a single colour stays as it is,
/// otherwise the list is truncated, or padded by repeating its last colour.
pub fn refit_colors(colors: &[Rgb], n: usize) -> Vec<Rgb> {
    if colors.len() <= 1 || colors.len() == n {
        return colors.to_vec();
    }
    let mut out = colors.to_vec();
    let last = *out.last().unwrap_or(&Rgb::BLACK);
    out.resize(n, last);
    out
}

/// Refit one zone's segment of a whole-device static colour list after the zone changed
/// from `old.len()` to `new_len` LEDs (`old` is the zone's old range in the device frame).
/// The segment is truncated, or padded by repeating its last colour.
pub fn refit_zone_colors(colors: &[Rgb], old: std::ops::Range<usize>, new_len: usize) -> Vec<Rgb> {
    if colors.len() <= 1 || old.end > colors.len() {
        return colors.to_vec();
    }
    let segment = &colors[old.clone()];
    let fill = segment
        .last()
        .or_else(|| colors[..old.start].last())
        .copied()
        .unwrap_or(Rgb::BLACK);
    let mut seg = segment.to_vec();
    seg.resize(new_len, fill);
    let mut out = Vec::with_capacity(colors.len() - old.len() + new_len);
    out.extend_from_slice(&colors[..old.start]);
    out.extend(seg);
    out.extend_from_slice(&colors[old.end..]);
    out
}
