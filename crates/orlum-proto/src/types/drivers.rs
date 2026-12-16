// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! `drivers.*` and `packs.*` (openspec change add-runtime-device-packs): switch drivers and
//! try protocol packs while the daemon runs.

use orlum_core::{DeviceId, DeviceStatus};
use serde::{Deserialize, Serialize};

use super::Warning;

/// How far a driver has been confirmed on real hardware.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DriverStability {
    /// On by default.
    Verified,
    /// Not tested on real hardware. On by default; clients mark its devices.
    Experimental,
}

/// A published device, as far as a driver or pack entry needs it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DriverDevice {
    pub id: DeviceId,
    pub name: String,
    pub status: DeviceStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

/// Parameters for `drivers.list`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DriversListParams {}

/// One driver of the buses that are on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DriverEntry {
    /// The name `drivers.set` and `[drivers]` use. The id of a protocol pack is its name.
    pub name: String,
    pub bus: String,
    pub stability: DriverStability,
    /// Whether it may open devices.
    pub enabled: bool,
    /// Switching it takes full effect only after Orlum restarts.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub needs_restart: bool,
    /// Connected devices it drives, or would drive if it were on.
    #[serde(default)]
    pub devices: Vec<DriverDevice>,
}

/// Result of `drivers.list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DriversListResult {
    pub drivers: Vec<DriverEntry>,
}

/// Parameters for `drivers.set`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DriversSetParams {
    pub name: String,
    pub enabled: bool,
}

/// Result of `drivers.set`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DriversSetResult {
    pub driver: DriverEntry,
    /// Whether it was on before the call.
    pub previous: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<Warning>,
}

/// How a user protocol pack is loaded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PackState {
    /// In memory only; ends by itself.
    Trial,
    /// Stored in the `protocols` folder and loaded at every start.
    Kept,
}

/// A user protocol pack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackEntry {
    pub id: String,
    pub name: String,
    pub vendor: String,
    pub state: PackState,
    /// Whether it may open devices (a kept pack can be switched off with `drivers.set`).
    pub enabled: bool,
    /// What the author says about the source of the bytes. Orlum does not verify it.
    pub notes: String,
    /// SHA-256 of the pack's text, in hex.
    pub hash: String,
    /// The file of a kept pack.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// Seconds until a trial ends.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seconds_left: Option<u64>,
    /// `vid:pid` of every device the pack describes, in hex.
    pub usb_ids: Vec<String>,
    /// Connected devices it drives.
    #[serde(default)]
    pub devices: Vec<DriverDevice>,
}

/// Parameters for `packs.list`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PacksListParams {}

/// Result of `packs.list`: the user packs, the one on trial first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PacksListResult {
    pub packs: Vec<PackEntry>,
}

/// Parameters for `packs.try`: the pack's text. Never a path, so the service reads no file
/// that a normal user controls.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PacksTryParams {
    pub content: String,
}

/// Parameters for `packs.keep` and `packs.remove`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackIdParams {
    pub id: String,
}

/// Result of `packs.try` and `packs.keep`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackResult {
    pub pack: PackEntry,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<Warning>,
}

/// Result of `packs.remove`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PacksRemoveResult {
    pub id: String,
    /// What it was before.
    pub state: PackState,
}
