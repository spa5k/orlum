// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! `events.subscribe` and the server notification union.

use std::collections::BTreeMap;

use orlum_core::{DeviceId, ErrorCode, ParamValue, Source};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::DeviceSummary;

/// All contract server notification names.
pub const EVENT_NAMES: &[&str] = &[
    "device.added",
    "device.changed",
    "device.removed",
    "device.error",
    "state.changed",
    "profile.changed",
    "property.changed",
];

/// Name of the notification that carries property values.
pub const PROPERTY_CHANGED: &str = "property.changed";

/// Internal subscription filter entry (never on the wire) used when `events.subscribe` names
/// no events: the subscriber gets non-volatile `property.changed` only. Volatile readings go
/// only to subscribers that named `property.changed` (add-device-capabilities design D5).
pub const PROPERTY_CHANGED_NON_VOLATILE: &str = "property.changed#non_volatile";

/// Parameters for `events.subscribe`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubscribeParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub events: Option<Vec<String>>,
}

/// Result of `events.subscribe`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubscribeResult {
    pub subscribed: Vec<String>,
}

/// Action reported by `profile.changed` notifications.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProfileAction {
    Loaded,
    Saved,
    Deleted,
    /// Profile metadata changed (`profiles.set_meta`).
    Updated,
}

/// Server-to-client IPC notification union.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "method", content = "params")]
pub enum Notification {
    #[serde(rename = "device.added")]
    DeviceAdded { device: DeviceSummary },
    #[serde(rename = "device.changed")]
    DeviceChanged { device: DeviceSummary },
    #[serde(rename = "device.removed")]
    DeviceRemoved { id: DeviceId },
    #[serde(rename = "device.error")]
    DeviceError {
        id: DeviceId,
        code: ErrorCode,
        message: String,
    },
    #[serde(rename = "state.changed")]
    StateChanged {
        id: DeviceId,
        #[serde(default)]
        source: Option<Source>,
        brightness: f32,
    },
    #[serde(rename = "profile.changed")]
    ProfileChanged { name: String, action: ProfileAction },
    /// Only the changed values (add-device-capabilities design D5).
    #[serde(rename = "property.changed")]
    PropertyChanged {
        id: DeviceId,
        values: BTreeMap<String, ParamValue>,
    },
}

impl Notification {
    /// Wire method name for this notification.
    pub const fn method(&self) -> &'static str {
        match self {
            Self::DeviceAdded { .. } => "device.added",
            Self::DeviceChanged { .. } => "device.changed",
            Self::DeviceRemoved { .. } => "device.removed",
            Self::DeviceError { .. } => "device.error",
            Self::StateChanged { .. } => "state.changed",
            Self::ProfileChanged { .. } => "profile.changed",
            Self::PropertyChanged { .. } => "property.changed",
        }
    }

    /// Associated device id, if this notification is device-scoped.
    pub fn device_id(&self) -> Option<&DeviceId> {
        match self {
            Self::DeviceAdded { device } | Self::DeviceChanged { device } => Some(&device.id),
            Self::DeviceRemoved { id }
            | Self::DeviceError { id, .. }
            | Self::StateChanged { id, .. }
            | Self::PropertyChanged { id, .. } => Some(id),
            Self::ProfileChanged { .. } => None,
        }
    }
}

/// Decode a notification by method name and params, returning `None` for unknown methods
/// (forward-compatibility rule).
pub fn decode_notification(method: &str, params: Value) -> Option<Notification> {
    if !EVENT_NAMES.contains(&method) {
        return None;
    }
    let envelope = serde_json::json!({
        "method": method,
        "params": params,
    });
    serde_json::from_value(envelope).ok()
}
