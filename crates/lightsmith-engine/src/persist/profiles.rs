// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! Named profile storage under `profiles\<name>.toml` (design D8, D10, D12).

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use lightsmith_core::paths::normalize_profile_name;
use lightsmith_core::{Error, Result};
use lightsmith_proto::types::{ProfileSummary, ProfilesSaveResult};
use time::OffsetDateTime;

use crate::hooks::DesiredSnapshot;
use crate::persist::io::{atomic_write, format_rfc3339, map_io_error};
use crate::persist::lock;
use crate::persist::schema::{parse_profile_snapshot, serialize_snapshot};

const ALLOWED_CHARS_DETAIL: &str =
    "allowed characters are a-z, 0-9, '-' and '_', starting with a letter or digit (1-64 chars)";

/// On-disk store for named lighting profiles (`profiles\<name>.toml`).
pub struct ProfileStore {
    profiles_dir: PathBuf,
    io_lock: Mutex<()>,
}

impl ProfileStore {
    /// Construct a store rooted at `profiles_dir`. Does not create the directory until first save.
    pub fn new(profiles_dir: PathBuf) -> ProfileStore {
        ProfileStore {
            profiles_dir,
            io_lock: Mutex::new(()),
        }
    }

    /// Directory holding profile files.
    pub fn profiles_dir(&self) -> &Path {
        &self.profiles_dir
    }

    /// List every `*.toml` profile in `profiles_dir`, sorted ascending by name.
    ///
    /// A missing directory returns an empty list. Corrupt or newer-schema files are still
    /// listed with `valid: Some(false)` and an `error` message.
    pub fn list(&self) -> Result<Vec<ProfileSummary>> {
        let _guard = lock(&self.io_lock);
        let entries = match std::fs::read_dir(&self.profiles_dir) {
            Ok(e) => e,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(err) => {
                return Err(map_io_error(
                    "list profiles directory",
                    &self.profiles_dir,
                    err,
                ));
            }
        };

        let mut summaries = Vec::new();
        for entry in entries {
            let entry = match entry {
                Ok(e) => e,
                Err(err) => {
                    tracing::warn!(error = %err, "failed to read profiles directory entry");
                    continue;
                }
            };
            let path = entry.path();
            let meta = match entry.metadata() {
                Ok(m) if m.is_file() => m,
                _ => continue,
            };
            let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
                continue;
            };
            if !ext.eq_ignore_ascii_case("toml") {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            if stem.is_empty() {
                continue;
            }

            let name = stem.to_owned();
            let modified = meta
                .modified()
                .ok()
                .map(|t| format_rfc3339(OffsetDateTime::from(t)))
                .unwrap_or_default();

            let summary = match read_and_parse_profile(&name, &path) {
                Ok(snapshot) => ProfileSummary {
                    name,
                    modified,
                    device_count: Some(snapshot.len()),
                    valid: Some(true),
                    error: None,
                },
                Err(err) => ProfileSummary {
                    name,
                    modified,
                    device_count: None,
                    valid: Some(false),
                    error: Some(err.message().to_owned()),
                },
            };
            summaries.push(summary);
        }

        summaries.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(summaries)
    }

    /// Save `snapshot` as profile `name` (normalized to lowercase).
    ///
    /// Fails with `already_exists` (hint `use --force or overwrite:true`) when a profile with
    /// that name already exists and `overwrite` is `false`.
    pub fn save(
        &self,
        name: &str,
        snapshot: &DesiredSnapshot,
        overwrite: bool,
    ) -> Result<ProfilesSaveResult> {
        let _guard = lock(&self.io_lock);
        let (normalized, path) = self.profile_path(name)?;

        let existed = match std::fs::metadata(&path) {
            Ok(_) => true,
            Err(err) if err.kind() == io::ErrorKind::NotFound => false,
            Err(err) => return Err(map_profile_io_error("check", &normalized, err)),
        };

        if existed && !overwrite {
            return Err(
                Error::already_exists(format!("profile '{normalized}' already exists"))
                    .with_hint("use --force or overwrite:true"),
            );
        }

        let toml = serialize_snapshot(snapshot, None)?;
        atomic_write(&path, toml.as_bytes())?;

        Ok(ProfilesSaveResult {
            name: normalized,
            overwritten: existed,
        })
    }

    /// Load and validate profile `name` (normalized to lowercase).
    ///
    /// Returns `not_found` when missing, `unsupported` for a newer schema, and
    /// `invalid_params` for corrupt or invalid content.
    pub fn load(&self, name: &str) -> Result<DesiredSnapshot> {
        let _guard = lock(&self.io_lock);
        let (normalized, path) = self.profile_path(name)?;
        read_and_parse_profile(&normalized, &path)
    }

    /// Delete profile `name` (normalized to lowercase). Returns `not_found` if missing.
    pub fn delete(&self, name: &str) -> Result<()> {
        let _guard = lock(&self.io_lock);
        let (normalized, path) = self.profile_path(name)?;
        match std::fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Err(Error::not_found(format!(
                "profile '{normalized}' not found"
            ))),
            Err(err) => Err(map_profile_io_error("delete", &normalized, err)),
        }
    }

    /// The single validated name-to-path mapping (design D12).
    fn profile_path(&self, name: &str) -> Result<(String, PathBuf)> {
        let normalized = normalize_name(name)?;
        let path = self.profiles_dir.join(format!("{normalized}.toml"));
        Ok((normalized, path))
    }
}

/// Validate and lowercase a profile name, ensuring the error states allowed characters.
pub(crate) fn normalize_name(name: &str) -> Result<String> {
    normalize_profile_name(name).map_err(|err| {
        let msg = if err.message().contains("a-z") {
            err.message().to_owned()
        } else {
            format!("{}; {ALLOWED_CHARS_DETAIL}", err.message())
        };
        let mut out = Error::invalid_params(msg);
        if let Some(hint) = err.hint() {
            out = out.with_hint(hint.to_owned());
        } else {
            out = out.with_hint(
                "Use 1-64 characters from a-z, 0-9, '-' and '_', starting with a letter or digit.",
            );
        }
        out
    })
}

fn read_and_parse_profile(normalized: &str, path: &Path) -> Result<DesiredSnapshot> {
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            return Err(
                Error::not_found(format!("profile '{normalized}' not found"))
                    .with_hint("Run `lightsmith profile list` to see available profiles."),
            );
        }
        Err(err) => return Err(map_profile_io_error("read", normalized, err)),
    };

    let text = String::from_utf8(bytes)
        .map_err(|_| Error::invalid_params(format!("profile '{normalized}' is not valid UTF-8")))?;

    parse_profile_snapshot(normalized, &text)
}

fn map_profile_io_error(action: &str, normalized: &str, err: io::Error) -> Error {
    let msg = format!("failed to {action} profile '{normalized}': {err}");
    if err.kind() == io::ErrorKind::PermissionDenied {
        Error::permission_denied(msg).with_source(err)
    } else {
        Error::internal(msg).with_source(err)
    }
}
