// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! `profiles.*` wire types and profile metadata checks.

use orlum_core::{Error, Rgb, Source};
use serde::{Deserialize, Serialize};

/// Parameters for `profiles.list`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfilesListParams {}

/// Summary of one profile file in `profiles.list`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProfileSummary {
    pub name: String,
    pub modified: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_count: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub valid: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// Human-readable profile name from the file's `[meta]` table.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    /// Profile icon id (one of [`PROFILE_ICONS`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// Sort key; lists sort by `order`, then `name`, entries without `order` last.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order: Option<i32>,
    /// Colour preview computed by the daemon (valid profiles only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview: Option<ProfilePreview>,
}

/// Colour preview of a saved profile: 1-16 representative colours with brightness applied.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProfilePreview {
    pub colors: Vec<Rgb>,
    pub lights_on: bool,
    /// What the lit devices show, when all of them show the same, so a UI can draw it moving.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look: Option<ProfileLook>,
}

/// A source with its brightness.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProfileLook {
    pub source: Source,
    pub brightness: f32,
}

/// Profile icon ids accepted in `[meta] icon` and `profiles.set_meta`. UIs map each to a glyph
/// and fall back to `scene` for an id they do not know.
pub const PROFILE_ICONS: &[&str] = &[
    "scene", "power", "work", "moon", "sun", "game", "film", "music", "focus", "party", "sleep",
    "heart", "fire", "water", "star", "leaf", "cloud",
];

/// Longest display name, in characters, after trimming.
pub const PROFILE_DISPLAY_NAME_MAX: usize = 48;

/// Validate a display name: 1-48 characters after trimming, no control characters.
/// Returns the trimmed name.
pub fn check_profile_display_name(value: &str) -> orlum_core::Result<String> {
    let trimmed = value.trim();
    let len = trimmed.chars().count();
    if len == 0 {
        return Err(Error::invalid_params("display_name cannot be empty")
            .with_hint("Use 1-48 characters, for example \"Evening\"."));
    }
    if len > PROFILE_DISPLAY_NAME_MAX {
        return Err(Error::invalid_params(format!(
            "display_name is {len} characters; the limit is {PROFILE_DISPLAY_NAME_MAX}"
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

/// Validate a profile icon id against [`PROFILE_ICONS`].
pub fn check_profile_icon(value: &str) -> orlum_core::Result<()> {
    if PROFILE_ICONS.contains(&value) {
        Ok(())
    } else {
        Err(Error::invalid_params(format!("unknown icon '{value}'"))
            .with_hint(format!("Valid icons: {}.", PROFILE_ICONS.join(", "))))
    }
}

/// Result of `profiles.list`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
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
fn present_or_null<'de, D, T>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

/// Parameters for `profiles.ready_made`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfilesReadyMadeParams {}

/// One look that comes with Orlum. `profiles.add` saves it as a profile of the same name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReadyMadeProfile {
    pub name: String,
    pub display_name: String,
    /// One short line on how it looks.
    pub description: String,
    /// Icon id (one of [`PROFILE_ICONS`]).
    pub icon: String,
    /// What every light shows; an effect's `params` hold only those that are not the default.
    pub source: Source,
    pub brightness: f32,
}

/// Result of `profiles.ready_made`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ProfilesReadyMadeResult {
    pub profiles: Vec<ReadyMadeProfile>,
}

/// Parameters for `profiles.add`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfilesAddParams {
    /// Names from `profiles.ready_made`.
    pub names: Vec<String>,
    /// Replace profiles that already have these names.
    #[serde(default)]
    pub overwrite: bool,
}

/// Result of `profiles.add`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfilesAddResult {
    pub created: Vec<String>,
    /// Left alone because a profile of that name exists.
    pub skipped: Vec<String>,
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
