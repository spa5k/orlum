// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Deterministic redacted support bundle staging and zip creation (design D7).
//!
//! Safety invariants:
//! - `capture.pcapng` (raw capture) and `session.json` (redaction salt & raw secrets) are NEVER
//!   copied into `bundle/`.
//! - Every staged file (text and binary) must pass [`crate::redact::leftover_scan`] before any
//!   zip archive is written; any hit deletes the staging folder and fails closed.
//! - Identical session state produces bit-for-bit identical archives (fixed DOS timestamps,
//!   sorted entry names, deterministic JSON/Markdown).

#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};

use orlum_core::{Error, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipWriter};

use crate::marks::read_marks;
use crate::model::DeviceEnumerateDoc;
use crate::redact::{HostIdentity, Redactor, leftover_scan_dir, sha256_hex};
use crate::session::{BundleRecord, ConsentEvent, SessionDeviceKey, SupportStore};

/// Schema identifier for `bundle/manifest.json`.
pub const MANIFEST_SCHEMA: &str = "orlum.support.manifest.v1";

/// Options controlling optional capture inclusion when bundling.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BundleOptions {
    pub include_pcap: bool,
    pub include_standard_input: bool,
}

/// Optional filtered-capture output returned by a capture filter hook.
#[derive(Debug, Clone)]
pub struct FilteredCaptureOutcome {
    pub total_packets: usize,
    pub kept_packets: usize,
    pub dropped_other_devices: usize,
    pub dropped_standard_input: usize,
    pub dropped_firmware: usize,
    pub serial_overwrites: usize,
}

/// One file entry recorded inside `bundle/manifest.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ManifestFileEntry {
    pub path: String,
    pub bytes: u64,
    pub sha256: String,
}

/// Machine-readable manifest written as `bundle/manifest.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct BundleManifest {
    pub schema: String,
    pub tool_version: String,
    pub session_id: String,
    pub created_utc: String,
    pub device: SessionDeviceKey,
    pub capture_analyzed: bool,
    pub include_pcap: bool,
    pub include_standard_input: bool,
    pub consent_log: Vec<ConsentEvent>,
    pub exclusions: Vec<String>,
    pub redactions: BTreeMap<String, usize>,
    pub warnings: Vec<String>,
    pub leftover_scan_passed: bool,
    pub files: Vec<ManifestFileEntry>,
}

/// Output of `support bundle`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct BundleResult {
    pub session_id: String,
    pub bundle_dir: String,
    pub zip_path: String,
    pub zip_sha256: String,
    pub manifest_sha256: String,
    pub capture_analyzed: bool,
    pub include_pcap: bool,
    pub include_standard_input: bool,
    pub files: Vec<ManifestFileEntry>,
    pub redactions: BTreeMap<String, usize>,
    pub exclusions: Vec<String>,
    pub warnings: Vec<String>,
    pub leftover_scan_passed: bool,
}

/// Build (or rebuild) the redacted bundle folder and deterministic zip archive for `session_id`.
///
/// Rebuilding always clears any prior approval recorded in `session.json`.
pub fn build_bundle(
    store: &SupportStore,
    session_id: &str,
    opts: BundleOptions,
) -> Result<BundleResult> {
    build_bundle_with_filter(
        store,
        session_id,
        opts,
        crate::pcap_filter::write_filtered_pcapng,
    )
}

/// Type of the filtered-capture writer callback injected into bundle creation.
pub type CaptureFilterFn = fn(
    session_dir: &Path,
    out_pcapng: &Path,
    include_standard_input: bool,
    meta: &crate::session::SessionMeta,
    enumerate_doc: &DeviceEnumerateDoc,
) -> Result<FilteredCaptureOutcome>;

/// Core bundle builder allowing the filtered-capture writer (group 5) and tests to be wired cleanly.
pub fn build_bundle_with_filter(
    store: &SupportStore,
    session_id: &str,
    opts: BundleOptions,
    filter_fn: CaptureFilterFn,
) -> Result<BundleResult> {
    if opts.include_standard_input && !opts.include_pcap {
        return Err(Error::invalid_params(
            "`--include-standard-input` cannot be used without `--include-pcap`",
        )
        .with_hint("Pass `--include-pcap --include-standard-input` only if standard keyboard/mouse input reports are truly needed."));
    }

    let (dir, mut meta) = store.load_session(session_id)?;
    let enumerate_doc = store.load_enumerate(&dir)?;
    let salt = meta.salt_bytes()?;
    let host = HostIdentity::from_env();
    let mut redactor = Redactor::new(salt, meta.local_secrets.clone(), host.clone());

    let zip_filename = format!(
        "orlum-support-{}-{}-{}.zip",
        meta.device.vid, meta.device.pid, meta.created_date_compact
    );
    let zip_path = dir.join(&zip_filename);
    let bundle_dir = dir.join("bundle");

    // Start from a clean staging directory and remove any old archive before rebuilding so a
    // failed leftover scan can never leave an archive behind.
    if bundle_dir.exists() {
        std::fs::remove_dir_all(&bundle_dir).map_err(|e| {
            Error::internal(format!(
                "failed to clean bundle staging directory '{}'",
                bundle_dir.display()
            ))
            .with_source(e)
        })?;
    }
    if zip_path.exists() {
        let _ = std::fs::remove_file(&zip_path);
    }
    std::fs::create_dir_all(&bundle_dir).map_err(|e| {
        Error::internal(format!(
            "failed to create bundle directory '{}'",
            bundle_dir.display()
        ))
        .with_source(e)
    })?;

    let result = stage_and_zip(
        &dir,
        &bundle_dir,
        &zip_path,
        &zip_filename,
        &mut meta,
        &enumerate_doc,
        &mut redactor,
        &host,
        opts,
        filter_fn,
    );

    match result {
        Ok(bundle_res) => {
            // Rebuilding always clears any prior approval!
            meta.approval = None;
            meta.bundle = Some(BundleRecord {
                zip_filename,
                zip_sha256: bundle_res.zip_sha256.clone(),
                manifest_sha256: bundle_res.manifest_sha256.clone(),
                include_pcap: opts.include_pcap,
                include_standard_input: opts.include_standard_input,
            });
            store.save_session(&dir, &meta)?;
            Ok(bundle_res)
        }
        Err(err) => {
            // Fail closed: remove staging directory and ensure no archive exists.
            let _ = std::fs::remove_dir_all(&bundle_dir);
            let _ = std::fs::remove_file(&zip_path);
            Err(err)
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn stage_and_zip(
    session_dir: &Path,
    bundle_dir: &Path,
    zip_path: &Path,
    _zip_filename: &str,
    meta: &mut crate::session::SessionMeta,
    enumerate_doc: &DeviceEnumerateDoc,
    redactor: &mut Redactor,
    host: &HostIdentity,
    opts: BundleOptions,
    filter_fn: CaptureFilterFn,
) -> Result<BundleResult> {
    let mut staged_rel: Vec<String> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    let mut exclusions: Vec<String> = vec![
        "capture.pcapng / raw capture (never copied into bundles)".to_owned(),
        "session.json (local redaction salt and secret lookup table)".to_owned(),
        "other USB devices on the same root hub".to_owned(),
        "firmware-marked or possible_firmware packet payloads".to_owned(),
    ];

    // 1. enumerate.json (re-run through text redactor as defense in depth)
    let enum_raw = serde_json::to_string_pretty(enumerate_doc)
        .map_err(|e| Error::internal("failed to serialize enumerate.json").with_source(e))?;
    let enum_redacted = redactor.redact_text(&enum_raw);
    write_lf(bundle_dir, "enumerate.json", &format!("{enum_redacted}\n"))?;
    staged_rel.push("enumerate.json".to_owned());

    // 2. marks.json
    let marks = read_marks(session_dir)?;
    let marks_raw = serde_json::to_string_pretty(&marks)
        .map_err(|e| Error::internal("failed to serialize marks.json").with_source(e))?;
    let marks_redacted = redactor.redact_text(&marks_raw);
    write_lf(bundle_dir, "marks.json", &format!("{marks_redacted}\n"))?;
    staged_rel.push("marks.json".to_owned());

    // 3. analysis.json & notes.md (optional capture analysis; enumeration-only sessions still
    // produce a clean deterministic notes.md explaining no capture was analyzed).
    let analysis_src = session_dir.join("analysis.json");
    let notes_src = session_dir.join("notes.md");
    let capture_analyzed = analysis_src.is_file();
    if capture_analyzed {
        let raw = std::fs::read_to_string(&analysis_src).map_err(|e| {
            Error::internal(format!("failed to read '{}'", analysis_src.display())).with_source(e)
        })?;
        let redacted = redactor.redact_text(&raw);
        write_lf(bundle_dir, "analysis.json", &ensure_trailing_lf(&redacted))?;
        staged_rel.push("analysis.json".to_owned());

        let notes_text = if notes_src.is_file() {
            std::fs::read_to_string(&notes_src).map_err(|e| {
                Error::internal(format!("failed to read '{}'", notes_src.display())).with_source(e)
            })?
        } else {
            render_enumeration_only_notes(meta, enumerate_doc, true)
        };
        let notes_redacted = redactor.redact_text(&notes_text);
        write_lf(bundle_dir, "notes.md", &ensure_trailing_lf(&notes_redacted))?;
        staged_rel.push("notes.md".to_owned());
    } else {
        exclusions.push("analysis.json (no capture has been analyzed in this session)".to_owned());
        let notes_text = render_enumeration_only_notes(meta, enumerate_doc, false);
        let notes_redacted = redactor.redact_text(&notes_text);
        write_lf(bundle_dir, "notes.md", &ensure_trailing_lf(&notes_redacted))?;
        staged_rel.push("notes.md".to_owned());
    }

    // 4. probe.json (if Level 1 probe was run)
    let probe_src = session_dir.join("probe.json");
    if probe_src.is_file() {
        let raw = std::fs::read_to_string(&probe_src).map_err(|e| {
            Error::internal(format!("failed to read '{}'", probe_src.display())).with_source(e)
        })?;
        let redacted = redactor.redact_text(&raw);
        write_lf(bundle_dir, "probe.json", &ensure_trailing_lf(&redacted))?;
        staged_rel.push("probe.json".to_owned());
    }

    // 5. Optional filtered capture (`--include-pcap`)
    let mut pcap_serial_overwrites = 0usize;
    if opts.include_pcap {
        let out_pcap = bundle_dir.join("capture.filtered.pcapng");
        let outcome = filter_fn(
            session_dir,
            &out_pcap,
            opts.include_standard_input,
            meta,
            enumerate_doc,
        )?;
        staged_rel.push("capture.filtered.pcapng".to_owned());
        pcap_serial_overwrites = outcome.serial_overwrites;
        if opts.include_standard_input {
            warnings.push(
                "WARNING: `--include-standard-input` was enabled. Standard HID keyboard, keypad, mouse, and consumer-control input reports are included in `capture.filtered.pcapng`; typed keys or pointer movement may be present."
                    .to_owned(),
            );
        } else {
            exclusions.push(format!(
                "standard HID input reports ({} dropped from capture.filtered.pcapng)",
                outcome.dropped_standard_input
            ));
        }
        if outcome.dropped_other_devices > 0 {
            exclusions.push(format!(
                "other USB devices' packets ({} dropped from capture.filtered.pcapng)",
                outcome.dropped_other_devices
            ));
        }
        if outcome.dropped_firmware > 0 {
            exclusions.push(format!(
                "firmware / possible_firmware packets ({} dropped from capture.filtered.pcapng)",
                outcome.dropped_firmware
            ));
        }
    } else {
        exclusions.push("capture.filtered.pcapng (omitted by default; pass --include-pcap to include a filtered capture)".to_owned());
        exclusions.push("standard HID keyboard/keypad/mouse/consumer input reports".to_owned());
    }

    // Redact consent log copy for manifest.
    let mut redacted_consent = Vec::with_capacity(meta.consent_log.len());
    for ev in &meta.consent_log {
        redacted_consent.push(ConsentEvent {
            t_utc: ev.t_utc.clone(),
            action: ev.action.clone(),
            flags: ev.flags.clone(),
            detail: redactor.redact_text(&ev.detail),
        });
    }

    // Combine redaction counts from enumeration + text redaction + pcap serial scrubbing.
    let mut redaction_counts = redactor.counts().clone();
    for rec in &enumerate_doc.redactions {
        *redaction_counts.entry(rec.rule.clone()).or_insert(0) += 1;
    }
    if pcap_serial_overwrites > 0 {
        *redaction_counts
            .entry("pcap_serial_overwrite".to_owned())
            .or_insert(0) += pcap_serial_overwrites;
    }

    // Run fail-closed leftover scan on all data files BEFORE generating REVIEW.md / manifest.json.
    staged_rel.sort();
    leftover_scan_dir(bundle_dir, &staged_rel, &meta.local_secrets, host)?;

    // Build file entries for staged data files so REVIEW.md can list exact sizes.
    let mut entries = collect_manifest_entries(bundle_dir, &staged_rel)?;

    // 6. Generate REVIEW.md (deterministic, no wall-clock timestamps, no raw local paths).
    let review_md = render_review_markdown(
        meta,
        &entries,
        &redaction_counts,
        &exclusions,
        &warnings,
        capture_analyzed,
        opts,
    );
    write_lf(bundle_dir, "REVIEW.md", &review_md)?;
    staged_rel.push("REVIEW.md".to_owned());
    leftover_scan_dir(
        bundle_dir,
        &["REVIEW.md".to_owned()],
        &meta.local_secrets,
        host,
    )?;

    staged_rel.sort();
    entries = collect_manifest_entries(bundle_dir, &staged_rel)?;

    // 7. Generate manifest.json (deterministic: uses session.created_utc, sorted files & maps).
    let manifest = BundleManifest {
        schema: MANIFEST_SCHEMA.to_owned(),
        tool_version: env!("CARGO_PKG_VERSION").to_owned(),
        session_id: meta.session_id.clone(),
        created_utc: meta.created_utc.clone(),
        device: meta.device.clone(),
        capture_analyzed,
        include_pcap: opts.include_pcap,
        include_standard_input: opts.include_standard_input,
        consent_log: redacted_consent,
        exclusions: exclusions.clone(),
        redactions: redaction_counts.clone(),
        warnings: warnings.clone(),
        leftover_scan_passed: true,
        files: entries,
    };
    let manifest_json = format!(
        "{}\n",
        serde_json::to_string_pretty(&manifest)
            .map_err(|e| Error::internal(format!("failed to serialize manifest.json: {e}")))?
    );
    write_lf(bundle_dir, "manifest.json", &manifest_json)?;
    leftover_scan_dir(
        bundle_dir,
        &["manifest.json".to_owned()],
        &meta.local_secrets,
        host,
    )?;
    let manifest_sha256 = sha256_hex(manifest_json.as_bytes());

    // Final full-directory leftover scan across EVERY file that will enter the archive.
    let mut all_zip_files = staged_rel.clone();
    all_zip_files.push("manifest.json".to_owned());
    all_zip_files.sort();
    leftover_scan_dir(bundle_dir, &all_zip_files, &meta.local_secrets, host)?;

    // 8. Build deterministic ZIP archive (fixed DOS timestamp, sorted entry order).
    write_deterministic_zip(bundle_dir, &all_zip_files, zip_path)?;
    let zip_bytes = std::fs::read(zip_path).map_err(|e| {
        Error::internal(format!("failed to read '{}'", zip_path.display())).with_source(e)
    })?;
    let zip_sha256 = sha256_hex(&zip_bytes);

    let all_entries = collect_manifest_entries(bundle_dir, &all_zip_files)?;

    Ok(BundleResult {
        session_id: meta.session_id.clone(),
        bundle_dir: bundle_dir.display().to_string(),
        zip_path: zip_path.display().to_string(),
        zip_sha256,
        manifest_sha256,
        capture_analyzed,
        include_pcap: opts.include_pcap,
        include_standard_input: opts.include_standard_input,
        files: all_entries,
        redactions: redaction_counts,
        exclusions,
        warnings,
        leftover_scan_passed: true,
    })
}

fn collect_manifest_entries(dir: &Path, rel_paths: &[String]) -> Result<Vec<ManifestFileEntry>> {
    let mut entries = Vec::with_capacity(rel_paths.len());
    for rel in rel_paths {
        let full = dir.join(rel);
        let bytes = std::fs::read(&full).map_err(|e| {
            Error::internal(format!("failed to read '{}'", full.display())).with_source(e)
        })?;
        entries.push(ManifestFileEntry {
            path: rel.clone(),
            bytes: bytes.len() as u64,
            sha256: sha256_hex(&bytes),
        });
    }
    Ok(entries)
}

fn write_deterministic_zip(
    bundle_dir: &Path,
    sorted_rel_paths: &[String],
    zip_path: &Path,
) -> Result<()> {
    let file = File::create(zip_path).map_err(|e| {
        Error::internal(format!("failed to create '{}'", zip_path.display())).with_source(e)
    })?;
    let mut zip = ZipWriter::new(file);
    // Fixed DOS epoch (1980-01-01 00:00:00) and deterministic unix mode for reproducible SHA-256.
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .last_modified_time(DateTime::default())
        .unix_permissions(0o644);

    for rel in sorted_rel_paths {
        let full = bundle_dir.join(rel);
        let data = std::fs::read(&full).map_err(|e| {
            Error::internal(format!("failed to read '{}'", full.display())).with_source(e)
        })?;
        zip.start_file(rel, options)
            .map_err(|e| Error::internal(format!("failed to add '{rel}' to zip")).with_source(e))?;
        zip.write_all(&data).map_err(|e| {
            Error::internal(format!("failed to write '{rel}' to zip")).with_source(e)
        })?;
    }
    zip.finish()
        .map_err(|e| Error::internal("failed to finish zip archive").with_source(e))?;
    Ok(())
}

fn write_lf(dir: &Path, rel: &str, content: &str) -> Result<()> {
    let normalized = content.replace("\r\n", "\n");
    let path: PathBuf = dir.join(rel);
    std::fs::write(&path, normalized.as_bytes()).map_err(|e| {
        Error::internal(format!("failed to write '{}'", path.display())).with_source(e)
    })
}

fn ensure_trailing_lf(s: &str) -> String {
    let norm = s.replace("\r\n", "\n");
    if norm.ends_with('\n') {
        norm
    } else {
        format!("{norm}\n")
    }
}

fn render_enumeration_only_notes(
    meta: &crate::session::SessionMeta,
    doc: &DeviceEnumerateDoc,
    has_analysis: bool,
) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    let title = match (&doc.device.manufacturer, &doc.device.product) {
        (Some(m), Some(p)) => format!("{m} {p}"),
        (None, Some(p)) => p.clone(),
        (Some(m), None) => m.clone(),
        (None, None) => format!("{}:{}", doc.device.vid, doc.device.pid),
    };
    let _ = writeln!(
        out,
        "# Protocol Notes: {title} ({}:{})\n",
        doc.device.vid, doc.device.pid
    );
    let _ = writeln!(out, "- Session: `{}`", meta.session_id);
    let _ = writeln!(out, "- Orlum kit: `{}`", doc.tool.orlum);
    let _ = writeln!(out, "- Host OS: `{}` ({})", doc.host.os, doc.host.arch);
    let _ = writeln!(
        out,
        "- Known to Orlum: `{}` (driver: `{}`, status: `{}`)",
        doc.orlum.known,
        doc.orlum.driver.as_deref().unwrap_or("none"),
        doc.orlum.status.as_deref().unwrap_or("none")
    );
    let _ = writeln!(
        out,
        "- Vendor-defined HID collections: `{}`\n",
        doc.vendor_interfaces
    );

    let _ = writeln!(out, "## Interfaces and Reports\n");
    let _ = writeln!(
        out,
        "| Interface | Usage Page / Usage | Vendor | Input | Output | Feature |"
    );
    let _ = writeln!(out, "| --- | --- | --- | --- | --- | --- |");
    for iface in &doc.interfaces {
        for col in &iface.collections {
            let fmt = |list: &[crate::model::ReportEntry]| -> String {
                if list.is_empty() {
                    "-".to_owned()
                } else {
                    list.iter()
                        .map(|r| format!("0x{:02x} ({} B)", r.id, r.bytes))
                        .collect::<Vec<_>>()
                        .join(", ")
                }
            };
            let _ = writeln!(
                out,
                "| {} | `{}` / `{}` | {} | {} | {} | {} |",
                iface.number,
                col.usage_page,
                col.usage,
                if col.vendor_defined { "yes" } else { "no" },
                fmt(&col.reports.input),
                fmt(&col.reports.output),
                fmt(&col.reports.feature),
            );
        }
    }

    let _ = writeln!(out, "\n## Capture Status\n");
    if has_analysis {
        let _ = writeln!(out, "See `analysis.json` for analyzed traffic.");
    } else {
        let _ = writeln!(
            out,
            "No USB capture was analyzed in this session (enumeration-only bundle)."
        );
    }
    out
}

fn render_review_markdown(
    meta: &crate::session::SessionMeta,
    files: &[ManifestFileEntry],
    redactions: &BTreeMap<String, usize>,
    exclusions: &[String],
    warnings: &[String],
    capture_analyzed: bool,
    opts: BundleOptions,
) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    let _ = writeln!(out, "# Privacy Review: {}\n", meta.session_id);
    let _ = writeln!(
        out,
        "Inspect every file below before approving this bundle with `orlum support review {} --approve`.\n",
        meta.session_id
    );

    if !warnings.is_empty() {
        let _ = writeln!(out, "## Warnings\n");
        for w in warnings {
            let _ = writeln!(out, "- **{w}**");
        }
        let _ = writeln!(out);
    }

    let _ = writeln!(out, "## Privacy & Leftover Scan\n");
    let _ = writeln!(
        out,
        "- **Leftover scan:** PASSED (0 occurrences of username, machine name, or original device serials found in UTF-8 or UTF-16LE across all bundled files)."
    );
    let _ = writeln!(
        out,
        "- **Capture analyzed:** {}",
        if capture_analyzed {
            "yes"
        } else {
            "no (enumeration-only)"
        }
    );
    let _ = writeln!(
        out,
        "- **Filtered capture included:** {}",
        if opts.include_pcap {
            "yes (`capture.filtered.pcapng`)"
        } else {
            "no"
        }
    );
    let _ = writeln!(
        out,
        "- **Standard HID input reports included:** {}\n",
        if opts.include_standard_input {
            "YES (keystrokes or pointer movement may be present)"
        } else {
            "no"
        }
    );

    let _ = writeln!(out, "## Files Included\n");
    let _ = writeln!(out, "| File | Size (bytes) | SHA-256 |");
    let _ = writeln!(out, "| --- | ---: | --- |");
    for f in files {
        let _ = writeln!(out, "| `{}` | {} | `{}` |", f.path, f.bytes, f.sha256);
    }
    let _ = writeln!(
        out,
        "| `REVIEW.md` | *(this file)* | *(recorded in manifest.json)* |"
    );
    let _ = writeln!(
        out,
        "| `manifest.json` | *(generated manifest)* | *(zip root)* |\n"
    );

    let _ = writeln!(out, "## Redactions Applied\n");
    if redactions.is_empty() {
        let _ = writeln!(out, "No personal identifiers were encountered to redact.\n");
    } else {
        let _ = writeln!(out, "| Rule | Replacements |");
        let _ = writeln!(out, "| --- | ---: |");
        for (rule, count) in redactions {
            let _ = writeln!(out, "| `{rule}` | {count} |");
        }
        let _ = writeln!(out);
    }

    let _ = writeln!(out, "## Excluded from This Bundle\n");
    for ex in exclusions {
        let _ = writeln!(out, "- {ex}");
    }
    let _ = writeln!(out);
    out
}
