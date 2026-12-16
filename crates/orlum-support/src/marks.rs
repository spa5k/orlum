// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Timestamped capture marks (`marks.jsonl`, design D4).

#![forbid(unsafe_code)]

use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;

use orlum_core::{Error, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::session::{SupportStore, format_utc_rfc3339};

/// Kind of user action being marked during a capture.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MarkKind {
    /// Normal runtime setting change (DPI, lighting colour, polling rate, etc.).
    #[default]
    Normal,
    /// Anything inside a firmware updater (payloads omitted from analysis/bundle; never replayed).
    Firmware,
    /// Persistent save to device onboard memory/flash (analyzed, never replayed).
    Save,
}

impl MarkKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Firmware => "firmware",
            Self::Save => "save",
        }
    }
}

impl std::fmt::Display for MarkKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One line stored in `<session_dir>/marks.jsonl`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct MarkEntry {
    pub t_utc: String,
    pub t_unix_ns: i128,
    pub t_qpc: u64,
    pub label: String,
    pub kind: MarkKind,
}

/// Output of `support mark`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct MarkResult {
    pub session_id: String,
    pub index: usize,
    pub mark: MarkEntry,
}

/// Read all marks from `<session_dir>/marks.jsonl` (empty if no marks recorded yet).
pub fn read_marks(session_dir: &Path) -> Result<Vec<MarkEntry>> {
    let path = session_dir.join("marks.jsonl");
    if !path.is_file() {
        return Ok(Vec::new());
    }
    let raw = std::fs::read_to_string(&path).map_err(|e| {
        Error::internal(format!("failed to read '{}'", path.display())).with_source(e)
    })?;
    let mut out = Vec::new();
    for (idx, line) in raw.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let entry: MarkEntry = serde_json::from_str(trimmed).map_err(|e| {
            Error::internal(format!(
                "corrupted mark on line {} of '{}'",
                idx + 1,
                path.display()
            ))
            .with_source(e)
        })?;
        out.push(entry);
    }
    Ok(out)
}

/// Append a timestamped mark to `session_id` (or the latest session if `None`).
pub fn append_mark(
    store: &SupportStore,
    session_id: Option<&str>,
    label: &str,
    kind: MarkKind,
) -> Result<MarkResult> {
    let clean_label = label.trim();
    if clean_label.is_empty() {
        return Err(
            Error::invalid_params("mark label cannot be empty").with_hint(
                "Pass a short description of the change, e.g. `orlum support mark \"DPI 800\"`.",
            ),
        );
    }

    let resolved_id = store.resolve_session_id(session_id)?;
    let (dir, _meta) = store.load_session(&resolved_id)?;
    let existing = read_marks(&dir)?;

    let now = OffsetDateTime::now_utc();
    let entry = MarkEntry {
        t_utc: format_utc_rfc3339(now),
        t_unix_ns: now.unix_timestamp_nanos(),
        t_qpc: monotonic_ticks(),
        label: clean_label.to_owned(),
        kind,
    };

    let path = dir.join("marks.jsonl");
    let line = serde_json::to_string(&entry)
        .map_err(|e| Error::internal("failed to serialize mark").with_source(e))?;
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|e| {
            Error::internal(format!("failed to open '{}'", path.display())).with_source(e)
        })?;
    writeln!(file, "{line}").map_err(|e| {
        Error::internal(format!("failed to append to '{}'", path.display())).with_source(e)
    })?;

    Ok(MarkResult {
        session_id: resolved_id,
        index: existing.len() + 1,
        mark: entry,
    })
}

fn monotonic_ticks() -> u64 {
    #[cfg(windows)]
    {
        crate::enumerate_win::qpc_now()
    }
    #[cfg(not(windows))]
    {
        use std::sync::OnceLock;
        use std::time::Instant;
        static ORIGIN: OnceLock<Instant> = OnceLock::new();
        let origin = ORIGIN.get_or_init(Instant::now);
        u64::try_from(origin.elapsed().as_nanos()).unwrap_or(u64::MAX)
    }
}
