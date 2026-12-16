// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Golden-packet export (`orlum dev pcap2golden`, design D13).
//!
//! Writes one `.golden` text file per `normal` (non-firmware, non-save) mark in a format that
//! maps 1:1 onto `orlum_drivers::transport::RecordingTransport` operations.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

use orlum_core::hex;
use orlum_core::{Error, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::analyze::{AnalysisDoc, HidTransferType};
use crate::marks::MarkKind;
use crate::model::parse_hex_bytes;
use crate::session::SupportStore;

/// Header schema identifier for `.golden` files.
pub const GOLDEN_SCHEMA: &str = "orlum.golden.v1";

/// One parsed line from an `orlum.golden.v1` golden file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GoldenOp {
    SendFeature { interface: i32, bytes: Vec<u8> },
    Write { interface: i32, bytes: Vec<u8> },
    ExpectFeatureReply { interface: i32, bytes: Vec<u8> },
    ExpectInput { interface: i32, bytes: Vec<u8> },
}

/// One skipped segment reported as a warning during `dev pcap2golden`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GoldenSkipWarning {
    pub label: String,
    pub reason: String,
}

/// Output of `orlum dev pcap2golden`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GoldenExportResult {
    pub session_id: String,
    pub out_dir: String,
    pub written_files: Vec<String>,
    pub skipped: Vec<GoldenSkipWarning>,
}

/// Export golden-packet files for every `normal` mark in an analyzed session.
///
/// Refuses to write outside `out_dir` and refuses to overwrite existing files without `force`.
pub fn export_pcap2golden(
    store: &SupportStore,
    session_id: &str,
    out_dir: &Path,
    force: bool,
) -> Result<GoldenExportResult> {
    let (dir, _meta) = store.load_session(session_id)?;
    let analysis_path = dir.join("analysis.json");
    if !analysis_path.is_file() {
        return Err(
            Error::not_found(format!("session '{session_id}' has not been analyzed yet"))
                .with_hint(format!("Run `orlum support analyze {session_id}` first.")),
        );
    }
    let raw = std::fs::read_to_string(&analysis_path).map_err(|e| {
        Error::internal(format!("failed to read '{}'", analysis_path.display())).with_source(e)
    })?;
    let analysis: AnalysisDoc = serde_json::from_str(&raw).map_err(|e| {
        Error::internal(format!("corrupted '{}'", analysis_path.display())).with_source(e)
    })?;

    export_from_analysis(&analysis, out_dir, force)
}

/// Pure helper exporting golden files from an already-loaded [`AnalysisDoc`].
pub fn export_from_analysis(
    analysis: &AnalysisDoc,
    out_dir: &Path,
    force: bool,
) -> Result<GoldenExportResult> {
    validate_output_dir(out_dir)?;

    let mut planned: Vec<(String, PathBuf, String)> = Vec::new();
    let mut skipped: Vec<GoldenSkipWarning> = Vec::new();
    let mut used_names: BTreeSet<String> = BTreeSet::new();

    for seg in &analysis.segments {
        // Segment 0 ("startup") is pre-mark traffic, not a user mark; skip unless it's the only segment.
        if seg.index == 0 {
            continue;
        }
        if seg.kind == MarkKind::Firmware
            || seg.payloads_omitted
            || seg.flags.iter().any(|f| f == "possible_firmware")
        {
            skipped.push(GoldenSkipWarning {
                label: seg.label.clone(),
                reason: "skipped firmware / possible_firmware mark".to_owned(),
            });
            continue;
        }
        if seg.kind == MarkKind::Save || seg.flags.iter().any(|f| f == "possible_save") {
            skipped.push(GoldenSkipWarning {
                label: seg.label.clone(),
                reason: "skipped save / possible_save mark".to_owned(),
            });
            continue;
        }

        let base_slug = slugify_label(&seg.label);
        let mut filename = format!("{:02}-{base_slug}.golden", seg.index);
        let mut suffix = 2u32;
        while !used_names.insert(filename.clone()) {
            filename = format!("{:02}-{base_slug}-{suffix}.golden", seg.index);
            suffix += 1;
        }

        let target = safe_join(out_dir, &filename)?;
        let content = render_golden_segment(analysis, seg)?;
        planned.push((filename, target, content));
    }

    // Check overwrite guard across ALL planned files before writing any file.
    if !force {
        for (_, path, _) in &planned {
            if path.exists() {
                return Err(Error::already_exists(format!(
                    "golden file '{}' already exists",
                    path.display()
                ))
                .with_hint("Pass `--force` to overwrite existing golden files."));
            }
        }
    }

    std::fs::create_dir_all(out_dir).map_err(|e| {
        Error::internal(format!(
            "failed to create output directory '{}'",
            out_dir.display()
        ))
        .with_source(e)
    })?;

    let mut written_files = Vec::with_capacity(planned.len());
    for (filename, path, content) in planned {
        std::fs::write(&path, content.as_bytes()).map_err(|e| {
            Error::internal(format!("failed to write '{}'", path.display())).with_source(e)
        })?;
        written_files.push(filename);
    }

    Ok(GoldenExportResult {
        session_id: analysis.session_id.clone(),
        out_dir: out_dir.display().to_string(),
        written_files,
        skipped,
    })
}

fn render_golden_segment(
    analysis: &AnalysisDoc,
    seg: &crate::analyze::SegmentAnalysis,
) -> Result<String> {
    use std::fmt::Write as _;
    let mut out = String::new();
    let _ = writeln!(out, "# Orlum golden packet trace ({GOLDEN_SCHEMA})");
    let _ = writeln!(out, "# session: {}", analysis.session_id);
    let _ = writeln!(out, "# device: {}:{}", analysis.vid, analysis.pid);
    let _ = writeln!(out, "# mark: {}", seg.label);
    let _ = writeln!(out, "# kind: {}", seg.kind);
    let _ = writeln!(
        out,
        "# format: <OP> <interface> <hex bytes>  (SEND_FEATURE | WRITE | EXPECT_FEATURE_REPLY | EXPECT_INPUT)"
    );

    for entry in &seg.replay_sequence {
        let op = match entry.transfer {
            HidTransferType::ControlSetFeature => "SEND_FEATURE",
            HidTransferType::ControlSetOutput | HidTransferType::InterruptOut => "WRITE",
            _ => continue,
        };
        let bytes = parse_hex_bytes(&entry.bytes_hex)?;
        let _ = writeln!(
            out,
            "{op} {} {}",
            entry.interface,
            hex::encode_spaced(&bytes)
        );
    }

    for reply in &seg.vendor_replies {
        let op = match reply.transfer {
            HidTransferType::ControlGetFeatureReply => "EXPECT_FEATURE_REPLY",
            HidTransferType::ControlGetInputReply | HidTransferType::InterruptIn => "EXPECT_INPUT",
            _ => continue,
        };
        let bytes = parse_hex_bytes(&reply.bytes_hex)?;
        let _ = writeln!(
            out,
            "{op} {} {}",
            reply.interface,
            hex::encode_spaced(&bytes)
        );
    }

    Ok(out)
}

/// Parse an `orlum.golden.v1` text trace into structured [`GoldenOp`]s.
pub fn parse_golden(text: &str) -> Result<Vec<GoldenOp>> {
    let mut ops = Vec::new();
    for (idx, line) in text.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.splitn(3, ' ');
        let kind = parts.next().unwrap_or("");
        let iface_str = parts.next().ok_or_else(|| {
            Error::invalid_params(format!("golden line {}: missing interface number", idx + 1))
        })?;
        let hex_str = parts.next().ok_or_else(|| {
            Error::invalid_params(format!("golden line {}: missing hex payload", idx + 1))
        })?;
        let interface: i32 = iface_str.parse().map_err(|_| {
            Error::invalid_params(format!(
                "golden line {}: invalid interface '{}'",
                idx + 1,
                iface_str
            ))
        })?;
        let bytes = parse_hex_bytes(hex_str)?;
        let op = match kind {
            "SEND_FEATURE" => GoldenOp::SendFeature { interface, bytes },
            "WRITE" => GoldenOp::Write { interface, bytes },
            "EXPECT_FEATURE_REPLY" => GoldenOp::ExpectFeatureReply { interface, bytes },
            "EXPECT_INPUT" => GoldenOp::ExpectInput { interface, bytes },
            other => {
                return Err(Error::invalid_params(format!(
                    "golden line {}: unknown operation '{other}'",
                    idx + 1
                )));
            }
        };
        ops.push(op);
    }
    Ok(ops)
}

/// Convert a free-text mark label into a safe lowercase filename slug.
pub fn slugify_label(label: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in label.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    if out.is_empty() {
        "mark".to_owned()
    } else if out.len() > 48 {
        out[..48].trim_end_matches('-').to_owned()
    } else {
        out
    }
}

fn validate_output_dir(out_dir: &Path) -> Result<()> {
    if out_dir.as_os_str().is_empty() {
        return Err(Error::invalid_params("`--out` directory cannot be empty"));
    }
    Ok(())
}

/// Join a single safe relative filename strictly beneath `base`, rejecting any traversal.
pub fn safe_join(base: &Path, filename: &str) -> Result<PathBuf> {
    let rel = Path::new(filename);
    let mut normal_count = 0usize;
    for comp in rel.components() {
        match comp {
            Component::Normal(_) => normal_count += 1,
            _ => {
                return Err(Error::invalid_params(format!(
                    "refusing unsafe output filename '{filename}' outside '{}'",
                    base.display()
                )));
            }
        }
    }
    if normal_count != 1 {
        return Err(Error::invalid_params(format!(
            "refusing multi-segment filename '{filename}'"
        )));
    }
    Ok(base.join(rel))
}
