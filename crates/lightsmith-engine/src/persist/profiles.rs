// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! Named profile storage under `profiles\<name>.toml` (design D8, D10, D12).

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

use lightsmith_core::paths::normalize_profile_name;
use lightsmith_core::{Error, Result};
use lightsmith_proto::types::{
    ProfileSummary, ProfilesSaveResult, ScenePreview, check_scene_display_name, check_scene_icon,
};
use time::OffsetDateTime;

use crate::hooks::{DesiredSnapshot, EffectProvider};
use crate::persist::io::{atomic_write, format_rfc3339, map_io_error};
use crate::persist::lock;
use crate::persist::preview;
use crate::persist::schema::{ParsedProfile, ProfileMeta, parse_profile_file, serialize_profile};

/// A change to scene metadata. Each field: `None` leaves the stored value unchanged,
/// `Some(None)` clears it and `Some(Some(v))` sets it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MetaPatch {
    pub display_name: Option<Option<String>>,
    pub icon: Option<Option<String>>,
    pub order: Option<Option<i32>>,
}

impl MetaPatch {
    /// Validate every value that is being set (`invalid_params` on a bad one) and trim the
    /// display name.
    pub fn validated(mut self) -> Result<MetaPatch> {
        if let Some(Some(name)) = &self.display_name {
            self.display_name = Some(Some(check_scene_display_name(name)?));
        }
        if let Some(Some(icon)) = &self.icon {
            check_scene_icon(icon)?;
        }
        Ok(self)
    }

    fn apply(&self, meta: &mut ProfileMeta) {
        if let Some(v) = &self.display_name {
            meta.display_name.clone_from(v);
        }
        if let Some(v) = &self.icon {
            meta.icon.clone_from(v);
        }
        if let Some(v) = self.order {
            meta.order = v;
        }
    }
}

/// Cached result of parsing one profile file for `profiles.list`, keyed by mtime and size.
#[derive(Debug, Clone)]
struct CachedSummary {
    modified_at: Option<SystemTime>,
    len: u64,
    /// Whether effect previews were rendered with an effect provider.
    with_effects: bool,
    parsed: std::result::Result<(usize, ProfileMeta, ScenePreview), String>,
}

const ALLOWED_CHARS_DETAIL: &str =
    "allowed characters are a-z, 0-9, '-' and '_', starting with a letter or digit (1-64 chars)";

/// On-disk store for named lighting profiles (`profiles\<name>.toml`).
pub struct ProfileStore {
    profiles_dir: PathBuf,
    io_lock: Mutex<()>,
    /// `profiles.list` parse and preview cache by profile name (add-scenes design D4).
    cache: Mutex<HashMap<String, CachedSummary>>,
}

impl ProfileStore {
    /// Construct a store rooted at `profiles_dir`. Does not create the directory until first save.
    pub fn new(profiles_dir: PathBuf) -> ProfileStore {
        ProfileStore {
            profiles_dir,
            io_lock: Mutex::new(()),
            cache: Mutex::new(HashMap::new()),
        }
    }

    /// Directory holding profile files.
    pub fn profiles_dir(&self) -> &Path {
        &self.profiles_dir
    }

    /// List every `*.toml` profile in `profiles_dir` without previews of effect sources.
    /// See [`ProfileStore::list_with_previews`].
    pub fn list(&self) -> Result<Vec<ProfileSummary>> {
        self.list_with_previews(None)
    }

    /// List every `*.toml` profile in `profiles_dir`, sorted by `order` then name (entries
    /// without `order` last), each valid one with its scene metadata and colour preview.
    ///
    /// A missing directory returns an empty list. Corrupt or newer-schema files are still
    /// listed with `valid: Some(false)` and an `error` message. Parse results and previews
    /// are cached per file modification time and size.
    pub fn list_with_previews(
        &self,
        effects: Option<&dyn EffectProvider>,
    ) -> Result<Vec<ProfileSummary>> {
        let _guard = lock(&self.io_lock);
        let mut cache = lock(&self.cache);
        let mut seen = Vec::new();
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

            let modified_at = meta.modified().ok();
            let len = meta.len();
            let fresh = cache.get(&name).is_some_and(|c| {
                c.modified_at == modified_at
                    && c.len == len
                    && c.with_effects == effects.is_some()
                    && modified_at.is_some()
            });
            if !fresh {
                let parsed = match read_and_parse_profile(&name, &path) {
                    Ok(p) => Ok((
                        p.snapshot.len(),
                        p.meta,
                        preview::compute(&p.snapshot, effects),
                    )),
                    Err(err) => Err(err.message().to_owned()),
                };
                cache.insert(
                    name.clone(),
                    CachedSummary {
                        modified_at,
                        len,
                        with_effects: effects.is_some(),
                        parsed,
                    },
                );
            }
            seen.push(name.clone());
            let cached = &cache[&name];
            summaries.push(summary_from(name, modified, &cached.parsed));
        }

        cache.retain(|name, _| seen.contains(name));
        sort_summaries(&mut summaries);
        Ok(summaries)
    }

    /// Summary of one profile (uncached; used after a write).
    pub fn summary(
        &self,
        name: &str,
        effects: Option<&dyn EffectProvider>,
    ) -> Result<ProfileSummary> {
        let _guard = lock(&self.io_lock);
        let (normalized, path) = self.profile_path(name)?;
        let parsed = read_and_parse_profile(&normalized, &path)?;
        let modified = std::fs::metadata(&path)
            .and_then(|m| m.modified())
            .ok()
            .map(|t| format_rfc3339(OffsetDateTime::from(t)))
            .unwrap_or_default();
        let parsed = Ok((
            parsed.snapshot.len(),
            parsed.meta,
            preview::compute(&parsed.snapshot, effects),
        ));
        Ok(summary_from(normalized, modified, &parsed))
    }

    /// Change scene metadata of profile `name` (`profiles.set_meta`). The saved sources are
    /// kept. Fails with `not_found` (hint: the existing names) when the profile is missing.
    pub fn set_meta(&self, name: &str, patch: &MetaPatch) -> Result<()> {
        let _guard = lock(&self.io_lock);
        let (normalized, path) = self.profile_path(name)?;
        let mut parsed = match read_and_parse_profile(&normalized, &path) {
            Ok(p) => p,
            Err(err) if err.code() == lightsmith_core::ErrorCode::NotFound => {
                return Err(self.not_found_with_names(&normalized));
            }
            Err(err) => return Err(err),
        };
        patch.apply(&mut parsed.meta);
        let toml = serialize_profile(
            &parsed.snapshot,
            parsed.description.as_deref(),
            Some(&parsed.meta),
        )?;
        atomic_write(&path, toml.as_bytes())?;
        lock(&self.cache).remove(&normalized);
        Ok(())
    }

    /// `not_found` for profile `normalized`, with a hint listing the existing profile names.
    fn not_found_with_names(&self, normalized: &str) -> Error {
        let mut names: Vec<String> = std::fs::read_dir(&self.profiles_dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let path = e.path();
                let is_toml = path
                    .extension()
                    .and_then(|x| x.to_str())
                    .is_some_and(|x| x.eq_ignore_ascii_case("toml"));
                if !is_toml {
                    return None;
                }
                path.file_stem().and_then(|s| s.to_str()).map(str::to_owned)
            })
            .collect();
        names.sort();
        let err = Error::not_found(format!("profile '{normalized}' not found"));
        if names.is_empty() {
            err.with_hint("No scenes are saved yet. Save one with `lightsmith scene save <name>`.")
        } else {
            err.with_hint(format!("Existing profiles: {}.", names.join(", ")))
        }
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
        self.save_with_meta(name, snapshot, overwrite, &MetaPatch::default())
    }

    /// [`ProfileStore::save`] with scene metadata. On overwrite, metadata fields the patch
    /// leaves out keep their stored values (add-scenes design D3).
    pub fn save_with_meta(
        &self,
        name: &str,
        snapshot: &DesiredSnapshot,
        overwrite: bool,
        patch: &MetaPatch,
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

        // Keep the stored metadata (and description) of the file being replaced. An existing
        // file that no longer parses contributes nothing.
        let previous = if existed {
            read_and_parse_profile(&normalized, &path).ok()
        } else {
            None
        };
        let mut meta = previous
            .as_ref()
            .map(|p| p.meta.clone())
            .unwrap_or_default();
        patch.apply(&mut meta);
        let description = previous.as_ref().and_then(|p| p.description.as_deref());

        let toml = serialize_profile(snapshot, description, Some(&meta))?;
        atomic_write(&path, toml.as_bytes())?;
        lock(&self.cache).remove(&normalized);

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
        read_and_parse_profile(&normalized, &path).map(|p| p.snapshot)
    }

    /// Display names by profile name, for hints (`evening ("Evening")`).
    pub fn display_names(&self) -> Vec<(String, Option<String>)> {
        self.list()
            .unwrap_or_default()
            .into_iter()
            .map(|p| (p.name, p.display_name))
            .collect()
    }

    /// Delete profile `name` (normalized to lowercase). Returns `not_found` if missing.
    pub fn delete(&self, name: &str) -> Result<()> {
        let _guard = lock(&self.io_lock);
        let (normalized, path) = self.profile_path(name)?;
        lock(&self.cache).remove(&normalized);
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

/// Build a list entry from a cached parse result.
fn summary_from(
    name: String,
    modified: String,
    parsed: &std::result::Result<(usize, ProfileMeta, ScenePreview), String>,
) -> ProfileSummary {
    match parsed {
        Ok((device_count, meta, preview)) => ProfileSummary {
            name,
            modified,
            device_count: Some(*device_count),
            valid: Some(true),
            error: None,
            display_name: meta.display_name.clone(),
            icon: meta.icon.clone(),
            order: meta.order,
            preview: Some(preview.clone()),
        },
        Err(message) => ProfileSummary {
            name,
            modified,
            device_count: None,
            valid: Some(false),
            error: Some(message.clone()),
            display_name: None,
            icon: None,
            order: None,
            preview: None,
        },
    }
}

/// Sort by `order` (entries without one last), then by name.
fn sort_summaries(summaries: &mut [ProfileSummary]) {
    summaries.sort_by(|a, b| {
        let key = |s: &ProfileSummary| (s.order.is_none(), s.order.unwrap_or(0));
        key(a).cmp(&key(b)).then_with(|| a.name.cmp(&b.name))
    });
}

fn read_and_parse_profile(normalized: &str, path: &Path) -> Result<ParsedProfile> {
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

    parse_profile_file(normalized, &text)
}

fn map_profile_io_error(action: &str, normalized: &str, err: io::Error) -> Error {
    let msg = format!("failed to {action} profile '{normalized}': {err}");
    if err.kind() == io::ErrorKind::PermissionDenied {
        Error::permission_denied(msg).with_source(err)
    } else {
        Error::internal(msg).with_source(err)
    }
}
