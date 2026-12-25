// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! The lighting tools: argument/result types and the logic that maps them onto IPC calls.
//!
//! This module uses only our own types; rmcp stays in `server`.

use std::collections::{BTreeMap, HashMap};

use orlum_core::{EffectInfo, Error, Result, parse_color};
use orlum_proto::types::capabilities;
use orlum_proto::types::{
    DevicesListParams, MutationResult, ProfilesLoadParams, ProfilesSaveParams, SetColorParams,
    SetEffectParams, StateGetParams,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::backend::Backend;
use crate::errors::{Topic, error_json};
use crate::ratelimit::RateLimiter;
use crate::text;

// ---------------------------------------------------------------------------------------------
// Arguments

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ListDevicesArgs {
    /// Which devices to list (default `all`). See the selector grammar in the description.
    #[serde(default)]
    pub selector: Option<String>,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct GetStateArgs {
    /// Which devices to report (default `all`). See the selector grammar in the description.
    #[serde(default)]
    pub selector: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct SetColorArgs {
    /// Target devices or zones, e.g. `all`, `kind:keyboard`, `name:*Strix*`.
    pub selector: String,
    /// Color, e.g. `red`, `#ff8800`, `rgb(255,136,0)`, `hsl(32,100%,50%)`, `2700k`, `off`.
    pub color: String,
    /// Optional brightness from 0.0 to 1.0.
    #[serde(default)]
    #[schemars(range(min = 0.0, max = 1.0))]
    pub brightness: Option<f32>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ApplyEffectArgs {
    /// Effect id, for example `static`, `gradient`, `fire` or `rainbow-wave`; the tool's
    /// description lists them all.
    pub effect: String,
    /// Target devices (default `all`).
    #[serde(default)]
    pub selector: Option<String>,
    /// Effect parameters by key; omitted parameters use their defaults.
    #[serde(default)]
    pub params: Option<BTreeMap<String, Value>>,
    /// Optional brightness from 0.0 to 1.0.
    #[serde(default)]
    #[schemars(range(min = 0.0, max = 1.0))]
    pub brightness: Option<f32>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct LoadProfileArgs {
    /// Name of a stored profile.
    pub name: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct SaveProfileArgs {
    /// Profile name: 1-64 characters from a-z, 0-9, `-` and `_`, starting with a letter or digit.
    pub name: String,
    /// Replace an existing profile with this name (default false). Only set after the user agreed.
    #[serde(default)]
    pub overwrite: Option<bool>,
}

// ---------------------------------------------------------------------------------------------
// Results

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub(crate) struct ZoneEntry {
    pub name: String,
    pub led_count: usize,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub(crate) struct DeviceEntry {
    pub id: String,
    pub name: String,
    pub vendor: String,
    pub kind: String,
    /// `ok`, `opening`, `busy`, `access_denied`, `disconnected`, ...
    pub status: String,
    /// Recovery hint to relay to the user when status is not `ok`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    pub led_count: usize,
    pub zones: Vec<ZoneEntry>,
    /// Capability flags (direct, per_led, hardware_brightness, ...).
    pub capabilities: Map<String, Value>,
    /// Property ids (read them with get_properties); empty for lighting-only devices.
    pub properties: Vec<PropertyEntry>,
}

/// One property in list_devices (read its value with get_properties).
#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub(crate) struct PropertyEntry {
    pub id: String,
    pub label: String,
    /// `read` or `read_write`.
    pub access: String,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub(crate) struct ConflictOut {
    pub kind: String,
    pub name: String,
    pub detail: String,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub(crate) struct ListDevicesOut {
    pub devices: Vec<DeviceEntry>,
    pub conflicts: Vec<ConflictOut>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub(crate) struct LastChangeOut {
    /// `<kind>:<name>`, e.g. `mcp:claude-code` or `cli:orlum`.
    pub client: String,
    pub method: String,
    pub at: String,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub(crate) struct StateEntry {
    pub id: String,
    /// Desired source tagged by `kind` (`off`, `static`, `hardware_mode`, `effect`, `external`), or null when unmanaged.
    pub source: Option<Map<String, Value>>,
    pub brightness: f32,
    pub status: String,
    pub last_change: Option<LastChangeOut>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub(crate) struct GetStateOut {
    pub devices: Vec<StateEntry>,
    pub active_profile: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum OutcomeOut {
    Applied,
    Deferred,
    Skipped,
    Absent,
    Failed,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub(crate) struct DeviceOutcomeOut {
    pub id: String,
    pub outcome: OutcomeOut,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub(crate) struct SetColorOut {
    pub devices: Vec<DeviceOutcomeOut>,
    /// Normalized `#rrggbb` (brightness not applied).
    pub color: String,
    pub brightness: Option<f32>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub(crate) struct ApplyEffectOut {
    pub devices: Vec<DeviceOutcomeOut>,
    pub effect: String,
    /// Effective parameters with defaults filled in.
    pub params: Map<String, Value>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub(crate) struct LoadProfileOut {
    pub name: String,
    pub devices: Vec<DeviceOutcomeOut>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub(crate) struct SaveProfileOut {
    pub name: String,
    pub overwritten: bool,
}

// ---------------------------------------------------------------------------------------------
// Outcome of a tool call, independent of rmcp.

pub(crate) enum ToolOutput {
    /// Structured success value, plus optional extra text notes.
    Ok(Value, Vec<String>),
    /// `{"ok":false,"error":{...}}`
    Err(Value),
}

pub(crate) fn ok<T: Serialize>(v: &T) -> ToolOutput {
    match serde_json::to_value(v) {
        Ok(v) => ToolOutput::Ok(v, Vec::new()),
        Err(e) => fail(
            &Error::internal(format!("cannot encode tool result: {e}")),
            Topic::General,
        ),
    }
}

pub(crate) fn fail(err: &Error, topic: Topic) -> ToolOutput {
    ToolOutput::Err(error_json(err, topic, None))
}

fn convert<T: serde::de::DeserializeOwned>(v: impl Serialize) -> Result<T> {
    serde_json::to_value(v)
        .and_then(serde_json::from_value)
        .map_err(|e| Error::internal("unexpected result shape").with_source(e))
}

pub(crate) fn outcomes(m: &MutationResult) -> Result<Vec<DeviceOutcomeOut>> {
    convert(&m.devices)
}

fn check_brightness(b: Option<f32>) -> Result<()> {
    match b {
        Some(v) if !(v.is_finite() && (0.0..=1.0).contains(&v)) => Err(Error::invalid_params(
            format!("brightness {v} is out of range"),
        )
        .with_hint("brightness is a number from 0.0 (dark) to 1.0 (full), e.g. 0.5.")),
        _ => Ok(()),
    }
}

/// Shared session state for tool calls.
pub(crate) struct Tools {
    pub backend: Backend,
    pub limiter: RateLimiter,
    pub effects: Vec<EffectInfo>,
}

impl Tools {
    pub(crate) fn rate_check(&self) -> std::result::Result<(), ToolOutput> {
        self.limiter.try_acquire().map_err(|ms| {
            let err = Error::rate_limited("too many lighting changes in this MCP session (limit: 10 per second)")
                .with_hint(format!(
                    "Retry after {ms} ms (retry_after_ms: {ms}). Batch targets into one call with a comma-separated selector, e.g. `kind:keyboard, kind:mouse`."
                ));
            let mut v = error_json(&err, Topic::General, None);
            v["error"]["retry_after_ms"] = Value::from(ms);
            ToolOutput::Err(v)
        })
    }

    pub(crate) async fn list_devices(&self, args: ListDevicesArgs) -> ToolOutput {
        let result = self
            .backend
            .with(|c| async move {
                let list = c
                    .devices_list(DevicesListParams {
                        selector: args.selector,
                        wait_scan: None,
                    })
                    .await?;
                let conflicts = if c.has_capability(capabilities::DIAGNOSTICS_CONFLICTS) {
                    match c.conflicts().await {
                        Ok(r) => r.conflicts,
                        Err(e) => {
                            tracing::warn!(error = %e, "diagnostics.conflicts failed");
                            Vec::new()
                        }
                    }
                } else {
                    Vec::new()
                };
                Ok((list, conflicts))
            })
            .await;
        let (list, conflicts) = match result {
            Ok(r) => r,
            Err(e) => return fail(&e, Topic::General),
        };
        let devices = list
            .devices
            .iter()
            .map(|d| DeviceEntry {
                id: d.id.to_string(),
                name: d.name.clone(),
                vendor: d.vendor.clone(),
                kind: d.kind.clone(),
                status: d.status.as_str().to_owned(),
                hint: d.hint.clone(),
                led_count: d.zones.iter().map(|z| z.led_count).sum(),
                zones: d
                    .zones
                    .iter()
                    .map(|z| ZoneEntry {
                        name: z.name.clone(),
                        led_count: z.led_count,
                    })
                    .collect(),
                capabilities: match serde_json::to_value(d.caps) {
                    Ok(Value::Object(m)) => m,
                    _ => Map::new(),
                },
                properties: d
                    .properties
                    .iter()
                    .map(|p| PropertyEntry {
                        id: p.id.clone(),
                        label: p.label.clone(),
                        access: serde_json::to_value(p.access)
                            .ok()
                            .and_then(|v| v.as_str().map(str::to_owned))
                            .unwrap_or_default(),
                    })
                    .collect(),
            })
            .collect::<Vec<_>>();
        let conflicts = conflicts
            .into_iter()
            .map(|c| ConflictOut {
                kind: c.kind,
                name: c.name,
                detail: c.detail,
            })
            .collect::<Vec<_>>();
        let empty = devices.is_empty();
        let has_conflicts = !conflicts.is_empty();
        let mut out = ok(&ListDevicesOut { devices, conflicts });
        if empty && let ToolOutput::Ok(_, notes) = &mut out {
            let mut note = String::from(
                "No lighting devices found. The user may need to connect or power on hardware, or close vendor RGB software that holds the devices",
            );
            if has_conflicts {
                note.push_str("; resolve the reported `conflicts` first");
            }
            note.push('.');
            notes.push(note);
        }
        out
    }

    pub(crate) async fn get_state(&self, args: GetStateArgs) -> ToolOutput {
        let result = self
            .backend
            .with(|c| async move {
                let state = c
                    .state_get(StateGetParams {
                        selector: args.selector,
                    })
                    .await?;
                // Attribution is best-effort: never fail the read because status failed.
                let last = match c.status().await {
                    Ok(s) => s.last_changes,
                    Err(e) => {
                        tracing::warn!(error = %e, "daemon.status failed; last_change omitted");
                        Vec::new()
                    }
                };
                Ok((state, last))
            })
            .await;
        let (state, last) = match result {
            Ok(r) => r,
            Err(e) => return fail(&e, Topic::General),
        };
        let mut by_id: HashMap<String, LastChangeOut> = last
            .into_iter()
            .map(|l| {
                (
                    l.device_id.to_string(),
                    LastChangeOut {
                        client: l.client,
                        method: l.method,
                        at: l.at,
                    },
                )
            })
            .collect();
        let mut devices = Vec::with_capacity(state.devices.len());
        for d in &state.devices {
            let id = d.id.to_string();
            let source = match &d.source {
                Some(s) => match serde_json::to_value(s) {
                    Ok(Value::Object(m)) => Some(m),
                    _ => None,
                },
                None => None,
            };
            devices.push(StateEntry {
                last_change: by_id.remove(&id),
                id,
                source,
                brightness: d.brightness,
                status: d.status.as_str().to_owned(),
            });
        }
        ok(&GetStateOut {
            devices,
            active_profile: state.active_profile,
        })
    }

    pub(crate) async fn set_color(&self, args: SetColorArgs) -> ToolOutput {
        let rgb = match parse_color(&args.color) {
            Ok(c) => c,
            Err(e) => return fail(&e, Topic::Color),
        };
        if let Err(e) = check_brightness(args.brightness) {
            return fail(&e, Topic::General);
        }
        if let Err(out) = self.rate_check() {
            return out;
        }
        let brightness = args.brightness;
        let result = self
            .backend
            .with(|c| async move {
                c.set_color(SetColorParams {
                    selector: args.selector,
                    color: args.color,
                    brightness,
                    wait: None,
                })
                .await
            })
            .await;
        let m = match result {
            Ok(m) => m,
            Err(e) => return fail(&e, Topic::General),
        };
        if let Some(e) = m.exit_error() {
            return fail(&e, Topic::General);
        }
        match outcomes(&m) {
            Ok(devices) => ok(&SetColorOut {
                devices,
                color: rgb.to_hex(),
                brightness,
            }),
            Err(e) => fail(&e, Topic::General),
        }
    }

    pub(crate) async fn apply_effect(&self, args: ApplyEffectArgs) -> ToolOutput {
        let Some(info) = self.effects.iter().find(|e| e.id == args.effect) else {
            let err = Error::not_found(format!("unknown effect '{}'", args.effect));
            let hint = format!(
                "Valid effect ids: {}. See the apply_effect description for their parameters.",
                text::effect_ids(&self.effects)
            );
            return ToolOutput::Err(error_json(&err, Topic::Effect, Some(hint)));
        };
        let raw = args.params.unwrap_or_default();
        let normalized = match orlum_effects::validate(info, &raw) {
            Ok(n) => n,
            Err(e) => {
                let hint = param_hint(info, &e);
                return ToolOutput::Err(error_json(&e, Topic::Effect, hint));
            }
        };
        if let Err(e) = check_brightness(args.brightness) {
            return fail(&e, Topic::General);
        }
        if let Err(out) = self.rate_check() {
            return out;
        }
        let effect = args.effect.clone();
        let result = self
            .backend
            .with(|c| async move {
                c.set_effect(SetEffectParams {
                    selector: args.selector.unwrap_or_else(|| "all".to_owned()),
                    effect_id: args.effect,
                    params: Some(raw),
                    brightness: args.brightness,
                    wait: None,
                })
                .await
            })
            .await;
        let m = match result {
            Ok(m) => m,
            Err(e) => return fail(&e, Topic::Effect),
        };
        if let Some(e) = m.exit_error() {
            return fail(&e, Topic::Effect);
        }
        let params = match serde_json::to_value(&normalized) {
            Ok(Value::Object(p)) => p,
            _ => Map::new(),
        };
        match outcomes(&m) {
            Ok(devices) => ok(&ApplyEffectOut {
                devices,
                effect,
                params,
            }),
            Err(e) => fail(&e, Topic::Effect),
        }
    }

    pub(crate) async fn load_profile(&self, args: LoadProfileArgs) -> ToolOutput {
        let name = args.name.clone();
        let result = self
            .backend
            .with(|c| async move {
                match c
                    .profiles_load(ProfilesLoadParams {
                        name: args.name,
                        wait: None,
                    })
                    .await
                {
                    Ok(m) => Ok(Ok(m)),
                    Err(e) if e.code() == orlum_core::ErrorCode::NotFound => {
                        // Fetch the existing names on the error path only.
                        let names = c
                            .profiles_list()
                            .await
                            .map(|l| {
                                // `evening ("Evening")` when a display name is set.
                                l.profiles
                                    .into_iter()
                                    .map(|p| match p.display_name {
                                        Some(d) => format!("{} ({d:?})", p.name),
                                        None => p.name,
                                    })
                                    .collect::<Vec<_>>()
                            })
                            .ok();
                        Ok(Err((e, names)))
                    }
                    Err(e) => Err(e),
                }
            })
            .await;
        let m = match result {
            Ok(Ok(m)) => m,
            Ok(Err((e, names))) => {
                let hint = names.map(|n| {
                    if n.is_empty() {
                        "No profiles are saved yet. Use save_profile to create one.".to_owned()
                    } else {
                        format!("Existing profiles: {}.", n.join(", "))
                    }
                });
                return ToolOutput::Err(error_json(&e, Topic::Profile, hint));
            }
            Err(e) => return fail(&e, Topic::Profile),
        };
        if let Some(e) = m.exit_error() {
            return fail(&e, Topic::General);
        }
        match outcomes(&m) {
            Ok(devices) => ok(&LoadProfileOut { name, devices }),
            Err(e) => fail(&e, Topic::Profile),
        }
    }

    pub(crate) async fn save_profile(&self, args: SaveProfileArgs) -> ToolOutput {
        let result = self
            .backend
            .with(|c| async move {
                c.profiles_save(ProfilesSaveParams {
                    name: args.name,
                    overwrite: args.overwrite.unwrap_or(false),
                    selector: None,
                    ..ProfilesSaveParams::default()
                })
                .await
            })
            .await;
        match result {
            Ok(r) => ok(&SaveProfileOut {
                name: r.name,
                overwritten: r.overwritten,
            }),
            Err(e) => fail(&e, Topic::Profile),
        }
    }
}

/// For an invalid effect parameter, add the parameter's range and default when it can be found.
fn param_hint(info: &EffectInfo, err: &Error) -> Option<String> {
    let spec = info
        .params
        .iter()
        .find(|p| err.message().contains(&format!("'{}'", p.key)))?;
    let line = text::effect_list(std::slice::from_ref(&EffectInfo {
        params: vec![spec.clone()],
        ..info.clone()
    }));
    let detail = line
        .lines()
        .nth(1)
        .unwrap_or("")
        .trim()
        .trim_start_matches("- ");
    let mut hint = format!("Parameter {}.", detail.trim_end_matches('.'));
    if let Some(own) = err.hint() {
        hint = format!("{own} {hint}");
    }
    Some(hint)
}
