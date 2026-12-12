// SPDX-License-Identifier: GPL-3.0-or-later
//! Typed IPC request, response, and notification wire types.

use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

use lightsmith_core::{
    Caps, DeviceId, DeviceInfo, DeviceStatus, EffectInfo, Error, ErrorCode, Led, ModeInfo,
    ModeSettings, Source, StatusInfo, ZoneShape,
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
    "events.subscribe",
    "diagnostics.conflicts",
];

/// All contract server notification names.
pub const EVENT_NAMES: &[&str] = &[
    "device.added",
    "device.changed",
    "device.removed",
    "device.error",
    "state.changed",
    "profile.changed",
];

/// Client category reported during `daemon.hello`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClientKind {
    Ui,
    Cli,
    Mcp,
    Other,
}

impl ClientKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ui => "ui",
            Self::Cli => "cli",
            Self::Mcp => "mcp",
            Self::Other => "other",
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

    fn from_str(s: &str) -> lightsmith_core::Result<Self> {
        match s {
            "ui" => Ok(Self::Ui),
            "cli" => Ok(Self::Cli),
            "mcp" => Ok(Self::Mcp),
            "other" => Ok(Self::Other),
            _ => Err(Error::invalid_params(format!("unknown client kind '{s}'"))
                .with_hint("Valid client kinds: ui, cli, mcp, other.")),
        }
    }
}

/// Validated client identity after `daemon.hello`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientInfo {
    pub name: String,
    pub kind: ClientKind,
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

/// Summary of one profile file in `profiles.list`.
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

/// Parameters for `profiles.save`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfilesSaveParams {
    pub name: String,
    pub overwrite: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selector: Option<String>,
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
    #[serde(rename = "events.subscribe")]
    EventsSubscribe(SubscribeParams),
    #[serde(rename = "diagnostics.conflicts")]
    DiagnosticsConflicts(ConflictsParams),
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
            Self::EventsSubscribe(_) => "events.subscribe",
            Self::DiagnosticsConflicts(_) => "diagnostics.conflicts",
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
    Subscribe(SubscribeResult),
    Conflicts(ConflictsResult),
}

/// Action reported by `profile.changed` notifications.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProfileAction {
    Loaded,
    Saved,
    Deleted,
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
        }
    }

    /// Associated device id, if this notification is device-scoped.
    pub fn device_id(&self) -> Option<&DeviceId> {
        match self {
            Self::DeviceAdded { device } | Self::DeviceChanged { device } => Some(&device.id),
            Self::DeviceRemoved { id }
            | Self::DeviceError { id, .. }
            | Self::StateChanged { id, .. } => Some(id),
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
