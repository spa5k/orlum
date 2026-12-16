// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Support session storage, lifecycle, and consent log (design D4).
//!
//! Sessions always live under the invoking user's profile (`%LOCALAPPDATA%\Orlum\support\`
//! or `$ORLUM_HOME\support\`), never under `%ProgramData%`.

#![forbid(unsafe_code)]

use std::path::{Path, PathBuf};

use orlum_core::paths::{Paths, Scope};
use orlum_core::{Error, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::enumerate::{DeviceEnumerator, enumerate_device_with_salt};
use crate::model::{DeviceEnumerateDoc, DeviceSelection, ToolMeta};
use crate::redact::{LocalSecrets, decode_salt_hex, generate_salt_hex};

/// Schema identifier for local `session.json` metadata.
pub const SESSION_SCHEMA: &str = "orlum.support.session.v1";

/// Device key persisted inside `session.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SessionDeviceKey {
    pub id: String,
    pub vid: String,
    pub pid: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manufacturer: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub product: Option<String>,
}

/// Record of an explicit consent-gated action taken in this session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ConsentEvent {
    pub t_utc: String,
    pub action: String,
    #[serde(default)]
    pub flags: Vec<String>,
    pub detail: String,
}

/// Metadata for the raw capture stored locally in the session folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CaptureRecord {
    pub filename: String,
    pub source: String,
    pub imported_at_utc: String,
    #[serde(default)]
    pub offset_ms: i64,
    pub file_size: u64,
    pub link_type: String,
}

/// Metadata recorded after a level 1 `support probe` run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProbeRecord {
    pub probed_at_utc: String,
    pub reports_attempted: usize,
    pub reports_succeeded: usize,
}

/// Metadata recorded after `support bundle` builds the bundle and archive.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct BundleRecord {
    pub zip_filename: String,
    pub zip_sha256: String,
    pub manifest_sha256: String,
    pub include_pcap: bool,
    pub include_standard_input: bool,
}

/// Approval bound to the exact bundle and manifest SHA-256 hashes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ApprovalRecord {
    pub approved_at_utc: String,
    pub bundle_sha256: String,
    pub manifest_sha256: String,
}

/// Local-only session state stored in `<root>\support\<session-id>\session.json`.
///
/// Never copied into a bundle (it holds the per-session redaction salt and original secret strings
/// needed for capture scrubbing and the fail-closed leftover scan).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionMeta {
    pub schema: String,
    pub session_id: String,
    pub created_utc: String,
    pub created_date_compact: String,
    pub device: SessionDeviceKey,
    pub redaction_salt_hex: String,
    pub tool_versions: ToolMeta,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capture: Option<CaptureRecord>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub probe: Option<ProbeRecord>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bundle: Option<BundleRecord>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approval: Option<ApprovalRecord>,
    #[serde(default)]
    pub consent_log: Vec<ConsentEvent>,
    #[serde(default)]
    pub local_secrets: LocalSecrets,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_instance_id: Option<String>,
}

impl SessionMeta {
    /// Decode the session's HMAC redaction salt bytes.
    pub fn salt_bytes(&self) -> Result<Vec<u8>> {
        decode_salt_hex(&self.redaction_salt_hex)
    }

    /// Record a consent-gated action in the session log.
    pub fn log_consent(&mut self, action: &str, flags: Vec<String>, detail: impl Into<String>) {
        self.consent_log.push(ConsentEvent {
            t_utc: now_utc_rfc3339(),
            action: action.to_owned(),
            flags,
            detail: detail.into(),
        });
    }

    /// Returns `true` if `approval` exists and matches the current `bundle` hashes.
    pub fn is_approved(&self) -> bool {
        let (Some(bundle), Some(approval)) = (&self.bundle, &self.approval) else {
            return false;
        };
        approval.bundle_sha256 == bundle.zip_sha256
            && approval.manifest_sha256 == bundle.manifest_sha256
    }
}

/// Output of `support session start`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StartSessionResult {
    pub session_id: String,
    pub session_dir: String,
    pub created_utc: String,
    pub device: SessionDeviceKey,
    pub enumerate_path: String,
}

/// One row in `support session list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SessionSummary {
    pub session_id: String,
    pub created_utc: String,
    pub device: SessionDeviceKey,
    pub marks_count: usize,
    pub has_capture: bool,
    pub has_analysis: bool,
    pub has_probe: bool,
    pub has_bundle: bool,
    pub approved: bool,
}

/// Output of `support session list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SessionListResult {
    pub support_root: String,
    pub sessions: Vec<SessionSummary>,
}

/// Output of `support session clean`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CleanSessionsResult {
    pub removed: Vec<String>,
}

/// Directory manager rooted at `<user_data_root>\support`.
#[derive(Debug, Clone)]
pub struct SupportStore {
    root: PathBuf,
}

impl SupportStore {
    /// Resolve the user-scoped support directory (`%LOCALAPPDATA%\Orlum\support`, or
    /// `%ORLUM_HOME%\support`). Never uses `%ProgramData%`.
    pub fn default_user() -> Result<Self> {
        let paths = Paths::resolve(Scope::User)?;
        Ok(Self {
            root: paths.root().join("support"),
        })
    }

    /// Construct a store rooted at an explicit directory (useful for tests).
    pub fn from_root(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Resolve and validate `<root>\<session_id>`.
    pub fn session_dir(&self, session_id: &str) -> Result<PathBuf> {
        validate_session_id(session_id)?;
        Ok(self.root.join(session_id))
    }

    /// Load `session.json` for `session_id`, failing with `not_found` if absent.
    pub fn load_session(&self, session_id: &str) -> Result<(PathBuf, SessionMeta)> {
        let dir = self.session_dir(session_id)?;
        let meta_path = dir.join("session.json");
        if !meta_path.is_file() {
            return Err(
                Error::not_found(format!("support session '{session_id}' not found")).with_hint(
                    "Run `orlum support session list` to see available sessions, or `orlum support session start` to create one.",
                ),
            );
        }
        let raw = std::fs::read_to_string(&meta_path).map_err(|e| {
            Error::internal(format!("failed to read '{}'", meta_path.display())).with_source(e)
        })?;
        let meta: SessionMeta = serde_json::from_str(&raw).map_err(|e| {
            Error::internal(format!(
                "corrupted session metadata '{}'",
                meta_path.display()
            ))
            .with_source(e)
        })?;
        Ok((dir, meta))
    }

    /// Persist `session.json` deterministically.
    pub fn save_session(&self, dir: &Path, meta: &SessionMeta) -> Result<()> {
        let meta_path = dir.join("session.json");
        let text = serde_json::to_string_pretty(meta)
            .map_err(|e| Error::internal("failed to serialize session.json").with_source(e))?;
        std::fs::write(&meta_path, format!("{text}\n")).map_err(|e| {
            Error::internal(format!("failed to write '{}'", meta_path.display())).with_source(e)
        })
    }

    /// Load `enumerate.json` for a session.
    pub fn load_enumerate(&self, session_dir: &Path) -> Result<DeviceEnumerateDoc> {
        let path = session_dir.join("enumerate.json");
        if !path.is_file() {
            return Err(Error::not_found(format!(
                "enumeration file '{}' is missing",
                path.display()
            )));
        }
        let raw = std::fs::read_to_string(&path).map_err(|e| {
            Error::internal(format!("failed to read '{}'", path.display())).with_source(e)
        })?;
        serde_json::from_str(&raw)
            .map_err(|e| Error::internal(format!("corrupted '{}'", path.display())).with_source(e))
    }

    /// Return the most recently created session id, or `not_found` with a hint naming
    /// `support session start`.
    pub fn latest_session_id(&self) -> Result<String> {
        let list = list_sessions(self)?;
        list.sessions
            .into_iter()
            .next()
            .map(|s| s.session_id)
            .ok_or_else(|| {
                Error::not_found("no support session exists yet").with_hint(
                    "Start one first with `orlum support session start --vid <vid> --pid <pid>`.",
                )
            })
    }

    /// Resolve an explicit session id or fall back to the latest session.
    pub fn resolve_session_id(&self, session_id: Option<&str>) -> Result<String> {
        match session_id {
            Some(id) => {
                validate_session_id(id)?;
                Ok(id.to_owned())
            }
            None => self.latest_session_id(),
        }
    }
}

/// Start a new support session for `selection`: passively enumerate the device, generate a fresh
/// per-session redaction salt, write `session.json` and `enumerate.json`.
pub fn start_session(
    store: &SupportStore,
    enumerator: &dyn DeviceEnumerator,
    selection: &DeviceSelection,
    slug: Option<&str>,
) -> Result<StartSessionResult> {
    let clean_slug = match slug {
        Some(s) => Some(validate_slug(s)?),
        None => None,
    };

    let salt_hex = generate_salt_hex();
    let salt_bytes = decode_salt_hex(&salt_hex)?;
    let (doc, secrets, raw) = enumerate_device_with_salt(enumerator, selection, salt_bytes)?;

    let now = OffsetDateTime::now_utc();
    let created_utc = format_utc_rfc3339(now);
    let date_compact = format!(
        "{:04}{:02}{:02}",
        now.year(),
        u8::from(now.month()),
        now.day()
    );
    let prefix = format!(
        "{date_compact}-{:02}{:02}-{}-{}",
        now.hour(),
        now.minute(),
        doc.device.vid,
        doc.device.pid
    );
    let base_id = match clean_slug {
        Some(s) => format!("{prefix}-{s}"),
        None => prefix,
    };

    std::fs::create_dir_all(store.root()).map_err(|e| {
        Error::internal(format!(
            "failed to create support directory '{}'",
            store.root().display()
        ))
        .with_source(e)
    })?;

    let mut session_id = base_id.clone();
    let mut suffix = 2u32;
    while store.root().join(&session_id).exists() {
        session_id = format!("{base_id}-{suffix}");
        suffix += 1;
    }

    let dir = store.root().join(&session_id);
    std::fs::create_dir_all(&dir).map_err(|e| {
        Error::internal(format!(
            "failed to create session directory '{}'",
            dir.display()
        ))
        .with_source(e)
    })?;

    let device_key = SessionDeviceKey {
        id: doc.device.id.clone(),
        vid: doc.device.vid.clone(),
        pid: doc.device.pid.clone(),
        manufacturer: doc.device.manufacturer.clone(),
        product: doc.device.product.clone(),
    };

    let meta = SessionMeta {
        schema: SESSION_SCHEMA.to_owned(),
        session_id: session_id.clone(),
        created_utc: created_utc.clone(),
        created_date_compact: date_compact,
        device: device_key.clone(),
        redaction_salt_hex: salt_hex,
        tool_versions: ToolMeta::current(),
        capture: None,
        probe: None,
        bundle: None,
        approval: None,
        consent_log: Vec::new(),
        local_secrets: secrets,
        local_instance_id: Some(raw.instance_id),
    };

    let enum_path = dir.join("enumerate.json");
    let enum_json = serde_json::to_string_pretty(&doc)
        .map_err(|e| Error::internal("failed to serialize enumerate.json").with_source(e))?;
    std::fs::write(&enum_path, format!("{enum_json}\n")).map_err(|e| {
        Error::internal(format!("failed to write '{}'", enum_path.display())).with_source(e)
    })?;

    store.save_session(&dir, &meta)?;

    Ok(StartSessionResult {
        session_id,
        session_dir: dir.display().to_string(),
        created_utc,
        device: device_key,
        enumerate_path: enum_path.display().to_string(),
    })
}

/// List all valid support sessions under `store.root()`, newest first.
pub fn list_sessions(store: &SupportStore) -> Result<SessionListResult> {
    let mut sessions = Vec::new();
    if store.root().is_dir() {
        let entries = std::fs::read_dir(store.root()).map_err(|e| {
            Error::internal(format!(
                "failed to read support directory '{}'",
                store.root().display()
            ))
            .with_source(e)
        })?;
        for entry in entries.flatten() {
            let dir = entry.path();
            if !dir.is_dir() {
                continue;
            }
            let meta_path = dir.join("session.json");
            let Ok(raw) = std::fs::read_to_string(&meta_path) else {
                continue;
            };
            let Ok(meta) = serde_json::from_str::<SessionMeta>(&raw) else {
                continue;
            };
            let marks_count = crate::marks::read_marks(&dir).map_or(0, |m| m.len());
            let has_capture = meta
                .capture
                .as_ref()
                .is_some_and(|c| dir.join(&c.filename).is_file())
                || dir.join("capture.pcapng").is_file()
                || dir.join("capture.pcap").is_file();
            let has_analysis = dir.join("analysis.json").is_file();
            let has_probe = dir.join("probe.json").is_file();
            let has_bundle = dir.join("bundle").join("manifest.json").is_file();
            let approved = has_bundle && meta.is_approved();
            sessions.push(SessionSummary {
                session_id: meta.session_id,
                created_utc: meta.created_utc,
                device: meta.device,
                marks_count,
                has_capture,
                has_analysis,
                has_probe,
                has_bundle,
                approved,
            });
        }
    }
    // Newest first, deterministic tie-breaker on session_id.
    sessions.sort_by(|a, b| {
        b.created_utc
            .cmp(&a.created_utc)
            .then_with(|| b.session_id.cmp(&a.session_id))
    });
    Ok(SessionListResult {
        support_root: store.root().display().to_string(),
        sessions,
    })
}

/// Delete one session or all sessions (`--all --yes`).
pub fn clean_sessions(
    store: &SupportStore,
    session_id: Option<&str>,
    all: bool,
    yes: bool,
) -> Result<CleanSessionsResult> {
    if all {
        if !yes {
            return Err(Error::invalid_params(
                "refusing to delete all support sessions without --yes",
            )
            .with_reason(orlum_core::reason::CONSENT_REQUIRED)
            .with_hint(
                "Pass `--all --yes` to permanently delete every support session folder and its raw captures.",
            ));
        }
        let list = list_sessions(store)?;
        let mut removed = Vec::new();
        for s in list.sessions {
            let dir = store.session_dir(&s.session_id)?;
            if dir.exists() {
                std::fs::remove_dir_all(&dir).map_err(|e| {
                    Error::internal(format!("failed to remove '{}'", dir.display())).with_source(e)
                })?;
                removed.push(s.session_id);
            }
        }
        removed.sort();
        return Ok(CleanSessionsResult { removed });
    }

    let Some(id) = session_id else {
        return Err(Error::invalid_params(
            "specify a session id to delete, or pass `--all --yes`",
        )
        .with_hint(
            "Run `orlum support session list` to see session ids, or `orlum support session clean <session>`.",
        ));
    };

    let dir = store.session_dir(id)?;
    if !dir.is_dir() {
        return Err(
            Error::not_found(format!("support session '{id}' not found"))
                .with_hint("Run `orlum support session list` to see existing sessions."),
        );
    }
    std::fs::remove_dir_all(&dir).map_err(|e| {
        Error::internal(format!("failed to remove '{}'", dir.display())).with_source(e)
    })?;
    Ok(CleanSessionsResult {
        removed: vec![id.to_owned()],
    })
}

/// Validate a session id against path traversal and illegal characters.
pub fn validate_session_id(id: &str) -> Result<()> {
    if id.is_empty()
        || id.len() > 96
        || id.contains("..")
        || id.contains('/')
        || id.contains('\\')
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    {
        return Err(Error::invalid_params(format!("invalid session id '{id}'"))
            .with_hint("Session ids use letters, digits, '-' and '_' (no path separators)."));
    }
    Ok(())
}

/// Validate and normalize an optional `--name <slug>` for `session start`.
pub fn validate_slug(raw: &str) -> Result<String> {
    let lower = raw.trim().to_ascii_lowercase();
    if lower.is_empty()
        || lower.len() > 32
        || !lower.as_bytes()[0].is_ascii_alphanumeric()
        || !lower
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    {
        return Err(Error::invalid_params(format!(
            "invalid session name '{raw}': use 1-32 characters from a-z, 0-9, '-' and '_'"
        )));
    }
    Ok(lower)
}

/// Current UTC timestamp formatted as RFC3339.
pub fn now_utc_rfc3339() -> String {
    format_utc_rfc3339(OffsetDateTime::now_utc())
}

pub fn format_utc_rfc3339(dt: OffsetDateTime) -> String {
    dt.format(&Rfc3339)
        .unwrap_or_else(|_| "1970-01-01T00:00:00Z".to_owned())
}

/// Render `SessionListResult` as a human-readable table.
pub fn render_sessions_table(list: &SessionListResult) -> String {
    if list.sessions.is_empty() {
        return "No support sessions found.\n".to_owned();
    }
    use std::fmt::Write as _;
    let id_w = list
        .sessions
        .iter()
        .map(|s| s.session_id.len())
        .max()
        .unwrap_or(7)
        .max(7);
    let mut out = String::new();
    let _ = writeln!(
        out,
        "{:<id_w$}  VID:PID    MARKS  CAP  ANA  BND  APP  DEVICE",
        "SESSION"
    );
    for s in &list.sessions {
        let name = s
            .device
            .product
            .as_deref()
            .or(s.device.manufacturer.as_deref())
            .unwrap_or("-");
        let yn = |b: bool| if b { "yes" } else { "no " };
        let _ = writeln!(
            out,
            "{:<id_w$}  {}:{}  {:>5}  {}  {}  {}  {}  {name}",
            s.session_id,
            s.device.vid,
            s.device.pid,
            s.marks_count,
            yn(s.has_capture),
            yn(s.has_analysis),
            yn(s.has_bundle),
            yn(s.approved),
        );
    }
    out
}
