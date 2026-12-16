// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Typed IPC request, response, and notification wire types, one file per area. Everything
//! is re-exported here, so `orlum_proto::types::X` names every type.

mod daemon;
mod devices;
mod diagnostics;
mod drivers;
mod hue;
mod lighting;
mod methods;
mod notifications;
mod profiles;
mod properties;

pub use daemon::*;
pub use devices::*;
pub use diagnostics::*;
pub use drivers::*;
pub use hue::*;
pub use lighting::*;
pub use methods::*;
pub use notifications::*;
pub use profiles::*;
pub use properties::*;

/// Capability group names advertised in `daemon.hello`.
pub mod capabilities {
    pub const DEVICES: &str = "devices";
    pub const STATE_STATIC: &str = "state.static";
    pub const STATE_MODE: &str = "state.mode";
    pub const STATE_OFF: &str = "state.off";
    pub const STATE_EFFECT: &str = "state.effect";
    pub const EFFECTS: &str = "effects";
    pub const PROFILES: &str = "profiles";
    pub const EVENTS: &str = "events";
    pub const DIAGNOSTICS_CONFLICTS: &str = "diagnostics.conflicts";
    /// `devices.resize_zone` is available (add-zone-resize-cli).
    pub const ZONE_RESIZE: &str = "zone_resize";
    /// Profile metadata (`profiles.set_meta`, `display_name`/`icon`/`order`/`preview` on
    /// profile summaries) is available (add-scenes).
    pub const SCENE_META: &str = "scene_meta";
    /// `profiles.ready_made` and `profiles.add` are available (more-effects-and-profiles).
    pub const READY_MADE_PROFILES: &str = "ready_made_profiles";
    /// `properties.get`/`properties.set`, `property.changed` and `properties` on device
    /// records are available (add-device-capabilities).
    pub const PROPERTIES: &str = "properties";
    /// `hue.discover`, `hue.pair`, `hue.list` and `hue.forget` are available
    /// (add-smbus-gpu-hue-devices).
    pub const HUE: &str = "hue";
    /// `bridge.config`/`bridge.attach`/`bridge.poll`/`bridge.status` and client kind
    /// `bridge` are available (add-sdk-bridges).
    pub const BRIDGES: &str = "bridges";
    /// `drivers.list` and `drivers.set` are available (add-runtime-device-packs).
    pub const DRIVERS: &str = "drivers";
    /// `packs.list`, `packs.try`, `packs.keep` and `packs.remove` are available
    /// (add-runtime-device-packs).
    pub const PACKS: &str = "packs";
}
