// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! `state.*` and `effects.list` wire types, and the per-device mutation result.

use std::collections::BTreeMap;

use orlum_core::{DeviceId, DeviceStatus, EffectInfo, Error, ErrorCode, ModeSettings, Source};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Parameters for `state.get`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StateGetParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selector: Option<String>,
}

/// Per-device desired state entry in `state.get`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeviceState {
    pub id: DeviceId,
    #[serde(default)]
    pub source: Option<Source>,
    pub brightness: f32,
    pub status: DeviceStatus,
}

/// Result of `state.get`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StateGetResult {
    pub devices: Vec<DeviceState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_profile: Option<String>,
}

/// Parameters for `state.set_color`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SetColorParams {
    pub selector: String,
    pub color: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brightness: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wait: Option<bool>,
}

/// Parameters for `state.set_mode`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SetModeParams {
    pub selector: String,
    pub mode_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub params: Option<ModeSettings>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brightness: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wait: Option<bool>,
}

/// Parameters for `state.set_effect`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SetEffectParams {
    pub selector: String,
    pub effect_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub params: Option<BTreeMap<String, Value>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brightness: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wait: Option<bool>,
}

/// Parameters for `state.off`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OffParams {
    pub selector: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wait: Option<bool>,
}

/// Per-device outcome for `state.*` mutations and `profiles.load`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Applied,
    Deferred,
    Skipped,
    Absent,
    Failed,
}

/// Per-device outcome entry in [`MutationResult`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceOutcome {
    pub id: DeviceId,
    pub outcome: Outcome,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<ErrorCode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// Result of every `state.*` mutation and `profiles.load`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MutationResult {
    pub devices: Vec<DeviceOutcome>,
}

impl MutationResult {
    /// Compute the contract CLI exit error for this mutation result.
    ///
    /// Returns `None` if any device is `applied` or `deferred`; otherwise returns an [`Error`]
    /// constructed from the first `failed` (or `skipped`) device's code and message.
    pub fn exit_error(&self) -> Option<Error> {
        if self
            .devices
            .iter()
            .any(|d| matches!(d.outcome, Outcome::Applied | Outcome::Deferred))
        {
            return None;
        }
        let first = self
            .devices
            .iter()
            .find(|d| d.outcome == Outcome::Failed)
            .or_else(|| self.devices.iter().find(|d| d.outcome == Outcome::Skipped))?;
        let code = first.code.unwrap_or(ErrorCode::Internal);
        let message = first
            .message
            .clone()
            .unwrap_or_else(|| format!("operation failed for device '{}'", first.id));
        Some(Error::new(code, message))
    }
}

/// Parameters for `effects.list`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EffectsListParams {}

/// Result of `effects.list`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct EffectsListResult {
    pub effects: Vec<EffectInfo>,
}
