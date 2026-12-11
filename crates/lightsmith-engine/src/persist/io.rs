// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! Atomic file writes, timestamped backup rotation, and I/O helpers (design D7, D12).

use std::fs::OpenOptions;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use lightsmith_core::{Error, Result};
use time::OffsetDateTime;
use time::format_description::FormatItem;
use time::format_description::well_known::Rfc3339;
use time::macros::format_description;

/// Maximum number of `.bak` backups retained for `state.toml`.
pub(crate) const MAX_BACKUPS: usize = 5;

const BACKUP_TS_FORMAT: &[FormatItem<'static>] =
    format_description!("[year][month][day]-[hour][minute][second]");

/// Atomically replace `path` with `bytes`.
///
/// Writes and `sync_all`s a temporary file in the same directory (creating missing parent
/// directories on demand with default inherited ACLs), closes the handle, and renames it
/// over `path`. On failure the temporary file is removed and any existing target file is
/// left intact.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));

    std::fs::create_dir_all(parent).map_err(|err| map_io_error("create directory", parent, err))?;

    let base_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| !n.is_empty())
        .unwrap_or("file");

    let (tmp_path, mut file) = create_temp_file(parent, base_name)?;

    let write_res = (|| -> io::Result<()> {
        file.write_all(bytes)?;
        file.sync_all()?;
        Ok(())
    })();
    drop(file);

    if let Err(err) = write_res {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(map_io_error("write temporary file", &tmp_path, err));
    }

    if let Err(err) = std::fs::rename(&tmp_path, path) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(map_io_error("replace file", path, err));
    }

    Ok(())
}

/// Rename a corrupt file at `path` to `<filename>.<YYYYMMDD-HHMMSS>.bak` and rotate
/// backups so at most [`MAX_BACKUPS`] remain.
pub(crate) fn backup_rename(path: &Path) -> Result<PathBuf> {
    let bak_path = next_backup_path(path)?;
    std::fs::rename(path, &bak_path).map_err(|err| map_io_error("back up file", path, err))?;
    rotate_backups(path);
    Ok(bak_path)
}

/// Copy `path` to `<filename>.<YYYYMMDD-HHMMSS>.bak` before overwriting it, and rotate
/// backups so at most [`MAX_BACKUPS`] remain. Returns `Ok(None)` if `path` does not exist.
pub(crate) fn backup_copy(path: &Path) -> Result<Option<PathBuf>> {
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(map_io_error("read file for backup", path, err)),
    };
    let bak_path = next_backup_path(path)?;
    atomic_write(&bak_path, &bytes)?;
    rotate_backups(path);
    Ok(Some(bak_path))
}

/// Format an [`OffsetDateTime`] as RFC 3339 UTC.
pub(crate) fn format_rfc3339(t: OffsetDateTime) -> String {
    t.format(&Rfc3339).unwrap_or_default()
}

/// Map an [`io::Error`] into a core [`Error`], preserving `permission_denied`.
pub(crate) fn map_io_error(action: &str, path: &Path, err: io::Error) -> Error {
    let msg = format!("failed to {action} '{}': {err}", path.display());
    if err.kind() == io::ErrorKind::PermissionDenied {
        Error::permission_denied(msg).with_source(err)
    } else {
        Error::internal(msg).with_source(err)
    }
}

fn create_temp_file(parent: &Path, base_name: &str) -> Result<(PathBuf, std::fs::File)> {
    const MAX_ATTEMPTS: usize = 32;
    for _ in 0..MAX_ATTEMPTS {
        let suffix = fastrand::u64(..);
        let tmp_path = parent.join(format!("{base_name}.{suffix:016x}.tmp"));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp_path)
        {
            Ok(file) => return Ok((tmp_path, file)),
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(map_io_error("create temporary file", &tmp_path, err)),
        }
    }
    Err(Error::internal(format!(
        "failed to allocate unique temporary file in '{}'",
        parent.display()
    )))
}

fn next_backup_path(path: &Path) -> Result<PathBuf> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| !n.is_empty())
        .ok_or_else(|| Error::internal(format!("invalid file path '{}'", path.display())))?;

    let ts = OffsetDateTime::now_utc()
        .format(BACKUP_TS_FORMAT)
        .unwrap_or_else(|_| "00000000-000000".to_owned());

    let primary = parent.join(format!("{file_name}.{ts}.bak"));
    if !primary.exists() {
        return Ok(primary);
    }

    for n in 1u32..=999 {
        let candidate = parent.join(format!("{file_name}.{ts}-{n}.bak"));
        if !candidate.exists() {
            return Ok(candidate);
        }
    }

    let suffix = fastrand::u32(..);
    Ok(parent.join(format!("{file_name}.{ts}-{suffix:08x}.bak")))
}

fn rotate_backups(path: &Path) {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let Some(file_name) = path.file_name().and_then(|n| n.to_str()) else {
        return;
    };

    let prefix = format!("{file_name}.");
    let entries = match std::fs::read_dir(parent) {
        Ok(entries) => entries,
        Err(err) => {
            tracing::warn!(
                dir = %parent.display(),
                error = %err,
                "failed to list directory for backup rotation"
            );
            return;
        }
    };

    let mut backups: Vec<(String, PathBuf)> = Vec::new();
    for entry in entries.flatten() {
        let entry_path = entry.path();
        if !entry.file_type().is_ok_and(|ft| ft.is_file()) {
            continue;
        }
        let Some(name) = entry_path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if let Some(stem) = name
            .strip_prefix(&prefix)
            .and_then(|rest| rest.strip_suffix(".bak"))
            && !stem.is_empty()
        {
            backups.push((stem.to_owned(), entry_path));
        }
    }

    if backups.len() <= MAX_BACKUPS {
        return;
    }

    // Compare by timestamp stem so `20261212-143025` sorts before `20261212-143025-1`.
    backups.sort_by(|a, b| a.0.cmp(&b.0));

    let excess = backups.len() - MAX_BACKUPS;
    for (_, old_path) in backups.into_iter().take(excess) {
        if let Err(err) = std::fs::remove_file(&old_path) {
            tracing::warn!(
                path = %old_path.display(),
                error = %err,
                "failed to delete old backup"
            );
        }
    }
}
