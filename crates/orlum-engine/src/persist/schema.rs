// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Versioned TOML schema (schema 1), serialization, migration, and validation (design D8).

use std::collections::BTreeMap;
use std::str::FromStr;

use orlum_core::{
    DeviceId, EffectInfo, Error, ParamKind, ParamSpec, ParamValue, Result, Source, parse_color,
};
use serde::{Deserialize, Serialize};

use crate::hooks::{DesiredEntry, DesiredSnapshot};

/// Current file schema version emitted by `state.toml` and profile writers.
pub const CURRENT_SCHEMA: u32 = 1;

/// File-level schema or parse error during two-phase TOML loading.
#[derive(Debug)]
pub(crate) enum SchemaError {
    InvalidToml(String),
    MissingSchema,
    InvalidSchema(String),
    NewerSchema { found: i64, supported: u32 },
    InvalidDevices(String),
}

/// One individually invalid device entry skipped while loading `state.toml`.
#[derive(Debug)]
pub(crate) struct SkippedEntry {
    pub device_id: String,
    pub reason: String,
}

#[derive(Debug, Serialize)]
struct PersistedFile<'a> {
    schema: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    meta: Option<&'a ProfileMeta>,
    devices: BTreeMap<DeviceId, PersistedEntry>,
    /// `state.toml` only: `[properties."<device-id>"]` values with persistence `daemon`
    /// (add-device-capabilities design D6). Never written into profiles.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    properties: BTreeMap<DeviceId, BTreeMap<String, ParamValue>>,
}

/// Optional `[meta]` table of a profile file: profile metadata (add-scenes design D2).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub(crate) struct ProfileMeta {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub order: Option<i32>,
}

impl ProfileMeta {
    pub(crate) fn is_empty(&self) -> bool {
        self.display_name.is_none() && self.icon.is_none() && self.order.is_none()
    }
}

/// A strictly validated profile file.
#[derive(Debug, Clone)]
pub(crate) struct ParsedProfile {
    pub snapshot: DesiredSnapshot,
    pub description: Option<String>,
    pub meta: ProfileMeta,
}

#[derive(Debug, Serialize)]
struct PersistedEntry {
    brightness: f64,
    source: Source,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawEntry {
    #[serde(default = "default_brightness")]
    brightness: f64,
    source: Source,
}

fn default_brightness() -> f64 {
    1.0
}

/// Serialize a [`DesiredSnapshot`] to versioned TOML (`schema = 1`).
///
/// Unmanaged (`source: None`) and reserved (`Source::External`) entries are omitted.
/// Uniform `Source::Static` color lists collapse to a single color.
pub(crate) fn serialize_snapshot(
    snapshot: &DesiredSnapshot,
    description: Option<&str>,
) -> Result<String> {
    serialize_file(snapshot, description, None, true)
}

/// [`serialize_snapshot`] plus an optional `[meta]` table (omitted when empty).
pub(crate) fn serialize_profile(
    snapshot: &DesiredSnapshot,
    description: Option<&str>,
    meta: Option<&ProfileMeta>,
) -> Result<String> {
    serialize_file(snapshot, description, meta, false)
}

fn serialize_file(
    snapshot: &DesiredSnapshot,
    description: Option<&str>,
    meta: Option<&ProfileMeta>,
    with_properties: bool,
) -> Result<String> {
    let properties = if with_properties {
        snapshot
            .iter()
            .filter(|(_, e)| !e.properties.is_empty())
            .map(|(id, e)| (id.clone(), e.properties.clone()))
            .collect()
    } else {
        BTreeMap::new()
    };
    let mut devices = BTreeMap::new();
    for (id, entry) in snapshot {
        let Some(source) = &entry.source else {
            continue;
        };
        if matches!(source, Source::External) {
            continue;
        }
        devices.insert(
            id.clone(),
            PersistedEntry {
                brightness: f32_to_clean_f64(entry.brightness.clamp(0.0, 1.0)),
                source: normalize_source_for_write(source),
            },
        );
    }

    let file = PersistedFile {
        schema: CURRENT_SCHEMA,
        description: description.map(str::to_owned),
        meta: meta.filter(|m| !m.is_empty()),
        devices,
        properties,
    };

    toml::to_string_pretty(&file)
        .map_err(|err| Error::internal("failed to serialize TOML").with_source(err))
}

/// Two-phase load: parse into `toml::Value`, require and validate integer `schema`, and run
/// migrations up to [`CURRENT_SCHEMA`].
pub(crate) fn parse_versioned_table(text: &str) -> std::result::Result<toml::Table, SchemaError> {
    let value: toml::Value = toml::from_str(text).map_err(|err| {
        let position = err.span().map_or_default(|span| {
            let (line, col) = line_col(text, span.start);
            format!(" at line {line}, column {col}")
        });
        let detail = err.message().trim();
        SchemaError::InvalidToml(format!("invalid TOML{position}: {detail}"))
    })?;

    let toml::Value::Table(mut table) = value else {
        return Err(SchemaError::InvalidToml(
            "top-level document must be a TOML table".to_owned(),
        ));
    };

    let Some(schema_val) = table.get("schema") else {
        return Err(SchemaError::MissingSchema);
    };
    let Some(schema) = schema_val.as_integer() else {
        return Err(SchemaError::InvalidSchema(format!(
            "'schema' must be a positive integer, got {}",
            schema_val.type_str()
        )));
    };
    if schema < 1 {
        return Err(SchemaError::InvalidSchema(format!(
            "'schema' must be >= 1, got {schema}"
        )));
    }
    if schema > i64::from(CURRENT_SCHEMA) {
        return Err(SchemaError::NewerSchema {
            found: schema,
            supported: CURRENT_SCHEMA,
        });
    }

    migrate_table(&mut table, schema as u32);
    Ok(table)
}

/// Parse device entries leniently for `state.toml`: valid entries are kept and invalid ones
/// are returned in `skipped` so the caller can emit `state_entry_skipped` warnings.
pub(crate) fn parse_state_entries(
    table: &toml::Table,
) -> std::result::Result<(DesiredSnapshot, Vec<SkippedEntry>), SchemaError> {
    let (mut snapshot, mut skipped) = parse_state_devices(table)?;
    parse_state_properties(table, &mut snapshot, &mut skipped);
    Ok((snapshot, skipped))
}

/// `[properties."<device-id>"]` in `state.toml`: stored `daemon`-persistence values. Bad
/// entries are skipped; values are checked against the descriptors when reapplied.
fn parse_state_properties(
    table: &toml::Table,
    snapshot: &mut DesiredSnapshot,
    skipped: &mut Vec<SkippedEntry>,
) {
    let Some(props) = table.get("properties").and_then(toml::Value::as_table) else {
        return;
    };
    for (raw_id, values) in props {
        let Ok(device_id) = DeviceId::from_str(raw_id) else {
            skipped.push(SkippedEntry {
                device_id: raw_id.clone(),
                reason: "invalid device id in [properties]".to_owned(),
            });
            continue;
        };
        let Some(values) = values.as_table() else {
            continue;
        };
        let mut out = BTreeMap::new();
        for (key, v) in values {
            let value = match v {
                toml::Value::Boolean(b) => ParamValue::Bool(*b),
                toml::Value::Integer(n) => ParamValue::Number(*n as f64),
                toml::Value::Float(f) => ParamValue::Number(*f),
                toml::Value::String(s) => ParamValue::Enum(s.clone()),
                _ => continue,
            };
            out.insert(key.clone(), value);
        }
        if !out.is_empty() {
            snapshot.entry(device_id).or_default().properties = out;
        }
    }
}

fn parse_state_devices(
    table: &toml::Table,
) -> std::result::Result<(DesiredSnapshot, Vec<SkippedEntry>), SchemaError> {
    let Some(devices_val) = table.get("devices") else {
        return Ok((DesiredSnapshot::new(), Vec::new()));
    };
    let Some(devices_table) = devices_val.as_table() else {
        return Err(SchemaError::InvalidDevices(format!(
            "'devices' must be a table, got {}",
            devices_val.type_str()
        )));
    };

    let mut snapshot = DesiredSnapshot::new();
    let mut skipped = Vec::new();

    for (raw_id, entry_val) in devices_table {
        let device_id = match DeviceId::from_str(raw_id) {
            Ok(id) => id,
            Err(err) => {
                skipped.push(SkippedEntry {
                    device_id: raw_id.clone(),
                    reason: err.message().to_owned(),
                });
                continue;
            }
        };

        match parse_entry(entry_val) {
            Ok(entry) => {
                snapshot.insert(device_id, entry);
            }
            Err(e) => {
                skipped.push(SkippedEntry {
                    device_id: device_id.to_string(),
                    reason: e.message().to_owned(),
                });
            }
        }
    }

    Ok((snapshot, skipped))
}

/// Parse and strictly validate a profile TOML file.
///
/// Any syntax, schema, or entry error fails the whole parse. Error messages reference
/// `profile_name` (never a filesystem path).
pub(crate) fn parse_profile_file(profile_name: &str, text: &str) -> Result<ParsedProfile> {
    let table = parse_versioned_table(text).map_err(|err| match err {
        SchemaError::InvalidToml(msg) => {
            Error::invalid_params(format!("profile '{profile_name}' has {msg}"))
        }
        SchemaError::MissingSchema => Error::invalid_params(format!(
            "profile '{profile_name}' is missing required 'schema' field"
        )),
        SchemaError::InvalidSchema(msg) => {
            Error::invalid_params(format!("profile '{profile_name}': {msg}"))
        }
        SchemaError::NewerSchema { found, supported } => Error::unsupported(format!(
            "profile '{profile_name}' uses schema {found}, but this version supports up to schema {supported}"
        ))
        .with_hint("Upgrade Orlum to load profiles created by a newer version."),
        SchemaError::InvalidDevices(msg) => {
            Error::invalid_params(format!("profile '{profile_name}': {msg}"))
        }
    })?;

    if let Some(desc) = table.get("description")
        && !desc.is_str()
    {
        return Err(Error::invalid_params(format!(
            "profile '{profile_name}': 'description' must be a string, got {}",
            desc.type_str()
        )));
    }
    let description = table
        .get("description")
        .and_then(toml::Value::as_str)
        .map(str::to_owned);
    let meta = parse_meta_lenient(profile_name, &table);

    let Some(devices_val) = table.get("devices") else {
        return Ok(ParsedProfile {
            snapshot: DesiredSnapshot::new(),
            description,
            meta,
        });
    };
    let Some(devices_table) = devices_val.as_table() else {
        return Err(Error::invalid_params(format!(
            "profile '{profile_name}': 'devices' must be a table, got {}",
            devices_val.type_str()
        )));
    };

    let mut snapshot = DesiredSnapshot::new();
    for (raw_id, entry_val) in devices_table {
        let device_id = DeviceId::from_str(raw_id).map_err(|err| {
            Error::invalid_params(format!(
                "profile '{profile_name}' has invalid device id '{raw_id}': {}",
                err.message()
            ))
        })?;
        let entry = parse_entry(entry_val).map_err(|e| {
            Error::invalid_params(format!("profile '{profile_name}', device '{device_id}'"))
                .with_source(e)
        })?;
        snapshot.insert(device_id, entry);
    }

    Ok(ParsedProfile {
        snapshot,
        description,
        meta,
    })
}

/// Read the optional `[meta]` table. Bad values are dropped with a warning; they never make
/// the profile invalid (add-scenes design D2).
fn parse_meta_lenient(profile_name: &str, table: &toml::Table) -> ProfileMeta {
    let mut meta = ProfileMeta::default();
    let Some(raw) = table.get("meta") else {
        return meta;
    };
    let Some(raw) = raw.as_table() else {
        tracing::warn!(
            profile = profile_name,
            "profile [meta] must be a table, got {}; ignored",
            raw.type_str()
        );
        return meta;
    };

    if let Some(v) = raw.get("display_name") {
        match v
            .as_str()
            .map(orlum_proto::types::check_profile_display_name)
        {
            Some(Ok(name)) => meta.display_name = Some(name),
            Some(Err(err)) => tracing::warn!(
                profile = profile_name,
                error = %err.message(),
                "ignoring invalid profile display_name"
            ),
            None => tracing::warn!(
                profile = profile_name,
                "ignoring profile display_name: expected a string, got {}",
                v.type_str()
            ),
        }
    }
    if let Some(v) = raw.get("icon") {
        match v.as_str() {
            Some(icon) if orlum_proto::types::check_profile_icon(icon).is_ok() => {
                meta.icon = Some(icon.to_owned());
            }
            _ => tracing::warn!(
                profile = profile_name,
                icon = %v,
                "ignoring unknown profile icon"
            ),
        }
    }
    if let Some(v) = raw.get("order") {
        match v.as_integer().and_then(|n| i32::try_from(n).ok()) {
            Some(order) => meta.order = Some(order),
            None => tracing::warn!(
                profile = profile_name,
                order = %v,
                "ignoring profile order: expected a 32-bit integer"
            ),
        }
    }
    for key in raw.keys() {
        if !matches!(key.as_str(), "display_name" | "icon" | "order") {
            tracing::debug!(profile = profile_name, key = %key, "ignoring unknown [meta] key");
        }
    }
    meta
}

/// Convert typed [`ParamValue`]s into raw JSON values for [`crate::hooks::EffectProvider::validate`].
pub(crate) fn params_to_json(
    params: &BTreeMap<String, ParamValue>,
) -> Result<BTreeMap<String, serde_json::Value>> {
    let mut out = BTreeMap::new();
    for (k, v) in params {
        let json_val = serde_json::to_value(v).map_err(|err| {
            Error::invalid_params(format!("parameter '{k}' has invalid value")).with_source(err)
        })?;
        out.insert(k.clone(), json_val);
    }
    Ok(out)
}

/// Validate and normalize an effect source against the engine's `effects.list` metadata.
///
/// Used by `ProfilesHandler` before `apply_entries` so unknown effects or bad params fail
/// the whole `profiles.load` up front with `invalid_params`.
pub(crate) fn validate_effect_against_infos(
    profile_name: &str,
    device_id: &DeviceId,
    effect_id: &str,
    params: &BTreeMap<String, ParamValue>,
    effects: &[EffectInfo],
) -> Result<BTreeMap<String, ParamValue>> {
    let Some(info) = effects.iter().find(|e| e.id == effect_id) else {
        let available: Vec<&str> = effects.iter().map(|e| e.id.as_str()).collect();
        let err = Error::invalid_params(format!(
            "profile '{profile_name}', device '{device_id}': unknown effect '{effect_id}'"
        ));
        return Err(if available.is_empty() {
            err
        } else {
            err.with_hint(format!("Available effects: {}.", available.join(", ")))
        });
    };

    for key in params.keys() {
        if !info.params.iter().any(|spec| spec.key == *key) {
            let err = Error::invalid_params(format!(
                "profile '{profile_name}', device '{device_id}', effect '{effect_id}': unknown parameter '{key}'"
            ));
            let err = if info.params.is_empty() {
                err.with_hint(format!("Effect '{effect_id}' takes no parameters."))
            } else {
                let keys: Vec<&str> = info.params.iter().map(|p| p.key.as_str()).collect();
                err.with_hint(format!("Valid parameters: {}.", keys.join(", ")))
            };
            return Err(err);
        }
    }

    let mut normalized = BTreeMap::new();
    for spec in &info.params {
        let value = match params.get(&spec.key) {
            Some(val) => validate_param(profile_name, device_id, effect_id, spec, val)?,
            None => spec.default.clone(),
        };
        normalized.insert(spec.key.clone(), value);
    }

    Ok(normalized)
}

fn validate_param(
    profile_name: &str,
    device_id: &DeviceId,
    effect_id: &str,
    spec: &ParamSpec,
    val: &ParamValue,
) -> Result<ParamValue> {
    let ctx = || format!("profile '{profile_name}', device '{device_id}', effect '{effect_id}'");
    match &spec.kind {
        ParamKind::Color => match val {
            ParamValue::Color(rgb) => Ok(ParamValue::Color(*rgb)),
            ParamValue::Enum(s) => parse_color(s).map(ParamValue::Color).map_err(|e| {
                Error::invalid_params(format!(
                    "{}, parameter '{}': {}",
                    ctx(),
                    spec.key,
                    e.message()
                ))
            }),
            other => Err(Error::invalid_params(format!(
                "{}, parameter '{}' must be a color, got {}",
                ctx(),
                spec.key,
                param_type_name(other)
            ))),
        },
        ParamKind::ColorList { min_len, max_len } => match val {
            ParamValue::ColorList(colors) => {
                if !(*min_len..=*max_len).contains(&colors.len()) {
                    return Err(Error::invalid_params(format!(
                        "{}, parameter '{}' requires {min_len}..={max_len} colors, got {}",
                        ctx(),
                        spec.key,
                        colors.len()
                    )));
                }
                Ok(ParamValue::ColorList(colors.clone()))
            }
            other => Err(Error::invalid_params(format!(
                "{}, parameter '{}' must be a list of {min_len}..={max_len} colors, got {}",
                ctx(),
                spec.key,
                param_type_name(other)
            ))),
        },
        ParamKind::Number { min, max, step, .. } => match val {
            ParamValue::Number(v) => {
                if !v.is_finite() || !(*min..=*max).contains(v) {
                    return Err(Error::invalid_params(format!(
                        "{}, parameter '{}' value {v} is outside allowed range {min}..={max}",
                        ctx(),
                        spec.key
                    )));
                }
                let snapped = if step.is_finite() && *step > 0.0 {
                    snap_to_step(*v, *min, *max, *step)
                } else if *v == 0.0 {
                    0.0
                } else {
                    *v
                };
                Ok(ParamValue::Number(snapped))
            }
            other => Err(Error::invalid_params(format!(
                "{}, parameter '{}' must be a number in range {min}..={max}, got {}",
                ctx(),
                spec.key,
                param_type_name(other)
            ))),
        },
        ParamKind::Enum { options } => match val {
            ParamValue::Enum(s) if options.iter().any(|opt| opt == s) => {
                Ok(ParamValue::Enum(s.clone()))
            }
            ParamValue::Enum(s) => Err(Error::invalid_params(format!(
                "{}, invalid value '{s}' for parameter '{}' (allowed: {})",
                ctx(),
                spec.key,
                options.join(", ")
            ))),
            other => Err(Error::invalid_params(format!(
                "{}, parameter '{}' must be one of [{}], got {}",
                ctx(),
                spec.key,
                options.join(", "),
                param_type_name(other)
            ))),
        },
        ParamKind::Bool => match val {
            ParamValue::Bool(b) => Ok(ParamValue::Bool(*b)),
            other => Err(Error::invalid_params(format!(
                "{}, parameter '{}' must be a boolean, got {}",
                ctx(),
                spec.key,
                param_type_name(other)
            ))),
        },
    }
}

fn parse_entry(value: &toml::Value) -> Result<DesiredEntry> {
    if !value.is_table() {
        return Err(Error::invalid_params(format!(
            "expected a table, got {}",
            value.type_str()
        )));
    }
    let raw = RawEntry::deserialize(value.clone())
        .map_err(|err| Error::invalid_params(err.message().trim()))?;

    if !raw.brightness.is_finite() || !(0.0..=1.0).contains(&raw.brightness) {
        return Err(Error::invalid_params(format!(
            "brightness {} is out of range; expected 0.0–1.0",
            raw.brightness
        )));
    }

    match &raw.source {
        Source::Off => {}
        Source::Static { colors } => {
            if colors.is_empty() {
                return Err(Error::invalid_params(
                    "static source must contain at least one color",
                ));
            }
        }
        Source::HardwareMode { mode_name, .. } => {
            if mode_name.trim().is_empty() {
                return Err(Error::invalid_params(
                    "hardware_mode source 'mode_name' cannot be empty",
                ));
            }
        }
        Source::Effect { effect_id, .. } => {
            if effect_id.trim().is_empty() {
                return Err(Error::invalid_params(
                    "effect source 'effect_id' cannot be empty",
                ));
            }
        }
        Source::External => {
            return Err(Error::invalid_params(
                "external source is reserved and not supported",
            ));
        }
    }

    Ok(DesiredEntry {
        source: Some(raw.source),
        brightness: raw.brightness as f32,
        properties: BTreeMap::new(),
    })
}

fn normalize_source_for_write(source: &Source) -> Source {
    match source {
        Source::Static { colors } if colors.len() > 1 && colors.iter().all(|c| *c == colors[0]) => {
            Source::Static {
                colors: vec![colors[0]],
            }
        }
        other => other.clone(),
    }
}

fn f32_to_clean_f64(v: f32) -> f64 {
    if !v.is_finite() {
        return 1.0;
    }
    v.to_string()
        .parse::<f64>()
        .unwrap_or_else(|_| f64::from(v))
}

fn migrate_table(table: &mut toml::Table, version: u32) {
    if version < CURRENT_SCHEMA {
        // Future schema migrations (e.g. v1 -> v2) run sequentially here.
        table.insert(
            "schema".to_owned(),
            toml::Value::Integer(i64::from(CURRENT_SCHEMA)),
        );
    }
}

fn line_col(text: &str, offset: usize) -> (usize, usize) {
    let prefix = &text[..offset.min(text.len())];
    let line = prefix.matches('\n').count() + 1;
    let col = prefix.rsplit('\n').next().map_or(0, |l| l.chars().count()) + 1;
    (line, col)
}

fn param_type_name(val: &ParamValue) -> &'static str {
    match val {
        ParamValue::Bool(_) => "boolean",
        ParamValue::Number(_) => "number",
        ParamValue::Color(_) => "color",
        ParamValue::ColorList(_) => "color_list",
        ParamValue::Enum(_) => "string",
        _ => "unknown",
    }
}

fn snap_to_step(v: f64, min: f64, max: f64, step: f64) -> f64 {
    let steps = ((v - min) / step).round();
    let decimal_scale = match (decimal_places(min), decimal_places(step)) {
        (Some(p_min), Some(p_step)) => Some(10_f64.powi(p_min.max(p_step))),
        _ => None,
    };

    let clean = |x: f64| match decimal_scale {
        Some(scale) => (x * scale).round() / scale,
        None => x,
    };

    let mut snapped = clean(min + steps * step);
    if snapped > max {
        let prev = clean(min + (steps - 1.0) * step);
        snapped = if prev >= min { prev } else { max };
    }
    snapped = snapped.clamp(min, max);
    if snapped == 0.0 { 0.0 } else { snapped }
}

fn decimal_places(x: f64) -> Option<i32> {
    for p in 0..=9 {
        let scale = 10_f64.powi(p);
        let scaled = x * scale;
        if (scaled - scaled.round()).abs() <= 1e-9 * scaled.abs().max(1.0) {
            return Some(p);
        }
    }
    None
}
