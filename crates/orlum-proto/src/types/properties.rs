// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! `properties.*` wire types.

use std::collections::BTreeMap;

use orlum_core::{DeviceId, ParamValue};
use serde::{Deserialize, Serialize};

/// Parameters for `properties.get`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PropertiesGetParams {
    /// Target selector (default `all`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selector: Option<String>,
    /// Only these property ids (default: every property of each matched device).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ids: Option<Vec<String>>,
}

/// Current property values of one device in [`PropertiesGetResult`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeviceProperties {
    pub id: DeviceId,
    pub values: BTreeMap<String, ParamValue>,
    /// Requested ids the device could not read right now.
    #[serde(default)]
    pub unavailable: Vec<String>,
    /// The last value read of each `unavailable` id that was read before, since the daemon
    /// started.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub last: BTreeMap<String, LastReading>,
}

/// A value read earlier, in [`DeviceProperties::last`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LastReading {
    pub value: ParamValue,
    /// When it was read, RFC 3339 UTC.
    pub at: String,
}

/// Result of `properties.get`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PropertiesGetResult {
    pub devices: Vec<DeviceProperties>,
}

/// Parameters for `properties.set`. The result is a
/// [`MutationResult`](super::MutationResult).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PropertiesSetParams {
    pub selector: String,
    pub values: BTreeMap<String, ParamValue>,
}
