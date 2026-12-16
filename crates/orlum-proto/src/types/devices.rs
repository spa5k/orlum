// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! `devices.*` wire types.

use orlum_core::{
    Caps, DeviceId, DeviceInfo, DeviceStatus, Led, ModeInfo, PropertySpec, StatusInfo, ZoneShape,
};
use serde::{Deserialize, Serialize};

use super::Warning;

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
    /// Its driver was written from protocol notes and has not been confirmed on real hardware.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub experimental: bool,
    /// The driver behind it, as `drivers.set` takes it; for a graphics card the one of its
    /// lights. Absent from older daemons.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub driver: Option<String>,
    /// `driver` is switched off: nothing is sent to the device (or, for a graphics card, to
    /// its lights).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub switched_off: bool,
}

impl DeviceSummary {
    /// Build a [`DeviceSummary`] from a core [`DeviceInfo`] and [`StatusInfo`]. The caller
    /// sets `experimental`, `driver` and `switched_off`, which neither of them says.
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
            experimental: false,
            driver: None,
            switched_off: false,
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

    fn try_from(raw: RawResizeZoneParams) -> Result<Self, Self::Error> {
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
