// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Named profile storage under `profiles\<name>.toml` (design D8, D10, D12).

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

use orlum_core::paths::normalize_profile_name;
use orlum_core::{Error, Result};
use orlum_proto::types::{
    ProfilePreview, ProfileSummary, ProfilesSaveResult, check_profile_display_name,
    check_profile_icon,
};
use time::OffsetDateTime;

use crate::hooks::{DesiredSnapshot, EffectProvider};
use crate::persist::io::{atomic_write, format_rfc3339, map_io_error};
use crate::persist::lock;
use crate::persist::preview;
use crate::persist::schema::{ParsedProfile, ProfileMeta, parse_profile_file, serialize_profile};

/// A change to profile metadata. Each field: `None` leaves the stored value unchanged,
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
    pub fn validated(mut self) -> Result<Self> {
        if let Some(Some(name)) = &self.display_name {
            self.display_name = Some(Some(check_profile_display_name(name)?));
        }
        if let Some(Some(icon)) = &self.icon {
            check_profile_icon(icon)?;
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
#[derive(Debug)]
struct CachedSummary {
    modified_at: Option<SystemTime>,
    len: u64,
    /// Whether effect previews were rendered with an effect provider.
    with_effects: bool,
    parsed: Result<(usize, ProfileMeta, ProfilePreview)>,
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
    pub fn new(profiles_dir: PathBuf) -> Self {
        Self {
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
    /// without `order` last), each valid one with its profile metadata and colour preview.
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
                .map_or_default(|t| format_rfc3339(OffsetDateTime::from(t)));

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
                    Err(err) => Err(err),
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
            .map_or_default(|t| format_rfc3339(OffsetDateTime::from(t)));
        let parsed = Ok((
            parsed.snapshot.len(),
            parsed.meta,
            preview::compute(&parsed.snapshot, effects),
        ));
        Ok(summary_from(normalized, modified, &parsed))
    }

    /// Change profile metadata of profile `name` (`profiles.set_meta`). The saved sources are
    /// kept. Fails with `not_found` (hint: the existing names) when the profile is missing.
    pub fn set_meta(&self, name: &str, patch: &MetaPatch) -> Result<()> {
        let _guard = lock(&self.io_lock);
        let (normalized, path) = self.profile_path(name)?;
        let mut parsed = match read_and_parse_profile(&normalized, &path) {
            Ok(p) => p,
            Err(err) if err.code() == orlum_core::ErrorCode::NotFound => {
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
            err.with_hint("No profiles are saved yet. Save one with `orlum profile save <name>`.")
        } else {
            err.with_hint(format!("Existing profiles: {}.", names.join(", ")))
        }
    }

    /// Save `snapshot` as profile `name` (normalized to lowercase).
    ///
    /// Fails with `already_exists` when a profile with
    /// that name already exists and `overwrite` is `false`.
    pub fn save(
        &self,
        name: &str,
        snapshot: &DesiredSnapshot,
        overwrite: bool,
    ) -> Result<ProfilesSaveResult> {
        self.save_with_meta(name, snapshot, overwrite, &MetaPatch::default())
    }

    /// [`ProfileStore::save`] with profile metadata. On overwrite, metadata fields the patch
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
                    .with_hint("Pick another name, or replace it: `--force` in the CLI, `overwrite: true` over IPC and MCP."),
            );
        }

        // Keep the stored metadata (and description) of the file being replaced. An existing
        // file that no longer parses contributes nothing.
        let previous = if existed {
            read_and_parse_profile(&normalized, &path).ok()
        } else {
            None
        };
        let mut meta = previous.as_ref().map_or_default(|p| p.meta.clone());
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

    /// The profile `wanted` means: the one with that name, else the only one with that
    /// display name ("Movie night"), ignoring case. People say the display name, and it is
    /// what the app shows.
    pub fn resolve(&self, wanted: &str) -> Result<String> {
        let by_name = self.profile_path(wanted);
        if let Ok((name, path)) = &by_name
            && path.is_file()
        {
            return Ok(name.clone());
        }
        let folded = wanted.trim().to_lowercase();
        let found: Vec<String> = self
            .display_names()
            .into_iter()
            .filter(|(_, d)| d.as_ref().is_some_and(|d| d.to_lowercase() == folded))
            .map(|(name, _)| name)
            .collect();
        match (found.as_slice(), by_name) {
            ([one], _) => Ok(one.clone()),
            ([], Ok((name, _))) => Err(self.not_found_with_names(&name)),
            // Not a possible name, so it was meant as a display name: show what there is.
            ([], Err(e)) => {
                let missing = self.not_found_with_names(wanted.trim());
                Err(match missing.hint() {
                    Some(names) => {
                        Error::invalid_params(format!("no profile is called '{}'", wanted.trim()))
                            .with_hint(names.to_owned())
                    }
                    None => e,
                })
            }
            (many, _) => Err(Error::invalid_params(format!(
                "more than one profile is called '{}'",
                wanted.trim()
            ))
            .with_hint(format!("Use the name instead: {}.", many.join(", ")))),
        }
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
            Err(err) if err.kind() == io::ErrorKind::NotFound => {
                Err(self.not_found_with_names(&normalized))
            }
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
    parsed: &Result<(usize, ProfileMeta, ProfilePreview)>,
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
        Err(err) => ProfileSummary {
            name,
            modified,
            device_count: None,
            valid: Some(false),
            error: Some(err.to_string()),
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
                    .with_hint("Run `orlum profile list` to see available profiles."),
            );
        }
        Err(err) => return Err(map_profile_io_error("read", normalized, err)),
    };

    let text = String::from_utf8(bytes)
        .map_err(|_| Error::invalid_params(format!("profile '{normalized}' is not valid UTF-8")))?;

    parse_profile_file(normalized, &text)
}

fn map_profile_io_error(action: &str, normalized: &str, err: io::Error) -> Error {
    let msg = format!("failed to {action} profile '{normalized}'");
    if err.kind() == io::ErrorKind::PermissionDenied {
        Error::permission_denied(msg).with_source(err)
    } else {
        Error::internal(msg).with_source(err)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use orlum_core::ErrorCode;

    #[test]
    fn a_profile_is_found_by_its_name_or_its_display_name() {
        let dir = std::env::temp_dir().join(format!("orlum-resolve-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let store = ProfileStore::new(dir.clone());
        let save = |name: &str, display: &str| {
            let patch = MetaPatch {
                display_name: Some(Some(display.to_owned())),
                ..MetaPatch::default()
            };
            store
                .save_with_meta(name, &DesiredSnapshot::default(), false, &patch)
                .expect("save");
        };
        save("film", "Movie night");
        save("work", "Desk");
        save("desk-2", "desk");
        // A name always wins over another profile's display name.
        save("late", "Work");

        assert_eq!(store.resolve("film").expect("name"), "film");
        assert_eq!(store.resolve(" movie NIGHT ").expect("display"), "film");
        assert_eq!(store.resolve("Work").expect("name first"), "work");
        let twice = store.resolve("Desk").expect_err("two");
        assert_eq!(twice.code(), ErrorCode::InvalidParams);
        assert!(twice.hint().is_some_and(|h| h.contains("desk-2")));
        let code = |name: &str| store.resolve(name).expect_err("missing").code();
        assert_eq!(code("party"), ErrorCode::NotFound);
        assert_eq!(code("../film"), ErrorCode::InvalidParams);
        std::fs::remove_dir_all(&dir).ok();
    }
}
