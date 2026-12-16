// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Draft HID driver scaffolding (`orlum dev new-driver`, design D13).
//!
//! Safety invariants:
//! - Refuses to write anywhere outside `--repo <checkout>`.
//! - Refuses to overwrite existing driver files without `--force` (`already_exists`).
//! - NEVER modifies `crates/orlum-drivers/src/hid/mod.rs` (`HID_DETECTORS` is untouched).
//! - All inferred protocol constants are marked `// CANDIDATE:` and the generated device reports
//!   status `unsupported` until `// TODO(driver)` items are completed.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

use orlum_core::{Error, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::analyze::AnalysisDoc;
use crate::golden::{export_from_analysis, slugify_label};
use crate::model::DeviceEnumerateDoc;
use crate::session::SupportStore;

const FALLBACK_MOD_TMPL: &str =
    include_str!("../../orlum-drivers/templates/hid_driver/mod.rs.tmpl");
const FALLBACK_PROTOCOL_TMPL: &str =
    include_str!("../../orlum-drivers/templates/hid_driver/protocol.rs.tmpl");
const FALLBACK_DEVICE_TMPL: &str =
    include_str!("../../orlum-drivers/templates/hid_driver/device.rs.tmpl");
const FALLBACK_GOLDEN_TESTS_TMPL: &str =
    include_str!("../../orlum-drivers/templates/hid_driver/golden_tests.rs.tmpl");
const FALLBACK_NOTES_TMPL: &str =
    include_str!("../../orlum-drivers/templates/hid_driver/protocol_notes.md.tmpl");

const RUST_KEYWORDS: &[&str] = &[
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern",
    "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub",
    "ref", "return", "self", "Self", "static", "struct", "super", "trait", "true", "type",
    "unsafe", "use", "where", "while", "abstract", "become", "box", "do", "final", "macro",
    "override", "priv", "try", "typeof", "unsized", "virtual", "yield", "gen",
];

/// Output of `orlum dev new-driver`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ScaffoldResult {
    pub driver_name: String,
    pub session_id: String,
    pub driver_dir: String,
    pub protocol_notes_path: String,
    pub golden_files: Vec<String>,
    pub written_files: Vec<String>,
    pub hid_detectors_modified: bool,
    pub next_steps: Vec<String>,
}

/// Scaffold a draft HID driver module, golden tests, and protocol notes file inside `repo`.
pub fn scaffold_new_driver(
    store: &SupportStore,
    driver_name: &str,
    session_id: &str,
    repo: &Path,
    force: bool,
) -> Result<ScaffoldResult> {
    validate_driver_name(driver_name)?;

    let repo_root = validate_repo_checkout(repo)?;
    let hid_root = repo_root
        .join("crates")
        .join("orlum-drivers")
        .join("src")
        .join("hid");
    let driver_dir = ensure_inside(&repo_root, &hid_root.join(driver_name))?;

    let (session_dir, _meta) = store.load_session(session_id)?;
    let enum_doc = store.load_enumerate(&session_dir)?;

    let analysis: Option<AnalysisDoc> = {
        let p = session_dir.join("analysis.json");
        if p.is_file() {
            let raw = std::fs::read_to_string(&p).map_err(|e| {
                Error::internal(format!("failed to read '{}'", p.display())).with_source(e)
            })?;
            Some(serde_json::from_str(&raw).map_err(|e| {
                Error::internal(format!("corrupted '{}'", p.display())).with_source(e)
            })?)
        } else {
            None
        }
    };

    let notes_body = {
        let p = session_dir.join("notes.md");
        if p.is_file() {
            std::fs::read_to_string(&p).unwrap_or_default()
        } else {
            "*(No capture analysis notes yet — run `orlum support analyze` after capturing vendor-app traffic.)*\n"
                .to_owned()
        }
    };

    let notes_filename = protocol_notes_filename(&enum_doc, driver_name);
    let protocols_dir = ensure_inside(&repo_root, &repo_root.join("docs").join("protocols"))?;
    let notes_path = ensure_inside(&repo_root, &protocols_dir.join(&notes_filename))?;

    // Check overwrite guards BEFORE creating or writing anything.
    if !force {
        if driver_dir.exists() {
            return Err(Error::already_exists(format!(
                "driver module '{}' already exists",
                driver_dir.display()
            ))
            .with_hint("Pick a different driver name or pass `--force` to overwrite."));
        }
        if notes_path.exists() {
            return Err(Error::already_exists(format!(
                "protocol notes file '{}' already exists",
                notes_path.display()
            ))
            .with_hint("Pass `--force` to overwrite existing protocol notes."));
        }
    }

    // Export golden files if analysis exists.
    let golden_dir = ensure_inside(&repo_root, &driver_dir.join("golden"))?;
    let golden_files = if let Some(ref ana) = analysis {
        let res = export_from_analysis(ana, &golden_dir, force)?;
        res.written_files
    } else {
        Vec::new()
    };

    std::fs::create_dir_all(&driver_dir).map_err(|e| {
        Error::internal(format!(
            "failed to create driver directory '{}'",
            driver_dir.display()
        ))
        .with_source(e)
    })?;
    std::fs::create_dir_all(&protocols_dir).map_err(|e| {
        Error::internal(format!(
            "failed to create protocols directory '{}'",
            protocols_dir.display()
        ))
        .with_source(e)
    })?;

    // Read templates from the checkout if present, falling back to built-in copies.
    let tmpl_dir = repo_root
        .join("crates")
        .join("orlum-drivers")
        .join("templates")
        .join("hid_driver");
    let read_tmpl = |file: &str, fallback: &str| -> String {
        std::fs::read_to_string(tmpl_dir.join(file)).unwrap_or_else(|_| fallback.to_owned())
    };

    let (usage_page, usage) = primary_vendor_collection(&enum_doc);
    let struct_prefix = to_pascal_case(driver_name);
    let vendor_name = enum_doc
        .device
        .manufacturer
        .clone()
        .unwrap_or_else(|| "Unknown".to_owned());
    let device_display = match (&enum_doc.device.manufacturer, &enum_doc.device.product) {
        (Some(m), Some(p)) => format!("{m} {p}"),
        (None, Some(p)) => p.clone(),
        (Some(m), None) => m.clone(),
        (None, None) => format!("{}:{}", enum_doc.device.vid, enum_doc.device.pid),
    };
    let candidate_constants = build_candidate_constants(&enum_doc, analysis.as_ref());
    let golden_includes = if golden_files.is_empty() {
        "        // No normal-mark golden files exported yet; run `orlum dev pcap2golden`."
            .to_owned()
    } else {
        golden_files
            .iter()
            .map(|f| format!("        (\"{f}\", include_str!(\"golden/{f}\")),"))
            .collect::<Vec<_>>()
            .join("\n")
    };

    let render = |tmpl: &str| -> String {
        tmpl.replace("{{DRIVER_NAME}}", driver_name)
            .replace("{{STRUCT_PREFIX}}", &struct_prefix)
            .replace("{{VID_LOWER}}", &enum_doc.device.vid)
            .replace("{{PID_LOWER}}", &enum_doc.device.pid)
            .replace("{{VID_UPPER}}", &enum_doc.device.vid.to_ascii_uppercase())
            .replace("{{PID_UPPER}}", &enum_doc.device.pid.to_ascii_uppercase())
            .replace("{{USAGE_PAGE_UPPER}}", &usage_page.to_ascii_uppercase())
            .replace("{{USAGE_UPPER}}", &usage.to_ascii_uppercase())
            .replace("{{VENDOR_NAME}}", &vendor_name)
            .replace("{{DEVICE_DISPLAY}}", &device_display)
            .replace("{{SESSION_ID}}", session_id)
            .replace("{{PROTOCOL_NOTES_FILE}}", &notes_filename)
            .replace("{{CANDIDATE_CONSTANTS}}", &candidate_constants)
            .replace("{{GOLDEN_INCLUDES}}", &golden_includes)
            .replace("{{NOTES_BODY}}", notes_body.trim())
    };

    let files_to_write: [(&str, PathBuf, String); 5] = [
        (
            "mod.rs",
            ensure_inside(&repo_root, &driver_dir.join("mod.rs"))?,
            render(&read_tmpl("mod.rs.tmpl", FALLBACK_MOD_TMPL)),
        ),
        (
            "protocol.rs",
            ensure_inside(&repo_root, &driver_dir.join("protocol.rs"))?,
            render(&read_tmpl("protocol.rs.tmpl", FALLBACK_PROTOCOL_TMPL)),
        ),
        (
            "device.rs",
            ensure_inside(&repo_root, &driver_dir.join("device.rs"))?,
            render(&read_tmpl("device.rs.tmpl", FALLBACK_DEVICE_TMPL)),
        ),
        (
            "golden_tests.rs",
            ensure_inside(&repo_root, &driver_dir.join("golden_tests.rs"))?,
            render(&read_tmpl(
                "golden_tests.rs.tmpl",
                FALLBACK_GOLDEN_TESTS_TMPL,
            )),
        ),
        (
            &notes_filename,
            notes_path.clone(),
            render(&read_tmpl("protocol_notes.md.tmpl", FALLBACK_NOTES_TMPL)),
        ),
    ];

    let mut written_files = Vec::new();
    for (_, path, content) in files_to_write {
        let normalized = content.replace("\r\n", "\n");
        std::fs::write(&path, normalized.as_bytes()).map_err(|e| {
            Error::internal(format!("failed to write '{}'", path.display())).with_source(e)
        })?;
        written_files.push(path.display().to_string());
    }
    for gf in &golden_files {
        written_files.push(golden_dir.join(gf).display().to_string());
    }

    Ok(ScaffoldResult {
        driver_name: driver_name.to_owned(),
        session_id: session_id.to_owned(),
        driver_dir: driver_dir.display().to_string(),
        protocol_notes_path: notes_path.display().to_string(),
        golden_files,
        written_files,
        hid_detectors_modified: false,
        next_steps: vec![
            format!(
                "Add `pub mod {driver_name};` to `crates/orlum-drivers/src/hid/mod.rs` when ready to compile the module."
            ),
            "Complete every `// CANDIDATE:` and `// TODO(driver)` item after verifying against golden captures and real hardware.".to_owned(),
            format!(
                "Only after code review and hardware confirmation, register `&{driver_name}::DETECTOR` in `HID_DETECTORS`."
            ),
        ],
    })
}

/// Validate a Rust `snake_case` module identifier for a new driver.
pub fn validate_driver_name(name: &str) -> Result<()> {
    if name.is_empty() || name.len() > 48 {
        return Err(Error::invalid_params(format!(
            "invalid driver name '{name}': must be 1-48 characters"
        )));
    }
    let bytes = name.as_bytes();
    if !bytes[0].is_ascii_lowercase()
        || !bytes
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'_')
    {
        return Err(Error::invalid_params(format!(
            "invalid driver name '{name}': must be a snake_case Rust module identifier (`a-z`, `0-9`, `_`, starting with `a-z`)"
        ))
        .with_hint("Example: `sc900_pro`."));
    }
    if RUST_KEYWORDS.contains(&name) {
        return Err(Error::invalid_params(format!(
            "invalid driver name '{name}': Rust keyword cannot be used as a module name"
        )));
    }
    Ok(())
}

fn validate_repo_checkout(repo: &Path) -> Result<PathBuf> {
    let canonical = std::fs::canonicalize(repo).map_err(|e| {
        Error::not_found(format!(
            "repository checkout '{}' does not exist",
            repo.display()
        ))
        .with_source(e)
    })?;
    let hid_dir = canonical
        .join("crates")
        .join("orlum-drivers")
        .join("src")
        .join("hid");
    if !hid_dir.is_dir() {
        return Err(Error::invalid_params(format!(
            "'{}' does not look like an Orlum checkout (missing `crates/orlum-drivers/src/hid`)",
            repo.display()
        ))
        .with_hint("Pass `--repo <path>` pointing to the root of an Orlum git checkout."));
    }
    Ok(canonical)
}

fn ensure_inside(repo_root: &Path, candidate: &Path) -> Result<PathBuf> {
    // Reject any `..` components outright and verify prefix under `repo_root`.
    for comp in candidate.components() {
        if matches!(comp, Component::ParentDir) {
            return Err(Error::invalid_params(format!(
                "refusing path '{}' with parent-directory traversal outside '{}'",
                candidate.display(),
                repo_root.display()
            )));
        }
    }
    if !candidate.starts_with(repo_root) {
        return Err(Error::invalid_params(format!(
            "refusing to write '{}' outside repository checkout '{}'",
            candidate.display(),
            repo_root.display()
        )));
    }
    Ok(candidate.to_path_buf())
}

fn primary_vendor_collection(doc: &DeviceEnumerateDoc) -> (String, String) {
    for iface in &doc.interfaces {
        for col in &iface.collections {
            if col.vendor_defined {
                return (col.usage_page.clone(), col.usage.clone());
            }
        }
    }
    for iface in &doc.interfaces {
        if let Some(col) = iface.collections.first() {
            return (col.usage_page.clone(), col.usage.clone());
        }
    }
    ("ff00".to_owned(), "0001".to_owned())
}

fn protocol_notes_filename(doc: &DeviceEnumerateDoc, fallback_name: &str) -> String {
    let vendor = doc
        .device
        .manufacturer
        .as_deref()
        .map(slugify_label)
        .filter(|s| !s.is_empty() && s != "mark");
    let model = doc
        .device
        .product
        .as_deref()
        .map(slugify_label)
        .filter(|s| !s.is_empty() && s != "mark");
    match (vendor, model) {
        (Some(v), Some(m)) => format!("{v}-{m}.md"),
        (None, Some(m)) => format!("{}-{m}.md", doc.device.vid),
        _ => format!("{}.md", fallback_name.replace('_', "-")),
    }
}

fn to_pascal_case(snake: &str) -> String {
    snake
        .split('_')
        .filter(|s| !s.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => {
                    let mut s = first.to_ascii_uppercase().to_string();
                    s.push_str(chars.as_str());
                    s
                }
                None => String::new(),
            }
        })
        .collect()
}

fn build_candidate_constants(doc: &DeviceEnumerateDoc, analysis: Option<&AnalysisDoc>) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    let mut seen_reports: BTreeSet<(u8, usize)> = BTreeSet::new();

    if let Some(ana) = analysis {
        for seg in &ana.segments {
            if seg.payloads_omitted {
                continue;
            }
            for r in &seg.host_to_device {
                seen_reports.insert((r.report_id, r.byte_len));
            }
        }
    }

    if seen_reports.is_empty() {
        for iface in &doc.interfaces {
            for col in &iface.collections {
                if !col.vendor_defined {
                    continue;
                }
                for r in col.reports.output.iter().chain(col.reports.feature.iter()) {
                    seen_reports.insert((r.id, r.bytes));
                }
            }
        }
    }

    if seen_reports.is_empty() {
        let _ = writeln!(
            out,
            "// CANDIDATE: no vendor output/feature report sizes observed yet."
        );
        let _ = writeln!(out, "pub const REPORT_ID: u8 = 0x00;");
        let _ = writeln!(out, "pub const REPORT_LEN: usize = 64;");
    } else {
        for (idx, (id, len)) in seen_reports.into_iter().enumerate() {
            let _ = writeln!(
                out,
                "// CANDIDATE: observed report id 0x{id:02x} ({len} bytes)."
            );
            let _ = writeln!(out, "pub const CANDIDATE_REPORT_{idx}_ID: u8 = 0x{id:02x};");
            let _ = writeln!(out, "pub const CANDIDATE_REPORT_{idx}_LEN: usize = {len};");
        }
    }

    if let Some(ana) = analysis {
        for (idx, diff) in ana.candidate_diffs.iter().enumerate() {
            let _ = writeln!(
                out,
                "\n// CANDIDATE: diff group '{}' (if {}, {:?}, report 0x{:02x}, {} bytes):",
                diff.group, diff.interface, diff.transfer, diff.report_id, diff.byte_len
            );
            for note in &diff.candidate_notes {
                let _ = writeln!(out, "// CANDIDATE:   - {note}");
            }
            if let Some(first_diff) = diff.differing_bytes.first() {
                let _ = writeln!(
                    out,
                    "pub const CANDIDATE_DIFF_{idx}_FIRST_OFFSET: usize = {};",
                    first_diff.offset
                );
            }
        }
    }

    out.trim_end().to_owned()
}
