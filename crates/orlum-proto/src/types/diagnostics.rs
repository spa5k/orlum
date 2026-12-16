// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! `diagnostics.conflicts` wire types.

use orlum_core::DeviceId;
use serde::{Deserialize, Serialize};

/// Parameters for `diagnostics.conflicts`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConflictsParams {}

/// Base conflict entry in `diagnostics.conflicts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConflictEntry {
    pub kind: String,
    pub name: String,
    pub detail: String,
}

/// Detailed vendor RGB software conflict entry in `diagnostics.conflicts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SoftwareConflict {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub processes: Vec<String>,
    #[serde(default)]
    pub services: Vec<String>,
    #[serde(default)]
    pub affected_devices: Vec<DeviceId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

/// Windows Dynamic Lighting status entry in `diagnostics.conflicts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DynamicLightingConflict {
    pub state: String,
    #[serde(default)]
    pub affected_devices: Vec<DeviceId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

/// Result of `diagnostics.conflicts`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConflictsResult {
    pub conflicts: Vec<ConflictEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checked_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub software: Option<Vec<SoftwareConflict>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dynamic_lighting: Option<DynamicLightingConflict>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}
