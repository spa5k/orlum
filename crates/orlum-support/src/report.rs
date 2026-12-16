// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! GitHub issue body rendering and opt-in submission (`support report`, design D9).
//!
//! Draft rendering needs no approval and never starts any external program.
//! Submitting (`--open --yes` or `--gh --yes`) requires an approved bundle (`not_reviewed`
//! otherwise) and explicit `--yes` (`consent_required` otherwise).

#![forbid(unsafe_code)]

use std::path::Path;
use std::process::Command;

use orlum_core::{Error, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::bundle::BundleManifest;
use crate::model::DeviceEnumerateDoc;
use crate::review::{require_approved_bundle, review_bundle};
use crate::session::SupportStore;

/// Default GitHub repository slug (overridable via `--repo`).
pub const DEFAULT_REPO: &str = "spa5k/orlum";

/// Maximum prefilled browser URL length before trimming the body with a paste note.
const MAX_URL_LEN: usize = 6000;

/// GitHub issue template target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ReportTemplate {
    DeviceRequest,
    CaptureSubmission,
}

impl ReportTemplate {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::DeviceRequest => "device-request",
            Self::CaptureSubmission => "capture-submission",
        }
    }

    pub const fn template_filename(self) -> &'static str {
        match self {
            Self::DeviceRequest => "device-request.yml",
            Self::CaptureSubmission => "capture-submission.yml",
        }
    }
}

/// Output of `support report` (draft or submitted).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReportResult {
    pub session_id: String,
    pub template: ReportTemplate,
    pub repo: String,
    pub title: String,
    pub body: String,
    pub approved: bool,
    pub zip_path: String,
    pub zip_sha256: String,
    pub submitted: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub submission_mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attach_instruction: Option<String>,
}

/// Injectable browser opener (allows tests to avoid launching a real browser).
pub trait BrowserOpener {
    fn open_url(&self, url: &str) -> Result<()>;
}

/// Injectable GitHub CLI (`gh`) runner (allows tests to avoid calling real `gh`).
pub trait GhRunner {
    fn check_available_and_authed(&self) -> Result<()>;
    fn create_issue(&self, repo: &str, title: &str, body_file: &Path) -> Result<String>;
}

/// Default system browser launcher.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemBrowserOpener;

impl BrowserOpener for SystemBrowserOpener {
    fn open_url(&self, url: &str) -> Result<()> {
        #[cfg(windows)]
        let status = Command::new("powershell")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "Start-Process",
                url,
            ])
            .status();

        #[cfg(target_os = "macos")]
        let status = Command::new("open").arg(url).status();

        #[cfg(all(not(windows), not(target_os = "macos")))]
        let status = Command::new("xdg-open").arg(url).status();

        let status = status
            .map_err(|e| Error::unsupported("failed to launch default browser").with_source(e))?;
        if !status.success() {
            return Err(Error::unsupported(format!(
                "default browser launcher exited with status {status}"
            )));
        }
        Ok(())
    }
}

/// Default system `gh` CLI runner.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemGhRunner;

impl GhRunner for SystemGhRunner {
    fn check_available_and_authed(&self) -> Result<()> {
        let ver = Command::new("gh").arg("--version").output();
        match ver {
            Ok(out) if out.status.success() => {}
            _ => {
                return Err(Error::unsupported(
                    "GitHub CLI (`gh`) is not installed or not on PATH",
                )
                .with_hint(
                    "Install GitHub CLI (`gh`), or use `orlum support report <session> --open --yes` to open the prefilled issue in your browser.",
                ));
            }
        }
        let auth = Command::new("gh").args(["auth", "status"]).output();
        match auth {
            Ok(out) if out.status.success() => Ok(()),
            _ => Err(Error::unsupported("GitHub CLI (`gh`) is not signed in").with_hint(
                "Run `gh auth login`, or use `orlum support report <session> --open --yes` to open the prefilled issue in your browser.",
            )),
        }
    }

    fn create_issue(&self, repo: &str, title: &str, body_file: &Path) -> Result<String> {
        let out = Command::new("gh")
            .args([
                "issue",
                "create",
                "--repo",
                repo,
                "--title",
                title,
                "--body-file",
            ])
            .arg(body_file)
            .output()
            .map_err(|e| {
                Error::unsupported("failed to execute `gh issue create`")
                    .with_source(e)
                    .with_hint(
                        "Use `--open --yes` instead to open the prefilled issue in your browser.",
                    )
            })?;
        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr);
            return Err(
                Error::internal(format!("`gh issue create` failed: {}", stderr.trim()))
                    .with_hint("Check your GitHub authentication or retry with `--open --yes`."),
            );
        }
        let url = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        Ok(url)
    }
}

/// Render a draft GitHub issue title and markdown body from the session's bundle.
///
/// Requires a built bundle (`not_found` otherwise). Does NOT require approval and never starts
/// any external program.
pub fn render_report_draft(
    store: &SupportStore,
    session_id: &str,
    template: Option<ReportTemplate>,
    repo: Option<&str>,
) -> Result<ReportResult> {
    let review = review_bundle(store, session_id, false)?;
    let (dir, _meta) = store.load_session(session_id)?;
    let bundle_dir = dir.join("bundle");

    let manifest_bytes = std::fs::read(bundle_dir.join("manifest.json"))
        .map_err(|e| Error::internal("failed to read manifest.json").with_source(e))?;
    let manifest: BundleManifest = serde_json::from_slice(&manifest_bytes)
        .map_err(|e| Error::internal("corrupted manifest.json").with_source(e))?;

    let enum_text = std::fs::read_to_string(bundle_dir.join("enumerate.json"))
        .map_err(|e| Error::internal("failed to read bundle/enumerate.json").with_source(e))?;
    let enum_doc: DeviceEnumerateDoc = serde_json::from_str(&enum_text)
        .map_err(|e| Error::internal("corrupted bundle/enumerate.json").with_source(e))?;

    let notes_text = std::fs::read_to_string(bundle_dir.join("notes.md")).unwrap_or_default();

    let chosen_template = template.unwrap_or(if manifest.capture_analyzed {
        ReportTemplate::CaptureSubmission
    } else {
        ReportTemplate::DeviceRequest
    });
    let repo_slug = validate_repo_slug(repo.unwrap_or(DEFAULT_REPO))?;

    let device_label = match (&enum_doc.device.manufacturer, &enum_doc.device.product) {
        (Some(m), Some(p)) => format!("{m} {p}"),
        (None, Some(p)) => p.clone(),
        (Some(m), None) => m.clone(),
        (None, None) => format!("{}:{}", enum_doc.device.vid, enum_doc.device.pid),
    };

    let (title, body) = match chosen_template {
        ReportTemplate::DeviceRequest => (
            format!(
                "Device request: {device_label} ({}:{})",
                enum_doc.device.vid, enum_doc.device.pid
            ),
            render_device_request_body(
                &device_label,
                &enum_doc,
                &enum_text,
                &manifest,
                &review.zip_sha256,
            ),
        ),
        ReportTemplate::CaptureSubmission => (
            format!(
                "Capture submission: {device_label} ({}:{})",
                enum_doc.device.vid, enum_doc.device.pid
            ),
            render_capture_submission_body(
                &device_label,
                &enum_doc,
                &notes_text,
                &manifest,
                &review.zip_sha256,
            ),
        ),
    };

    Ok(ReportResult {
        session_id: session_id.to_owned(),
        template: chosen_template,
        repo: repo_slug,
        title,
        body,
        approved: review.approved,
        zip_path: review.zip_path,
        zip_sha256: review.zip_sha256,
        submitted: false,
        submission_mode: None,
        url: None,
        attach_instruction: None,
    })
}

/// Open a prefilled GitHub new-issue URL in the user's browser (requires approval + `--yes`).
pub fn submit_report_open(
    store: &SupportStore,
    session_id: &str,
    template: Option<ReportTemplate>,
    repo: Option<&str>,
    yes: bool,
    opener: &dyn BrowserOpener,
) -> Result<ReportResult> {
    if !yes {
        return Err(
            Error::invalid_params("refusing to open a browser to submit a report without --yes")
                .with_reason(orlum_core::reason::CONSENT_REQUIRED)
                .with_hint(
                    "Pass `--open --yes` after reviewing and approving the bundle to open the prefilled GitHub issue page.",
                ),
        );
    }
    let _approved = require_approved_bundle(store, session_id)?;
    let mut draft = render_report_draft(store, session_id, template, repo)?;
    let url = build_prefilled_issue_url(
        &draft.repo,
        draft.template.template_filename(),
        &draft.title,
        &draft.body,
        session_id,
    );
    opener.open_url(&url)?;

    let (dir, mut meta) = store.load_session(session_id)?;
    meta.log_consent(
        "report_open",
        vec!["--open".to_owned(), "--yes".to_owned()],
        format!(
            "opened new-issue URL for {} ({})",
            draft.repo,
            draft.template.as_str()
        ),
    );
    store.save_session(&dir, &meta)?;

    draft.submitted = true;
    draft.submission_mode = Some("open".to_owned());
    draft.url = Some(url);
    draft.attach_instruction = Some(format!(
        "GitHub does not allow automatic file attachments. Drag and drop this archive into the issue before submitting: {}",
        draft.zip_path
    ));
    Ok(draft)
}

/// Create the GitHub issue via `gh issue create` (requires approval + `--yes`).
pub fn submit_report_gh(
    store: &SupportStore,
    session_id: &str,
    template: Option<ReportTemplate>,
    repo: Option<&str>,
    yes: bool,
    gh: &dyn GhRunner,
) -> Result<ReportResult> {
    if !yes {
        return Err(
            Error::invalid_params("refusing to create a GitHub issue with `gh` without --yes")
                .with_reason(orlum_core::reason::CONSENT_REQUIRED)
                .with_hint(
                    "Pass `--gh --yes` after reviewing and approving the bundle to create the issue via GitHub CLI.",
                ),
        );
    }
    let _approved = require_approved_bundle(store, session_id)?;
    gh.check_available_and_authed()?;

    let mut draft = render_report_draft(store, session_id, template, repo)?;
    let (dir, mut meta) = store.load_session(session_id)?;
    let body_file = dir.join("report-body.md");
    std::fs::write(&body_file, draft.body.as_bytes()).map_err(|e| {
        Error::internal(format!(
            "failed to write temporary body file '{}'",
            body_file.display()
        ))
        .with_source(e)
    })?;

    let issue_url = gh.create_issue(&draft.repo, &draft.title, &body_file)?;
    meta.log_consent(
        "report_gh",
        vec!["--gh".to_owned(), "--yes".to_owned()],
        format!("created issue via gh in {}: {issue_url}", draft.repo),
    );
    store.save_session(&dir, &meta)?;

    draft.submitted = true;
    draft.submission_mode = Some("gh".to_owned());
    draft.url = Some(issue_url);
    draft.attach_instruction = Some(format!(
        "GitHub CLI cannot attach zip archives directly. Open the issue above and drag this archive into a comment or edit the issue body: {}",
        draft.zip_path
    ));
    Ok(draft)
}

/// Build the prefilled GitHub new-issue URL, trimming the body cleanly if it exceeds URL limits.
pub fn build_prefilled_issue_url(
    repo: &str,
    template_file: &str,
    title: &str,
    body: &str,
    session_id: &str,
) -> String {
    let base = format!(
        "https://github.com/{repo}/issues/new?template={}&title={}&body=",
        percent_encode(template_file),
        percent_encode(title)
    );
    let encoded_full = percent_encode(body);
    if base.len() + encoded_full.len() <= MAX_URL_LEN {
        return format!("{base}{encoded_full}");
    }

    let suffix = format!(
        "\n\n---\n*(Trimmed to fit browser URL limits. Run `orlum support report {session_id}` to paste the full body and attach the zip archive.)*\n"
    );
    let encoded_suffix = percent_encode(&suffix);
    let budget = MAX_URL_LEN.saturating_sub(base.len() + encoded_suffix.len());

    let mut cut = String::new();
    let mut used = 0usize;
    for ch in body.chars() {
        let mut buf = [0u8; 4];
        let enc = percent_encode(ch.encode_utf8(&mut buf));
        if used + enc.len() > budget {
            break;
        }
        cut.push_str(&enc);
        used += enc.len();
    }
    format!("{base}{cut}{encoded_suffix}")
}

fn validate_repo_slug(slug: &str) -> Result<String> {
    let trimmed = slug.trim();
    let Some((owner, name)) = trimmed.split_once('/') else {
        return Err(Error::invalid_params(format!(
            "invalid repository slug '{slug}': expected `owner/repo`"
        )));
    };
    let valid_part = |s: &str| {
        !s.is_empty()
            && !s.contains('/')
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    };
    if !valid_part(owner) || !valid_part(name) {
        return Err(Error::invalid_params(format!(
            "invalid repository slug '{slug}': expected `owner/repo`"
        )));
    }
    Ok(trimmed.to_owned())
}

fn render_device_request_body(
    device_label: &str,
    doc: &DeviceEnumerateDoc,
    enum_json: &str,
    manifest: &BundleManifest,
    zip_sha256: &str,
) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    let _ = writeln!(out, "### Vendor and model\n\n{device_label}\n");
    let _ = writeln!(out, "### USB VID (Vendor ID)\n\n`{}`\n", doc.device.vid);
    let _ = writeln!(out, "### USB PID (Product ID)\n\n`{}`\n", doc.device.pid);
    let _ = writeln!(out, "### Interfaces and reports summary\n");
    write_interface_table(&mut out, doc);
    let _ = writeln!(
        out,
        "\n### `orlum support enumerate` output\n\n```json\n{}\n```\n",
        enum_json.trim()
    );
    let _ = writeln!(
        out,
        "### Vendor app name and version\n\n*(Fill in the vendor software name and version if you have it installed.)*\n"
    );
    let _ = writeln!(
        out,
        "### Settings that matter to you\n\n*(List lighting zones, DPI, polling rate, battery, sidetone, or other settings you want supported.)*\n"
    );
    let _ = writeln!(out, "### Bundle archive\n");
    let _ = writeln!(
        out,
        "- Session: `{}` (Orlum `{}`)",
        manifest.session_id, manifest.tool_version
    );
    let _ = writeln!(out, "- Archive SHA-256: `{zip_sha256}`");
    let _ = writeln!(
        out,
        "- Capture analyzed: {}",
        if manifest.capture_analyzed {
            "yes"
        } else {
            "no (enumeration-only)"
        }
    );
    out
}

fn render_capture_submission_body(
    device_label: &str,
    doc: &DeviceEnumerateDoc,
    notes_text: &str,
    manifest: &BundleManifest,
    zip_sha256: &str,
) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    let _ = writeln!(
        out,
        "### Related device request\n\n*(Link `#<issue>` if one exists.)*\n"
    );
    let _ = writeln!(out, "### Device\n");
    let _ = writeln!(
        out,
        "- **Device:** {device_label} (`{}:{}`)",
        doc.device.vid, doc.device.pid
    );
    let _ = writeln!(out, "- **Host OS:** {} ({})", doc.host.os, doc.host.arch);
    let _ = writeln!(
        out,
        "- **Driver:** service=`{}`, provider=`{}`, inf=`{}`\n",
        doc.device.driver.service.as_deref().unwrap_or("-"),
        doc.device.driver.provider.as_deref().unwrap_or("-"),
        doc.device.driver.inf.as_deref().unwrap_or("-")
    );
    write_interface_table(&mut out, doc);

    let _ = writeln!(
        out,
        "\n### Support kit version\n\n`orlum {}` (`{}`)\n",
        manifest.tool_version, manifest.schema
    );

    let _ = writeln!(out, "### Protocol notes excerpt\n");
    let preview: Vec<&str> = notes_text.lines().take(60).collect();
    if preview.is_empty() {
        let _ = writeln!(
            out,
            "*(See `notes.md` inside the attached bundle archive.)*\n"
        );
    } else {
        for line in &preview {
            let _ = writeln!(out, "{line}");
        }
        if notes_text.lines().count() > 60 {
            let _ = writeln!(
                out,
                "\n*(Truncated — full notes are in `notes.md` inside the attached bundle.)*"
            );
        }
        let _ = writeln!(out);
    }

    let _ = writeln!(out, "### Bundle contents\n");
    let _ = writeln!(out, "- Archive SHA-256: `{zip_sha256}`");
    let _ = writeln!(
        out,
        "- Capture analyzed: `{}` | Filtered pcap included: `{}` | Standard input included: `{}`",
        manifest.capture_analyzed, manifest.include_pcap, manifest.include_standard_input
    );
    let _ = writeln!(
        out,
        "- Leftover privacy scan passed: `{}`\n",
        manifest.leftover_scan_passed
    );
    for f in &manifest.files {
        let _ = writeln!(
            out,
            "- [x] `{}` ({} bytes, sha256 `{}`)",
            f.path,
            f.bytes,
            &f.sha256[..16]
        );
    }
    let _ = writeln!(out);

    let _ = writeln!(out, "### Submission statement\n");
    let _ = writeln!(out, "- [ ] The device and captures are my own.");
    let _ = writeln!(
        out,
        "- [ ] No vendor software or firmware was decompiled, disassembled, or copied."
    );
    let _ = writeln!(
        out,
        "- [ ] I reviewed the bundle (`REVIEW.md` and file list) before sharing."
    );
    let _ = writeln!(
        out,
        "- [ ] No firmware update or bootloader operation was captured."
    );
    let _ = writeln!(
        out,
        "- [ ] I contribute these protocol notes and sanitized captures under `GPL-3.0-or-later`."
    );
    out
}

fn write_interface_table(out: &mut String, doc: &DeviceEnumerateDoc) {
    use std::fmt::Write as _;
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
}

fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + input.len() / 4);
    for b in input.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            use std::fmt::Write as _;
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}
