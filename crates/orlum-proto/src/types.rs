// SPDX-License-Identifier: GPL-3.0-or-later
//! Typed IPC request, response, and notification wire types.

use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

use orlum_core::{
    Caps, DeviceId, DeviceInfo, DeviceStatus, EffectInfo, Error, ErrorCode, Led, ModeInfo,
    ModeSettings, ParamValue, PropertySpec, Rgb, Source, StatusInfo, ZoneShape,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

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
    /// Scene metadata (`profiles.set_meta`, `display_name`/`icon`/`order`/`preview` on
    /// profile summaries) is available (add-scenes).
    pub const SCENE_META: &str = "scene_meta";
    /// `properties.get`/`properties.set`, `property.changed` and `properties` on device
    /// records are available (add-device-capabilities).
    pub const PROPERTIES: &str = "properties";
    /// `hue.discover`, `hue.pair`, `hue.list` and `hue.forget` are available
    /// (add-smbus-gpu-hue-devices).
    pub const HUE: &str = "hue";
    /// `bridge.config`/`bridge.attach`/`bridge.poll`/`bridge.status` and client kind
    /// `bridge` are available (add-sdk-bridges).
    pub const BRIDGES: &str = "bridges";
}

/// All contract IPC method names.
pub const METHODS: &[&str] = &[
    "daemon.hello",
    "daemon.status",
    "devices.list",
    "devices.get",
    "devices.rescan",
    "devices.resize_zone",
    "state.get",
    "state.set_color",
    "state.set_mode",
    "state.set_effect",
    "state.off",
    "effects.list",
    "profiles.list",
    "profiles.load",
    "profiles.save",
    "profiles.delete",
    "profiles.set_meta",
    "events.subscribe",
    "diagnostics.conflicts",
    "properties.get",
    "properties.set",
    "hue.discover",
    "hue.pair",
    "hue.list",
    "hue.forget",
    "bridge.config",
    "bridge.attach",
    "bridge.poll",
    "bridge.status",
];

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

/// Client category reported during `daemon.hello`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClientKind {
    Ui,
    Cli,
    Mcp,
    Other,
    /// The SDK bridge host (`orlum bridge run`, add-sdk-bridges).
    Bridge,
}

impl ClientKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ui => "ui",
            Self::Cli => "cli",
            Self::Mcp => "mcp",
            Self::Other => "other",
            Self::Bridge => "bridge",
        }
    }
}

impl fmt::Display for ClientKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for ClientKind {
    type Err = Error;

    fn from_str(s: &str) -> orlum_core::Result<Self> {
        match s {
            "ui" => Ok(Self::Ui),
            "cli" => Ok(Self::Cli),
            "mcp" => Ok(Self::Mcp),
            "other" => Ok(Self::Other),
            "bridge" => Ok(Self::Bridge),
            _ => Err(Error::invalid_params(format!("unknown client kind '{s}'"))
                .with_hint("Valid client kinds: ui, cli, mcp, other, bridge.")),
        }
    }
}

/// Validated client identity after `daemon.hello`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientInfo {
    pub name: String,
    pub kind: ClientKind,
    /// Daemon-assigned id of the connection (session) this client arrived on.
    #[serde(default)]
    pub connection: u64,
}

impl ClientInfo {
    /// Attribution string in `<kind>:<name>` form (e.g. `mcp:claude-code`).
    pub fn attribution(&self) -> String {
        format!("{}:{}", self.kind, self.name)
    }
}

/// Raw client identity in `daemon.hello` params before validation.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HelloClient {
    pub name: String,
    pub kind: String,
}

/// Parameters for `daemon.hello`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HelloParams {
    pub protocol: u32,
    pub client: HelloClient,
}

/// Result of `daemon.hello`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HelloResult {
    pub protocol: u32,
    pub daemon_version: String,
    pub capabilities: Vec<String>,
}

/// Inclusive resize bounds for a linear zone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResizableRange {
    pub min: usize,
    pub max: usize,
}

/// Compact zone metadata included in [`DeviceSummary`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZoneSummary {
    pub name: String,
    pub shape: ZoneShape,
    pub led_count: usize,
    #[serde(default)]
    pub resizable: Option<ResizableRange>,
}

/// Summary wire representation of a lighting device.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeviceSummary {
    pub id: DeviceId,
    pub kind: String,
    pub vendor: String,
    pub name: String,
    pub location: String,
    #[serde(default)]
    pub serial: Option<String>,
    pub status: DeviceStatus,
    #[serde(default)]
    pub hint: Option<String>,
    #[serde(default)]
    pub zones: Vec<ZoneSummary>,
    #[serde(default)]
    pub modes: Vec<String>,
    #[serde(default)]
    pub caps: Caps,
    pub min_frame_interval_ms: u64,
    #[serde(default)]
    pub keepalive_interval_ms: Option<u64>,
    /// Driver-supplied stable model key (add-device-catalog-assets D6); absent for most
    /// devices.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Firmware version text, when the driver knows it (add-device-capabilities).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub firmware_version: Option<String>,
    /// Non-lighting property descriptors; empty for lighting-only devices.
    #[serde(default)]
    pub properties: Vec<PropertySpec>,
}

impl DeviceSummary {
    /// Build a [`DeviceSummary`] from a core [`DeviceInfo`] and [`StatusInfo`].
    pub fn from_info(info: &DeviceInfo, status: &StatusInfo) -> Self {
        let zones = info
            .zones
            .iter()
            .map(|z| ZoneSummary {
                name: z.name().to_owned(),
                shape: z.shape(),
                led_count: z.len(),
                resizable: z.resizable().map(|r| ResizableRange {
                    min: *r.start(),
                    max: *r.end(),
                }),
            })
            .collect();
        let modes = info.modes.iter().map(|m| m.name.clone()).collect();
        let min_frame_interval_ms =
            u64::try_from(info.min_frame_interval.as_millis()).unwrap_or(u64::MAX);
        let keepalive_interval_ms = info
            .keepalive_interval
            .map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));

        Self {
            id: info.id.clone(),
            kind: info.kind.as_str().to_owned(),
            vendor: info.vendor.clone(),
            name: info.name.clone(),
            location: info.location.clone(),
            serial: info.serial.clone(),
            status: status.status,
            hint: status.hint.clone(),
            zones,
            modes,
            caps: info.caps,
            min_frame_interval_ms,
            keepalive_interval_ms,
            model: info.model.clone(),
            firmware_version: info.firmware_version.clone(),
            properties: info.properties.clone(),
        }
    }
}

/// Per-zone LED list included in [`DeviceDetail`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ZoneLeds {
    pub zone: String,
    pub leds: Vec<Led>,
}

/// Full device details returned by `devices.get`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeviceDetail {
    #[serde(flatten)]
    pub summary: DeviceSummary,
    #[serde(default)]
    pub mode_params: Vec<ModeInfo>,
    #[serde(default)]
    pub zone_leds: Vec<ZoneLeds>,
}

impl DeviceDetail {
    /// Build a [`DeviceDetail`] from a core [`DeviceInfo`] and [`StatusInfo`].
    pub fn from_info(info: &DeviceInfo, status: &StatusInfo) -> Self {
        let zone_leds = info
            .zones
            .iter()
            .map(|z| ZoneLeds {
                zone: z.name().to_owned(),
                leds: z.leds().to_vec(),
            })
            .collect();
        Self {
            summary: DeviceSummary::from_info(info, status),
            mode_params: info.modes.clone(),
            zone_leds,
        }
    }
}

/// Parameters for `devices.list`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DevicesListParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selector: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wait_scan: Option<bool>,
}

/// Result of `devices.list`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DevicesListResult {
    pub devices: Vec<DeviceSummary>,
}

/// Parameters for `devices.get`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DevicesGetParams {
    pub id: DeviceId,
}

/// Result of `devices.get`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DevicesGetResult {
    pub device: DeviceDetail,
}

/// Parameters for `devices.rescan`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DevicesRescanParams {}

/// Result of `devices.rescan`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DevicesRescanResult {
    #[serde(default)]
    pub added: Vec<DeviceId>,
    #[serde(default)]
    pub removed: Vec<DeviceId>,
    #[serde(default)]
    pub opening: Vec<DeviceId>,
}

/// Parameters for `devices.resize_zone`: `{id, zone, led_count}` or `{id, zone, default:
/// true}`. Exactly one of `led_count` and `default: true` must be given.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "RawResizeZoneParams")]
pub struct ResizeZoneParams {
    /// Exact device id (not a selector).
    pub id: DeviceId,
    /// Zone name, matched case-insensitively.
    pub zone: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub led_count: Option<u32>,
    /// Remove the configured count and return to the driver default.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub default: bool,
}

#[derive(Deserialize)]
struct RawResizeZoneParams {
    id: DeviceId,
    zone: String,
    #[serde(default)]
    led_count: Option<u32>,
    #[serde(default)]
    default: Option<bool>,
}

impl TryFrom<RawResizeZoneParams> for ResizeZoneParams {
    type Error = String;

    fn try_from(raw: RawResizeZoneParams) -> std::result::Result<Self, Self::Error> {
        let default = raw.default.unwrap_or(false);
        match (raw.led_count, default) {
            (Some(_), true) => Err("give either led_count or default: true, not both".to_owned()),
            (None, false) => Err("give led_count or default: true".to_owned()),
            _ if raw.zone.trim().is_empty() => Err("zone cannot be empty".to_owned()),
            (led_count, default) => Ok(Self {
                id: raw.id,
                zone: raw.zone,
                led_count,
                default,
            }),
        }
    }
}

/// Where the LED count reported by `devices.resize_zone` comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ZoneCountSource {
    /// A value in `config.toml`.
    Config,
    /// The driver default.
    Default,
}

/// Result of `devices.resize_zone`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResizeZoneResult {
    pub id: DeviceId,
    /// The zone's canonical name.
    pub zone: String,
    pub led_count: u32,
    pub previous: u32,
    pub source: ZoneCountSource,
    /// Notes such as "the device is offline; the count applies when it opens again".
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<Warning>,
}

/// Parameters for `daemon.status`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatusParams {}

/// Device count summary in `daemon.status`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceCounts {
    pub total: u32,
    #[serde(default)]
    pub by_status: BTreeMap<String, u32>,
}

/// Connected client entry in `daemon.status`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectedClient {
    pub name: String,
    pub kind: ClientKind,
    pub connected_at: String,
}

/// Per-device attribution entry in `daemon.status`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LastChange {
    pub device_id: DeviceId,
    pub client: String,
    pub method: String,
    pub at: String,
}

/// Non-fatal daemon warning entry in `daemon.status`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Warning {
    pub code: String,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

/// Result of `daemon.status`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatusResult {
    pub daemon_version: String,
    pub protocol: u32,
    pub pid: u32,
    pub mode: String,
    pub started_at: String,
    pub uptime_s: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instance: Option<String>,
    pub data_dir: String,
    pub log_dir: String,
    pub scan: String,
    pub devices: DeviceCounts,
    #[serde(default)]
    pub clients: Vec<ConnectedClient>,
    #[serde(default)]
    pub last_changes: Vec<LastChange>,
    #[serde(default)]
    pub warnings: Vec<Warning>,
}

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

/// Parameters for `profiles.list`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfilesListParams {}

/// Summary of one profile file in `profiles.list` (a "scene" in user-facing text).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileSummary {
    pub name: String,
    pub modified: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_count: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub valid: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// Human-readable scene name from the file's `[meta]` table.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    /// Scene icon id (one of [`SCENE_ICONS`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// Sort key; lists sort by `order`, then `name`, entries without `order` last.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order: Option<i32>,
    /// Colour preview computed by the daemon (valid profiles only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview: Option<ScenePreview>,
}

/// Colour preview of a saved scene: 1-16 representative colours with brightness applied.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScenePreview {
    pub colors: Vec<Rgb>,
    pub lights_on: bool,
}

/// Scene icon ids accepted in `[meta] icon` and `profiles.set_meta`. UIs map each to a glyph
/// and fall back to `scene` for an id they do not know.
pub const SCENE_ICONS: &[&str] = &[
    "scene", "power", "work", "moon", "sun", "game", "film", "music", "focus", "party", "sleep",
    "heart",
];

/// Longest scene display name, in characters, after trimming.
pub const SCENE_DISPLAY_NAME_MAX: usize = 48;

/// Validate a scene display name: 1-48 characters after trimming, no control characters.
/// Returns the trimmed name.
pub fn check_scene_display_name(value: &str) -> orlum_core::Result<String> {
    let trimmed = value.trim();
    let len = trimmed.chars().count();
    if len == 0 {
        return Err(Error::invalid_params("display_name cannot be empty")
            .with_hint("Use 1-48 characters, for example \"Evening\"."));
    }
    if len > SCENE_DISPLAY_NAME_MAX {
        return Err(Error::invalid_params(format!(
            "display_name is {len} characters; the limit is {SCENE_DISPLAY_NAME_MAX}"
        ))
        .with_hint("Use 1-48 characters."));
    }
    if trimmed.chars().any(char::is_control) {
        return Err(Error::invalid_params(
            "display_name cannot contain control characters",
        ));
    }
    Ok(trimmed.to_owned())
}

/// Validate a scene icon id against [`SCENE_ICONS`].
pub fn check_scene_icon(value: &str) -> orlum_core::Result<()> {
    if SCENE_ICONS.contains(&value) {
        Ok(())
    } else {
        Err(Error::invalid_params(format!("unknown icon '{value}'"))
            .with_hint(format!("Valid icons: {}.", SCENE_ICONS.join(", "))))
    }
}

/// Result of `profiles.list`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfilesListResult {
    pub profiles: Vec<ProfileSummary>,
}

/// Parameters for `profiles.load`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfilesLoadParams {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wait: Option<bool>,
}

/// Parameters for `profiles.save`. On overwrite, omitted metadata fields keep their stored
/// values.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfilesSaveParams {
    pub name: String,
    pub overwrite: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selector: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order: Option<i32>,
}

/// Parameters for `profiles.set_meta`. Each metadata field is three-state: absent leaves the
/// stored value unchanged, `null` clears it, and a value sets it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfilesSetMetaParams {
    pub name: String,
    #[serde(
        default,
        deserialize_with = "present_or_null",
        skip_serializing_if = "Option::is_none"
    )]
    pub display_name: Option<Option<String>>,
    #[serde(
        default,
        deserialize_with = "present_or_null",
        skip_serializing_if = "Option::is_none"
    )]
    pub icon: Option<Option<String>>,
    #[serde(
        default,
        deserialize_with = "present_or_null",
        skip_serializing_if = "Option::is_none"
    )]
    pub order: Option<Option<i32>>,
}

/// Distinguish a present `null` (`Some(None)`) from an absent field (`None`, via `default`).
fn present_or_null<'de, D, T>(deserializer: D) -> std::result::Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

/// Result of `profiles.save`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfilesSaveResult {
    pub name: String,
    pub overwritten: bool,
}

/// Parameters for `profiles.delete`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfilesDeleteParams {
    pub name: String,
}

/// Result of `profiles.delete`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfilesDeleteResult {}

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

/// Parameters for `properties.set`. The result is a [`MutationResult`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PropertiesSetParams {
    pub selector: String,
    pub values: BTreeMap<String, ParamValue>,
}

/// One Philips Hue bridge as the `hue.*` methods report it. Never contains a key: the
/// application and client keys of a paired bridge stay in the daemon's key store.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HueBridge {
    /// Bridge id (16 lowercase hex digits), stable across address changes.
    pub bridge_id: String,
    /// Host name or IP address the bridge was last reached at.
    pub host: String,
    /// The name the bridge was given in the Hue app, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Bridge model id (for example `BSB002`), when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Whether the daemon holds a key for this bridge.
    pub paired: bool,
}

/// `error.data.reason` values of the `hue.*` methods. Clients branch on these.
pub mod hue_reasons {
    /// `hue.pair`: the bridge's link button was not pressed (`permission_denied`). Each
    /// call is one attempt; retry about once per second.
    pub const LINK_BUTTON: &str = "link_button_not_pressed";
    /// `not_found`: no bridge was found, or the bridge named by id is not known.
    pub const NO_BRIDGE: &str = "no_bridge";
    /// `invalid_params`: `hue.pair` named no bridge and several unpaired ones were found.
    pub const AMBIGUOUS: &str = "ambiguous_bridge";
}

/// Parameters for `hue.discover`. `timeout_ms` defaults to 3000 and is clamped to 500..=10000.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HueDiscoverParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_ms: Option<u64>,
}

/// Result of `hue.discover` and `hue.list`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HueBridgesResult {
    pub bridges: Vec<HueBridge>,
}

/// Parameters for `hue.pair`: one attempt. `host` pairs with the bridge at that address;
/// `bridge_id` with the bridge of that id, wherever it is now; with neither, with the only
/// bridge `hue.discover` finds that is not paired yet. When both are given, `host` is the
/// address and `bridge_id` is checked against the bridge that answers there.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HuePairParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bridge_id: Option<String>,
}

/// Result of `hue.pair`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HuePairResult {
    /// The paired bridge (`paired: true`).
    pub bridge: HueBridge,
    /// Notes, for example that `[hue]` is still switched off. Absent when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<Warning>,
}

/// Parameters for `hue.list`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HueListParams {}

/// Parameters for `hue.forget`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HueForarParams {
    pub bridge_id: String,
}

/// Result of `hue.forget`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HueForgetResult {
    /// The id as the daemon stores it (lowercase), not necessarily as it was given.
    pub bridge_id: String,
    pub removed: bool,
}

/// The bridge `hue.pair {bridge_id}` names. Ids are matched case-insensitively, ignoring
/// surrounding blanks. `not_found` with reason `no_bridge` when no bridge has the id.
pub fn find_hue_bridge<'a>(
    bridges: &'a [HueBridge],
    bridge_id: &str,
) -> orlum_core::Result<&'a HueBridge> {
    hue_bridge_by_id(bridges, bridge_id).ok_or_else(|| {
        let wanted = bridge_id.trim();
        Error::not_found(format!("no Hue bridge with id '{wanted}' was found"))
            .with_reason(hue_reasons::NO_BRIDGE)
            .with_hint(
                "Run `orlum hue discover` to look for bridges on the network, or pair by address (`--host <host>`).",
            )
    })
}

/// The bridge with id `bridge_id`, matched case-insensitively and ignoring surrounding
/// blanks (discovery advertises ids in upper case; the daemon stores them in lower case).
pub fn hue_bridge_by_id<'a>(bridges: &'a [HueBridge], bridge_id: &str) -> Option<&'a HueBridge> {
    let wanted = bridge_id.trim();
    bridges
        .iter()
        .find(|b| b.bridge_id.eq_ignore_ascii_case(wanted))
}

/// The bridge a `hue.pair` call that names none pairs with: the only bridge found that is
/// not paired yet. `not_found` with reason `no_bridge` when there is none (nothing found,
/// or every bridge is paired already); `invalid_params` with reason `ambiguous_bridge` when
/// there are several.
pub fn select_unpaired_hue_bridge(bridges: &[HueBridge]) -> orlum_core::Result<&HueBridge> {
    let unpaired: Vec<&HueBridge> = bridges.iter().filter(|b| !b.paired).collect();
    match unpaired.as_slice() {
        [one] => Ok(one),
        [] => {
            let paired: Vec<&str> = bridges.iter().map(|b| b.bridge_id.as_str()).collect();
            let (message, hint) = if paired.is_empty() {
                (
                    "no Hue bridge was found on the local network".to_owned(),
                    "Check that the bridge is powered on and on this network (`orlum hue discover` looks again), or name its address with `--host <host>`.".to_owned(),
                )
            } else {
                (
                    format!(
                        "every Hue bridge found is already paired ({})",
                        paired.join(", ")
                    ),
                    "To pair one of them again, name it with `--host <host>` or `--bridge <id>`."
                        .to_owned(),
                )
            };
            Err(Error::not_found(message)
                .with_reason(hue_reasons::NO_BRIDGE)
                .with_hint(hint))
        }
        many => {
            let hosts: Vec<&str> = many.iter().map(|b| b.host.as_str()).collect();
            Err(Error::invalid_params(format!(
                "found {} Hue bridges that are not paired yet",
                many.len()
            ))
            .with_reason(hue_reasons::AMBIGUOUS)
            .with_hint(format!(
                "Name the one to pair with `--host <host>` (or `--bridge <id>`): {}.",
                hosts.join(", ")
            )))
        }
    }
}

/// Typed IPC request union.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "method", content = "params")]
pub enum Request {
    #[serde(rename = "daemon.hello")]
    Hello(HelloParams),
    #[serde(rename = "daemon.status")]
    Status(StatusParams),
    #[serde(rename = "devices.list")]
    DevicesList(DevicesListParams),
    #[serde(rename = "devices.get")]
    DevicesGet(DevicesGetParams),
    #[serde(rename = "devices.rescan")]
    DevicesRescan(DevicesRescanParams),
    #[serde(rename = "devices.resize_zone")]
    DevicesResizeZone(ResizeZoneParams),
    #[serde(rename = "state.get")]
    StateGet(StateGetParams),
    #[serde(rename = "state.set_color")]
    StateSetColor(SetColorParams),
    #[serde(rename = "state.set_mode")]
    StateSetMode(SetModeParams),
    #[serde(rename = "state.set_effect")]
    StateSetEffect(SetEffectParams),
    #[serde(rename = "state.off")]
    StateOff(OffParams),
    #[serde(rename = "effects.list")]
    EffectsList(EffectsListParams),
    #[serde(rename = "profiles.list")]
    ProfilesList(ProfilesListParams),
    #[serde(rename = "profiles.load")]
    ProfilesLoad(ProfilesLoadParams),
    #[serde(rename = "profiles.save")]
    ProfilesSave(ProfilesSaveParams),
    #[serde(rename = "profiles.delete")]
    ProfilesDelete(ProfilesDeleteParams),
    #[serde(rename = "profiles.set_meta")]
    ProfilesSetMeta(ProfilesSetMetaParams),
    #[serde(rename = "events.subscribe")]
    EventsSubscribe(SubscribeParams),
    #[serde(rename = "diagnostics.conflicts")]
    DiagnosticsConflicts(ConflictsParams),
    #[serde(rename = "properties.get")]
    PropertiesGet(PropertiesGetParams),
    #[serde(rename = "properties.set")]
    PropertiesSet(PropertiesSetParams),
    #[serde(rename = "hue.discover")]
    HueDiscover(HueDiscoverParams),
    #[serde(rename = "hue.pair")]
    HuePair(HuePairParams),
    #[serde(rename = "hue.list")]
    HueList(HueListParams),
    #[serde(rename = "hue.forget")]
    HueForget(HueForarParams),
    #[serde(rename = "bridge.config")]
    BridgeConfig(crate::bridge::BridgeConfigParams),
    #[serde(rename = "bridge.attach")]
    BridgeAttach(crate::bridge::BridgeAttachParams),
    #[serde(rename = "bridge.poll")]
    BridgePoll(crate::bridge::BridgePollParams),
    #[serde(rename = "bridge.status")]
    BridgeStatus(crate::bridge::BridgeStatusParams),
}

impl Request {
    /// Wire method name for this request.
    pub const fn method(&self) -> &'static str {
        match self {
            Self::Hello(_) => "daemon.hello",
            Self::Status(_) => "daemon.status",
            Self::DevicesList(_) => "devices.list",
            Self::DevicesGet(_) => "devices.get",
            Self::DevicesRescan(_) => "devices.rescan",
            Self::DevicesResizeZone(_) => "devices.resize_zone",
            Self::StateGet(_) => "state.get",
            Self::StateSetColor(_) => "state.set_color",
            Self::StateSetMode(_) => "state.set_mode",
            Self::StateSetEffect(_) => "state.set_effect",
            Self::StateOff(_) => "state.off",
            Self::EffectsList(_) => "effects.list",
            Self::ProfilesList(_) => "profiles.list",
            Self::ProfilesLoad(_) => "profiles.load",
            Self::ProfilesSave(_) => "profiles.save",
            Self::ProfilesDelete(_) => "profiles.delete",
            Self::ProfilesSetMeta(_) => "profiles.set_meta",
            Self::EventsSubscribe(_) => "events.subscribe",
            Self::DiagnosticsConflicts(_) => "diagnostics.conflicts",
            Self::PropertiesGet(_) => "properties.get",
            Self::PropertiesSet(_) => "properties.set",
            Self::HueDiscover(_) => "hue.discover",
            Self::HuePair(_) => "hue.pair",
            Self::HueList(_) => "hue.list",
            Self::HueForget(_) => "hue.forget",
            Self::BridgeConfig(_) => "bridge.config",
            Self::BridgeAttach(_) => "bridge.attach",
            Self::BridgePoll(_) => "bridge.poll",
            Self::BridgeStatus(_) => "bridge.status",
        }
    }
}

/// Typed IPC response union (serialized untagged as the JSON-RPC `result` value).
#[derive(Debug, Clone, Serialize)]
#[serde(untagged)]
pub enum Response {
    Hello(HelloResult),
    Status(StatusResult),
    DevicesList(DevicesListResult),
    DevicesGet(DevicesGetResult),
    DevicesRescan(DevicesRescanResult),
    DevicesResizeZone(ResizeZoneResult),
    StateGet(StateGetResult),
    Mutation(MutationResult),
    EffectsList(EffectsListResult),
    ProfilesList(ProfilesListResult),
    ProfilesSave(ProfilesSaveResult),
    ProfilesDelete(ProfilesDeleteResult),
    /// `profiles.set_meta`: the updated summary.
    ProfilesSetMeta(ProfileSummary),
    Subscribe(SubscribeResult),
    Conflicts(ConflictsResult),
    PropertiesGet(PropertiesGetResult),
    /// `hue.discover` and `hue.list`.
    HueBridges(HueBridgesResult),
    HuePair(HuePairResult),
    HueForget(HueForgetResult),
    BridgeConfig(crate::bridge::BridgeConfigResult),
    BridgeAttach(crate::bridge::BridgeAttachResult),
    BridgePoll(crate::bridge::BridgePollResult),
    BridgeStatus(crate::bridge::BridgeStatusResult),
}

/// Action reported by `profile.changed` notifications.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProfileAction {
    Loaded,
    Saved,
    Deleted,
    /// Scene metadata changed (`profiles.set_meta`).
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

#[cfg(test)]
mod hue_tests {
    use super::*;
    use crate::rpc::{RpcId, decode_request, encode_response, rpc_error_from};

    fn bridge(paired: bool) -> HueBridge {
        HueBridge {
            bridge_id: "001788fffe123456".to_owned(),
            host: "192.168.1.2".to_owned(),
            name: Some("Hue Bridge 1".to_owned()),
            model: Some("BSB002".to_owned()),
            paired,
        }
    }

    #[test]
    fn hue_bridge_matches_the_wire_shape() {
        let json = serde_json::to_value(bridge(false)).expect("serialize");
        assert_eq!(
            json,
            serde_json::json!({
                "bridge_id": "001788fffe123456",
                "host": "192.168.1.2",
                "name": "Hue Bridge 1",
                "model": "BSB002",
                "paired": false,
            })
        );
        // Unknown fields are ignored and absent optional fields deserialize as `None`.
        let back: HueBridge = serde_json::from_value(serde_json::json!({
            "bridge_id": "001788fffe123456",
            "host": "192.168.1.2",
            "paired": true,
            "key": "not a real field",
        }))
        .expect("deserialize");
        assert_eq!(
            back,
            HueBridge {
                name: None,
                model: None,
                ..bridge(true)
            }
        );
        // `name` and `model` are left out when unknown; no key field exists.
        let json = serde_json::to_value(&back).expect("serialize");
        assert!(json.get("name").is_none() && json.get("model").is_none());
        assert!(json.get("key").is_none());
    }

    #[test]
    fn hue_params_round_trip() {
        let empty: HueDiscoverParams = serde_json::from_str("{}").expect("params");
        assert_eq!(empty.timeout_ms, None);
        assert_eq!(
            serde_json::to_value(HueDiscoverParams {
                timeout_ms: Some(5000)
            })
            .expect("params"),
            serde_json::json!({ "timeout_ms": 5000 })
        );
        assert_eq!(
            serde_json::to_value(HueDiscoverParams::default()).expect("params"),
            serde_json::json!({})
        );
        assert_eq!(
            serde_json::to_value(HuePairParams {
                host: Some("192.168.1.2".to_owned()),
                bridge_id: Some("001788fffe123456".to_owned()),
            })
            .expect("params"),
            serde_json::json!({ "host": "192.168.1.2", "bridge_id": "001788fffe123456" })
        );
        assert_eq!(
            serde_json::to_value(HuePairParams::default()).expect("params"),
            serde_json::json!({})
        );
        assert_eq!(
            serde_json::to_value(HueListParams {}).expect("params"),
            serde_json::json!({})
        );
        assert_eq!(
            serde_json::to_value(HueForarParams {
                bridge_id: "001788fffe123456".to_owned()
            })
            .expect("params"),
            serde_json::json!({ "bridge_id": "001788fffe123456" })
        );
        assert!(
            serde_json::from_str::<HueForarParams>(r#"{}"#).is_err(),
            "bridge_id is required"
        );
    }

    #[test]
    fn hue_results_round_trip() {
        let list = HueBridgesResult {
            bridges: vec![
                bridge(true),
                HueBridge {
                    name: None,
                    model: None,
                    ..bridge(false)
                },
            ],
        };
        assert_eq!(
            serde_json::to_value(&list).expect("result"),
            serde_json::json!({ "bridges": [
                { "bridge_id": "001788fffe123456", "host": "192.168.1.2", "name": "Hue Bridge 1", "model": "BSB002", "paired": true },
                { "bridge_id": "001788fffe123456", "host": "192.168.1.2", "paired": false },
            ] })
        );
        assert_eq!(
            serde_json::to_value(HueBridgesResult::default()).expect("result"),
            serde_json::json!({ "bridges": [] })
        );
        let back: HueBridgesResult =
            serde_json::from_value(serde_json::to_value(&list).expect("result")).expect("result");
        assert_eq!(back, list);

        // `warnings` is left out when empty and defaults back to empty.
        let plain = HuePairResult {
            bridge: bridge(true),
            warnings: Vec::new(),
        };
        assert_eq!(
            serde_json::to_value(&plain).expect("result"),
            serde_json::json!({ "bridge": {
                "bridge_id": "001788fffe123456", "host": "192.168.1.2",
                "name": "Hue Bridge 1", "model": "BSB002", "paired": true,
            } })
        );
        let with_warning = HuePairResult {
            bridge: bridge(true),
            warnings: vec![Warning {
                code: "hue_disabled".to_owned(),
                message: "switched off".to_owned(),
                hint: Some("enable it".to_owned()),
            }],
        };
        let json = serde_json::to_value(&with_warning).expect("result");
        assert_eq!(json["warnings"][0]["code"], "hue_disabled");
        assert_eq!(json["warnings"][0]["hint"], "enable it");
        assert_eq!(json["bridge"]["paired"], true);
        let back: HuePairResult = serde_json::from_value(json).expect("result");
        assert_eq!(back, with_warning);
        let back: HuePairResult =
            serde_json::from_value(serde_json::to_value(&plain).expect("result")).expect("result");
        assert_eq!(back, plain);

        let forgotten = HueForgetResult {
            bridge_id: "001788fffe123456".to_owned(),
            removed: true,
        };
        assert_eq!(
            serde_json::to_value(&forgotten).expect("result"),
            serde_json::json!({ "bridge_id": "001788fffe123456", "removed": true })
        );
        assert_eq!(
            serde_json::to_value(HueForgetResult::default()).expect("result"),
            serde_json::json!({ "bridge_id": "", "removed": false })
        );
        let back: HueForgetResult =
            serde_json::from_value(serde_json::to_value(&forgotten).expect("result"))
                .expect("result");
        assert_eq!(back, forgotten);
    }

    #[test]
    fn hue_methods_decode_and_keep_their_names() {
        let cases: [(&str, Request, serde_json::Value); 4] = [
            (
                "hue.discover",
                Request::HueDiscover(HueDiscoverParams {
                    timeout_ms: Some(1000),
                }),
                serde_json::json!({ "timeout_ms": 1000 }),
            ),
            (
                "hue.pair",
                Request::HuePair(HuePairParams {
                    host: Some("192.168.1.2".to_owned()),
                    bridge_id: None,
                }),
                serde_json::json!({ "host": "192.168.1.2" }),
            ),
            (
                "hue.list",
                Request::HueList(HueListParams {}),
                serde_json::json!({}),
            ),
            (
                "hue.forget",
                Request::HueForget(HueForarParams {
                    bridge_id: "001788fffe123456".to_owned(),
                }),
                serde_json::json!({ "bridge_id": "001788fffe123456" }),
            ),
        ];
        for (name, request, params) in cases {
            assert!(METHODS.contains(&name), "{name} is a contract method");
            assert_eq!(request.method(), name);
            let bytes = serde_json::to_vec(
                &serde_json::json!({ "jsonrpc": "2.0", "id": 7, "method": name, "params": params }),
            )
            .expect("request");
            let (id, decoded) = decode_request(&bytes).expect("decode");
            assert_eq!(id, Some(RpcId::Number(7)));
            assert_eq!(decoded, request, "{name}");
            // The typed request serializes back to the same envelope.
            assert_eq!(
                serde_json::to_value(&request).expect("request"),
                serde_json::json!({ "method": name, "params": params })
            );
        }
        // No params at all means `{}`.
        let (id, decoded) =
            decode_request(br#"{"jsonrpc":"2.0","id":"a","method":"hue.list"}"#).expect("decode");
        assert_eq!(id, Some(RpcId::String("a".to_owned())));
        assert_eq!(decoded, Request::HueList(HueListParams {}));
        // A bad value is `invalid_params` for that method, with the request id.
        let (id, err) = decode_request(
            br#"{"jsonrpc":"2.0","id":3,"method":"hue.discover","params":{"timeout_ms":"soon"}}"#,
        )
        .expect_err("a string is not a timeout");
        assert_eq!(id, Some(RpcId::Number(3)));
        assert_eq!(err.code(), ErrorCode::InvalidParams);
        assert!(err.message().contains("hue.discover"), "{}", err.message());
    }

    #[test]
    fn hue_responses_and_reasons_encode() {
        let pair = HuePairResult {
            bridge: bridge(true),
            warnings: Vec::new(),
        };
        let bytes = encode_response(Some(RpcId::Number(1)), &Ok(Response::HuePair(pair.clone())));
        let value: serde_json::Value = serde_json::from_slice(&bytes).expect("response");
        assert_eq!(
            value["result"],
            serde_json::to_value(&pair).expect("result")
        );
        let bytes = encode_response(
            Some(RpcId::Number(1)),
            &Ok(Response::HueBridges(HueBridgesResult::default())),
        );
        let value: serde_json::Value = serde_json::from_slice(&bytes).expect("response");
        assert_eq!(value["result"], serde_json::json!({ "bridges": [] }));
        let bytes = encode_response(
            Some(RpcId::Number(1)),
            &Ok(Response::HueForget(HueForgetResult::default())),
        );
        let value: serde_json::Value = serde_json::from_slice(&bytes).expect("response");
        assert_eq!(
            value["result"],
            serde_json::json!({ "bridge_id": "", "removed": false })
        );

        // The link-button refusal keeps its code, reason and hint on the wire.
        let err = Error::permission_denied("the link button was not pressed")
            .with_reason(hue_reasons::LINK_BUTTON)
            .with_hint("Press the button on the bridge.");
        let wire = rpc_error_from(&err);
        assert_eq!(wire.code, -32003);
        assert_eq!(wire.data.code, ErrorCode::PermissionDenied);
        assert_eq!(wire.data.reason.as_deref(), Some(hue_reasons::LINK_BUTTON));
        assert_eq!(
            wire.data.hint.as_deref(),
            Some("Press the button on the bridge.")
        );
        assert_eq!(wire.into_error().reason(), Some(hue_reasons::LINK_BUTTON));
    }

    #[test]
    fn hue_selection_picks_the_only_unpaired_bridge() {
        let a = HueBridge {
            bridge_id: "aaaaaaaaaaaaaaaa".to_owned(),
            host: "192.168.1.2".to_owned(),
            ..bridge(true)
        };
        let b = HueBridge {
            bridge_id: "bbbbbbbbbbbbbbbb".to_owned(),
            host: "192.168.1.3".to_owned(),
            ..bridge(false)
        };
        let c = HueBridge {
            bridge_id: "cccccccccccccccc".to_owned(),
            host: "192.168.1.4".to_owned(),
            ..bridge(false)
        };

        // One unpaired bridge among paired ones, whichever order they come in.
        assert_eq!(
            select_unpaired_hue_bridge(&[a.clone(), b.clone()])
                .expect("one unpaired")
                .host,
            "192.168.1.3"
        );
        assert_eq!(
            select_unpaired_hue_bridge(&[b.clone(), a.clone()])
                .expect("one unpaired")
                .bridge_id,
            b.bridge_id
        );

        // None: nothing found, or everything paired already.
        for bridges in [&[][..], &[a.clone(), a.clone()][..]] {
            let err = select_unpaired_hue_bridge(bridges).expect_err("nothing to pair");
            assert_eq!(err.code(), ErrorCode::NotFound);
            assert_eq!(err.reason(), Some(hue_reasons::NO_BRIDGE));
        }
        let err = select_unpaired_hue_bridge(std::slice::from_ref(&a)).expect_err("already paired");
        assert!(
            err.message().contains("already paired"),
            "{}",
            err.message()
        );

        // Several: the hint lists their hosts and only theirs.
        let err =
            select_unpaired_hue_bridge(&[a.clone(), b.clone(), c.clone()]).expect_err("ambiguous");
        assert_eq!(err.code(), ErrorCode::InvalidParams);
        assert_eq!(err.reason(), Some(hue_reasons::AMBIGUOUS));
        let hint = err.hint().expect("a hint");
        assert!(
            hint.contains("192.168.1.3") && hint.contains("192.168.1.4"),
            "{hint}"
        );
        assert!(!hint.contains("192.168.1.2"), "{hint}");

        // Ids match case-insensitively; an unknown id is `no_bridge`.
        let bridges = [a.clone(), b.clone()];
        let found = find_hue_bridge(&bridges, " BBBBBBBBBBBBBBBB ").expect("found");
        assert_eq!(found.bridge_id, "bbbbbbbbbbbbbbbb");
        assert!(hue_bridge_by_id(&bridges, "AAAAAAAAAAAAAAAA").is_some());
        let err =
            find_hue_bridge(std::slice::from_ref(&a), "dddddddddddddddd").expect_err("unknown");
        assert_eq!(
            (err.code(), err.reason()),
            (ErrorCode::NotFound, Some(hue_reasons::NO_BRIDGE))
        );
    }
}
