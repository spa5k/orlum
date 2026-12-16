// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Privacy review and content-bound approval for support bundles (design D7).

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use orlum_core::{Error, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::bundle::{BundleManifest, ManifestFileEntry};
use crate::redact::sha256_hex;
use crate::session::{ApprovalRecord, SupportStore, now_utc_rfc3339};

/// Output of `support review <session> [--approve]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReviewResult {
    pub session_id: String,
    pub approved: bool,
    pub bundle_dir: String,
    pub zip_path: String,
    pub zip_sha256: String,
    pub manifest_sha256: String,
    pub files: Vec<ManifestFileEntry>,
    pub redactions: BTreeMap<String, usize>,
    pub exclusions: Vec<String>,
    pub warnings: Vec<String>,
    pub leftover_scan_passed: bool,
    pub review_markdown: String,
}

/// Inspect a session's bundle and optionally record human approval bound to its exact hash.
pub fn review_bundle(
    store: &SupportStore,
    session_id: &str,
    approve: bool,
) -> Result<ReviewResult> {
    let (dir, mut meta) = store.load_session(session_id)?;
    let bundle_dir = dir.join("bundle");
    let manifest_path = bundle_dir.join("manifest.json");
    let review_path = bundle_dir.join("REVIEW.md");

    let Some(bundle_rec) = meta.bundle.clone() else {
        return Err(
            Error::not_found(format!("session '{session_id}' has no bundle yet"))
                .with_hint(format!("Run `orlum support bundle {session_id}` first.")),
        );
    };
    if !manifest_path.is_file() || !review_path.is_file() {
        return Err(Error::not_found(format!(
            "bundle files are missing for session '{session_id}'"
        ))
        .with_hint(format!(
            "Rebuild the bundle with `orlum support bundle {session_id}`."
        )));
    }

    let manifest_bytes = std::fs::read(&manifest_path).map_err(|e| {
        Error::internal(format!("failed to read '{}'", manifest_path.display())).with_source(e)
    })?;
    let current_manifest_sha = sha256_hex(&manifest_bytes);
    if current_manifest_sha != bundle_rec.manifest_sha256 {
        return Err(
            Error::invalid_params("the bundle directory changed after it was built").with_hint(
                format!(
                    "Rebuild the bundle with `orlum support bundle {session_id}` before reviewing."
                ),
            ),
        );
    }

    let manifest: BundleManifest = serde_json::from_slice(&manifest_bytes).map_err(|e| {
        Error::internal(format!("corrupted '{}'", manifest_path.display())).with_source(e)
    })?;
    let review_markdown = std::fs::read_to_string(&review_path).map_err(|e| {
        Error::internal(format!("failed to read '{}'", review_path.display())).with_source(e)
    })?;
    let zip_path = dir.join(&bundle_rec.zip_filename);
    if !zip_path.is_file() {
        return Err(Error::not_found(format!(
            "bundle archive '{}' is missing",
            zip_path.display()
        ))
        .with_hint(format!(
            "Rebuild the bundle with `orlum support bundle {session_id}`."
        )));
    }

    let zip_bytes = std::fs::read(&zip_path).map_err(|e| {
        Error::internal(format!("failed to read '{}'", zip_path.display())).with_source(e)
    })?;
    let current_zip_sha = sha256_hex(&zip_bytes);
    if current_zip_sha != bundle_rec.zip_sha256 {
        return Err(Error::invalid_params(
            "the bundle archive does not match the recorded SHA-256",
        )
        .with_hint(format!(
            "Rebuild the bundle with `orlum support bundle {session_id}` before reviewing."
        )));
    }

    if approve {
        meta.approval = Some(ApprovalRecord {
            approved_at_utc: now_utc_rfc3339(),
            bundle_sha256: bundle_rec.zip_sha256.clone(),
            manifest_sha256: bundle_rec.manifest_sha256.clone(),
        });
        meta.log_consent(
            "bundle_approved",
            vec!["--approve".to_owned()],
            format!(
                "approved bundle {} (sha256 {})",
                bundle_rec.zip_filename, bundle_rec.zip_sha256
            ),
        );
        store.save_session(&dir, &meta)?;
    }

    let approved = meta.is_approved();

    Ok(ReviewResult {
        session_id: meta.session_id,
        approved,
        bundle_dir: bundle_dir.display().to_string(),
        zip_path: zip_path.display().to_string(),
        zip_sha256: bundle_rec.zip_sha256,
        manifest_sha256: bundle_rec.manifest_sha256,
        files: manifest.files,
        redactions: manifest.redactions,
        exclusions: manifest.exclusions,
        warnings: manifest.warnings,
        leftover_scan_passed: manifest.leftover_scan_passed,
        review_markdown,
    })
}

/// Verify that `session_id` has an intact bundle whose on-disk SHA-256 matches an explicit
/// human approval. Fails with `invalid_params` and reason `not_reviewed` if not approved.
pub fn require_approved_bundle(store: &SupportStore, session_id: &str) -> Result<ReviewResult> {
    let review = review_bundle(store, session_id, false)?;
    if !review.approved {
        return Err(Error::invalid_params(format!(
            "bundle for session '{session_id}' has not been reviewed and approved"
        ))
        .with_reason(orlum_core::reason::NOT_REVIEWED)
        .with_hint(format!(
            "Inspect the bundle with `orlum support review {session_id}` and approve it with `orlum support review {session_id} --approve` first."
        )));
    }
    Ok(review)
}
