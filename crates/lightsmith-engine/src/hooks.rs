// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! Provider hooks for state persistence and effects (design D8). mvp-04 implements both.

use std::collections::BTreeMap;
use std::time::Instant;

use lightsmith_core::{DeviceId, DeviceInfo, EffectInfo, LinearRgb, ParamValue, Result, Source};
use serde::{Deserialize, Serialize};

pub use crate::worker::FrameSink;

/// Desired state of one device: its source (`None` = unmanaged) and brightness (0.0–1.0).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DesiredEntry {
    #[serde(default)]
    pub source: Option<Source>,
    #[serde(default = "default_brightness")]
    pub brightness: f32,
    /// Property values with persistence `daemon`, reapplied after open and resume
    /// (add-device-capabilities design D6). Never saved into profiles.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub properties: BTreeMap<String, ParamValue>,
}

fn default_brightness() -> f32 {
    1.0
}

impl Default for DesiredEntry {
    fn default() -> Self {
        Self {
            source: None,
            brightness: 1.0,
            properties: BTreeMap::new(),
        }
    }
}

/// Desired state of every device the engine knows about, keyed by device id.
pub type DesiredSnapshot = BTreeMap<DeviceId, DesiredEntry>;

/// Persists desired state across restarts (mvp-04's `state.toml`).
pub trait StatePersistence: Send + Sync {
    /// Initial entries, read once at start.
    fn load(&self) -> Result<DesiredSnapshot>;
    /// Called after every accepted desired-state change. Must not block.
    fn changed(&self, snapshot: &DesiredSnapshot);
    /// Write out pending changes before `deadline` (during shutdown).
    fn flush(&self, deadline: Instant);
}

/// Runs software effects and pushes frames into device slots (mvp-04's effect host).
pub trait EffectProvider: Send + Sync {
    fn list(&self) -> Vec<EffectInfo>;
    /// Validate and normalize raw params for an effect id (`not_found` for an unknown id,
    /// `invalid_params` for bad params).
    fn validate(
        &self,
        effect_id: &str,
        params: &BTreeMap<String, serde_json::Value>,
    ) -> Result<BTreeMap<String, ParamValue>>;
    /// Start (or move) these devices onto the effect. Sinks push linear frames into each
    /// device's latest-frame slot.
    fn start(
        &self,
        effect_id: &str,
        params: &BTreeMap<String, ParamValue>,
        targets: Vec<EffectTarget>,
    ) -> Result<()>;
    /// Stop rendering for these devices.
    fn stop(&self, devices: &[DeviceId]);
    /// Render one still frame of an effect at `t = 0` across `samples` positions spread evenly
    /// left to right, for scene previews (add-scenes design D4). Never touches a device.
    /// `None` when the effect is unknown, its params are invalid, or previews are unsupported.
    fn preview(
        &self,
        effect_id: &str,
        params: &BTreeMap<String, ParamValue>,
        samples: usize,
    ) -> Option<Vec<LinearRgb>> {
        let _ = (effect_id, params, samples);
        None
    }
}

/// One device handed to [`EffectProvider::start`].
pub struct EffectTarget {
    pub info: DeviceInfo,
    pub sink: FrameSink,
}
