// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! CLI subcommands for `lightsmith support ...`.
//!
//! Runs locally as the invoking user without contacting the Lightsmith daemon.

#![forbid(unsafe_code)]

use std::io::{self, Write};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use clap::{Args, Subcommand, ValueEnum};
use lightsmith_core::{Error, Result};
use lightsmith_support::DeviceSelection;
use lightsmith_support::analyze::analyze_session;
use lightsmith_support::bundle::{BundleOptions, build_bundle};
use lightsmith_support::capture::{
    SystemCaptureEnvironment, check_capture, execute_capture_start, import_capture,
    plan_capture_start, render_capture_check,
};
use lightsmith_support::enumerate::{
    SystemEnumerator, enumerate_device, enumerate_summary, render_device_human,
    render_summary_table,
};
use lightsmith_support::marks::{MarkKind, append_mark};
use lightsmith_support::probe::{ProbeRequest, SystemProbeBackend, run_probe};
use lightsmith_support::replay::{ReplayRequest, execute_replay};
use lightsmith_support::report::{
    ReportTemplate, SystemBrowserOpener, SystemGhRunner, render_report_draft, submit_report_gh,
    submit_report_open,
};
use lightsmith_support::review::review_bundle;
use lightsmith_support::session::{
    SupportStore, clean_sessions, list_sessions, render_sessions_table, start_session,
};

use crate::output::Output;

#[derive(Debug, Args)]
pub struct SupportArgs {
    #[command(subcommand)]
    pub command: SupportCommand,
}

#[derive(Debug, Subcommand)]
pub enum SupportCommand {
    /// Passively describe one USB HID device or list all connected USB HID devices.
    Enumerate {
        /// Optional Lightsmith device id (or `<vid4>:<pid4>`).
        device: Option<String>,
        /// USB Vendor ID in hex (e.g. `093a`). Must be paired with `--pid`.
        #[arg(long, value_name = "HEX")]
        vid: Option<String>,
        /// USB Product ID in hex (e.g. `522c`). Must be paired with `--vid`.
        #[arg(long, value_name = "HEX")]
        pid: Option<String>,
    },

    /// Level 1 opt-in read-only probe: issue GET_FEATURE / GET_INPUT for declared report IDs only.
    Probe {
        /// Optional Lightsmith device id (or `<vid4>:<pid4>`).
        device: Option<String>,
        /// USB Vendor ID in hex (paired with `--pid`).
        #[arg(long, value_name = "HEX")]
        vid: Option<String>,
        /// USB Product ID in hex (paired with `--vid`).
        #[arg(long, value_name = "HEX")]
        pid: Option<String>,
        /// Session id to attach `probe.json` and consent log to.
        #[arg(long, value_name = "SESSION")]
        session: Option<String>,
        /// Explicitly allow read-only HID GET_FEATURE / GET_INPUT requests (never writes).
        #[arg(long = "read-reports")]
        read_reports: bool,
        /// Confirm reading declared reports from the device.
        #[arg(long)]
        yes: bool,
    },

    /// Start, list, or delete local support sessions.
    Session(SessionArgs),

    /// Check capture tools, record a USBPcap session, or import a Wireshark capture.
    Capture(CaptureArgs),

    /// Append a timestamped label to a support session during a capture.
    Mark {
        /// Session id (optional — defaults to the most recently started session) or mark label.
        first: String,
        /// Mark label when a session id was passed as the first argument.
        second: Option<String>,
        /// Explicit session id override.
        #[arg(long, value_name = "SESSION")]
        session: Option<String>,
        /// Kind of action being marked (`normal`, `firmware`, or `save`).
        #[arg(long, value_enum, default_value_t = CliMarkKind::Normal)]
        kind: CliMarkKind,
    },

    /// Analyze a session's capture and marks into `analysis.json` and `notes.md`.
    Analyze {
        /// Session id (defaults to the most recently started session if omitted).
        session: Option<String>,
        /// Optional clock offset in milliseconds when aligning marks to capture packets.
        #[arg(long = "offset-ms", allow_hyphen_values = true)]
        offset_ms: Option<i64>,
    },

    /// Build a redacted, reviewable bundle folder and deterministic zip archive for a session.
    Bundle {
        /// Session id (defaults to the most recently started session if omitted).
        session: Option<String>,
        /// Include a filtered target-only capture (`capture.filtered.pcapng`) in the bundle.
        #[arg(long = "include-pcap")]
        include_pcap: bool,
        /// Keep standard HID keyboard/mouse/consumer input reports in the filtered capture.
        #[arg(long = "include-standard-input")]
        include_standard_input: bool,
    },

    /// Print the privacy review (`REVIEW.md`) for a session's bundle, or approve it for sharing.
    Review {
        /// Session id (defaults to the most recently started session if omitted).
        session: Option<String>,
        /// Record human approval bound to the current bundle's SHA-256 hash.
        #[arg(long)]
        approve: bool,
    },

    /// Render a GitHub issue draft from a bundle, or open/create it after bundle approval.
    Report {
        /// Session id (defaults to the most recently started session if omitted).
        session: Option<String>,
        /// Issue template (`device-request` or `capture-submission`).
        #[arg(long, value_enum)]
        template: Option<CliReportTemplate>,
        /// Target GitHub repository in `owner/repo` form (default: `spa5k/lightsmith`).
        #[arg(long, value_name = "OWNER/REPO")]
        repo: Option<String>,
        /// Open the prefilled new-issue URL in your default browser (requires approval and `--yes`).
        #[arg(long)]
        open: bool,
        /// Create the issue using the GitHub CLI `gh` (requires approval and `--yes`).
        #[arg(long)]
        gh: bool,
        /// Confirm sending the drafted issue body outward via `--open` or `--gh`.
        #[arg(long)]
        yes: bool,
    },

    /// Level 2 opt-in write path: replay byte-identical captured host-to-device reports for one `normal` mark.
    Replay {
        /// Session id.
        session: String,
        /// Exact label of the `normal` mark to replay.
        #[arg(long, value_name = "LABEL")]
        mark: String,
        /// Confirm the connected target device VID:PID (`<vid4>:<pid4>`).
        #[arg(long = "confirm-device", value_name = "VID:PID")]
        confirm_device: String,
        /// Acknowledge that replaying vendor commands can change device settings unpredictably.
        #[arg(long = "accept-risk")]
        accept_risk: bool,
        /// Confirm sending the captured reports to the device.
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Debug, Args)]
pub struct SessionArgs {
    #[command(subcommand)]
    pub command: SessionCommand,
}

#[derive(Debug, Subcommand)]
pub enum SessionCommand {
    /// Start a new session for a connected USB HID device.
    Start {
        /// Optional Lightsmith device id (or `<vid4>:<pid4>`).
        device: Option<String>,
        /// USB Vendor ID in hex (e.g. `093a`). Must be paired with `--pid`.
        #[arg(long, value_name = "HEX")]
        vid: Option<String>,
        /// USB Product ID in hex (e.g. `522c`). Must be paired with `--vid`.
        #[arg(long, value_name = "HEX")]
        pid: Option<String>,
        /// Optional short slug appended to the session folder name.
        #[arg(long, value_name = "SLUG")]
        name: Option<String>,
    },

    /// List existing local support sessions.
    List,

    /// Delete one support session, or all sessions with `--all --yes`.
    Clean {
        /// Session id to delete.
        session: Option<String>,
        /// Delete every support session under the support root (requires `--yes`).
        #[arg(long)]
        all: bool,
        /// Confirm deleting all support sessions.
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Debug, Args)]
pub struct CaptureArgs {
    #[command(subcommand)]
    pub command: CaptureCommand,
}

#[derive(Debug, Subcommand)]
pub enum CaptureCommand {
    /// Check USBPcap, Wireshark, elevation, and the session device's USB root hub.
    Check {
        /// Optional session id (defaults to the most recently started session if any).
        session: Option<String>,
    },

    /// Record the target device's root hub with USBPcap in the foreground until Ctrl+C or `--duration`.
    Start {
        /// Session id (defaults to the most recently started session if omitted).
        session: Option<String>,
        /// Optional capture duration in seconds.
        #[arg(long, value_name = "SECONDS")]
        duration: Option<u64>,
        /// Optional explicit USBPcap filter device (e.g. `\\.\USBPcap1`).
        #[arg(long, value_name = "FILTER")]
        device: Option<String>,
    },

    /// Import a `.pcapng` or `.pcap` file recorded manually in Wireshark into a session.
    Import {
        /// Session id.
        session: String,
        /// Path to the `.pcapng` or `.pcap` capture file.
        file: PathBuf,
        /// Optional clock offset in milliseconds applied when aligning marks to capture packets.
        #[arg(long = "offset-ms", default_value_t = 0, allow_hyphen_values = true)]
        offset_ms: i64,
    },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum CliMarkKind {
    Normal,
    Firmware,
    Save,
}

impl From<CliMarkKind> for MarkKind {
    fn from(k: CliMarkKind) -> Self {
        match k {
            CliMarkKind::Normal => Self::Normal,
            CliMarkKind::Firmware => Self::Firmware,
            CliMarkKind::Save => Self::Save,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum CliReportTemplate {
    DeviceRequest,
    CaptureSubmission,
}

impl From<CliReportTemplate> for ReportTemplate {
    fn from(t: CliReportTemplate) -> Self {
        match t {
            CliReportTemplate::DeviceRequest => Self::DeviceRequest,
            CliReportTemplate::CaptureSubmission => Self::CaptureSubmission,
        }
    }
}

pub async fn run(args: SupportArgs, out: &Output) -> Result<()> {
    match args.command {
        SupportCommand::Enumerate { device, vid, pid } => {
            let selection =
                DeviceSelection::from_args(device.as_deref(), vid.as_deref(), pid.as_deref())?;
            let enumerator = SystemEnumerator;
            match selection {
                None => {
                    let summary = enumerate_summary(&enumerator)?;
                    out.emit(&summary, &[], || {
                        let mut stdout = io::stdout().lock();
                        let _ = write!(stdout, "{}", render_summary_table(&summary));
                    });
                }
                Some(sel) => {
                    let doc = enumerate_device(&enumerator, &sel)?;
                    out.emit(&doc, &[], || {
                        let mut stdout = io::stdout().lock();
                        let _ = write!(stdout, "{}", render_device_human(&doc));
                    });
                }
            }
            Ok(())
        }
        SupportCommand::Probe {
            device,
            vid,
            pid,
            session,
            read_reports,
            yes,
        } => {
            let selection =
                DeviceSelection::from_args(device.as_deref(), vid.as_deref(), pid.as_deref())?;
            let store = SupportStore::default_user()?;
            let enumerator = SystemEnumerator;
            let mut backend = SystemProbeBackend;
            let result = run_probe(
                &store,
                &enumerator,
                &mut backend,
                &ProbeRequest {
                    selection,
                    session_id: session,
                    read_reports,
                    yes,
                    pace: true,
                },
            )?;
            out.emit(&result, &[], || {
                let mut stdout = io::stdout().lock();
                let _ = writeln!(
                    stdout,
                    "Probed {}:{} ({}/{} declared reports read)",
                    result.vid, result.pid, result.reports_succeeded, result.reports_attempted
                );
                for r in &result.reports {
                    if r.ok {
                        let _ = writeln!(
                            stdout,
                            "  if{} {}/{} {} 0x{:02x} ({} B): {}",
                            r.interface,
                            r.usage_page,
                            r.usage,
                            r.kind,
                            r.report_id,
                            r.declared_bytes,
                            r.bytes_hex.as_deref().unwrap_or("")
                        );
                    } else {
                        let _ = writeln!(
                            stdout,
                            "  if{} {}/{} {} 0x{:02x} ({} B): ERROR {}",
                            r.interface,
                            r.usage_page,
                            r.usage,
                            r.kind,
                            r.report_id,
                            r.declared_bytes,
                            r.error.as_deref().unwrap_or("unknown")
                        );
                    }
                }
                if let Some(ref p) = result.saved_path {
                    let _ = writeln!(stdout, "Saved: {p}");
                }
            });
            Ok(())
        }
        SupportCommand::Session(s) => run_session(s, out),
        SupportCommand::Capture(c) => run_capture(c, out).await,
        SupportCommand::Mark {
            first,
            second,
            session,
            kind,
        } => {
            let (resolved_session, label) = match (session, second) {
                (Some(s), None) => (Some(s), first),
                (Some(_), Some(_)) => {
                    return Err(Error::invalid_params(
                        "pass either `--session <id> <label>` or `<session> <label>`, not both",
                    ));
                }
                (None, Some(label)) => (Some(first), label),
                (None, None) => (None, first),
            };
            let store = SupportStore::default_user()?;
            let result = append_mark(&store, resolved_session.as_deref(), &label, kind.into())?;
            out.emit(&result, &[], || {
                let mut stdout = io::stdout().lock();
                let _ = writeln!(
                    stdout,
                    "Marked #{} [{}] '{}' in session {} ({})",
                    result.index,
                    result.mark.kind,
                    result.mark.label,
                    result.session_id,
                    result.mark.t_utc
                );
            });
            Ok(())
        }
        SupportCommand::Analyze { session, offset_ms } => {
            let store = SupportStore::default_user()?;
            let session_id = store.resolve_session_id(session.as_deref())?;
            let result = analyze_session(&store, &session_id, offset_ms)?;
            let warnings: Vec<lightsmith_proto::types::Warning> = result
                .warnings
                .iter()
                .map(|w| lightsmith_proto::types::Warning {
                    code: "analyze_warning".to_owned(),
                    message: w.clone(),
                    hint: None,
                })
                .collect();
            out.emit(&result, &warnings, || {
                let mut stdout = io::stdout().lock();
                let _ = writeln!(stdout, "Analyzed session {}", result.session_id);
                let _ = writeln!(
                    stdout,
                    "  target packets:   {} (dropped {} from other devices)",
                    result.target_packets, result.dropped_other_device_packets
                );
                let _ = writeln!(stdout, "  segments:         {}", result.segments_count);
                let _ = writeln!(
                    stdout,
                    "  candidate diffs:  {}",
                    result.candidate_diffs_count
                );
                let _ = writeln!(stdout, "  analysis.json:    {}", result.analysis_path);
                let _ = writeln!(stdout, "  notes.md:         {}", result.notes_path);
            });
            Ok(())
        }
        SupportCommand::Bundle {
            session,
            include_pcap,
            include_standard_input,
        } => {
            let store = SupportStore::default_user()?;
            let session_id = store.resolve_session_id(session.as_deref())?;
            let result = build_bundle(
                &store,
                &session_id,
                BundleOptions {
                    include_pcap,
                    include_standard_input,
                },
            )?;
            let warnings: Vec<lightsmith_proto::types::Warning> = result
                .warnings
                .iter()
                .map(|w| lightsmith_proto::types::Warning {
                    code: "bundle_warning".to_owned(),
                    message: w.clone(),
                    hint: None,
                })
                .collect();
            out.emit(&result, &warnings, || {
                let mut stdout = io::stdout().lock();
                let _ = writeln!(stdout, "Bundled session {}", result.session_id);
                let _ = writeln!(stdout, "  folder:  {}", result.bundle_dir);
                let _ = writeln!(stdout, "  archive: {}", result.zip_path);
                let _ = writeln!(stdout, "  sha256:  {}", result.zip_sha256);
                let _ = writeln!(stdout, "  files:   {}", result.files.len());
                let _ = writeln!(
                    stdout,
                    "Next: inspect with `lightsmith support review {}`",
                    result.session_id
                );
            });
            Ok(())
        }
        SupportCommand::Review { session, approve } => {
            let store = SupportStore::default_user()?;
            let session_id = store.resolve_session_id(session.as_deref())?;
            let result = review_bundle(&store, &session_id, approve)?;
            out.emit(&result, &[], || {
                let mut stdout = io::stdout().lock();
                let _ = write!(stdout, "{}", result.review_markdown);
                let _ = writeln!(stdout, "Bundle folder: {}", result.bundle_dir);
                let _ = writeln!(stdout, "Archive path:  {}", result.zip_path);
                let _ = writeln!(stdout, "Archive hash:  {}", result.zip_sha256);
                let _ = writeln!(
                    stdout,
                    "Status:        {}",
                    if result.approved {
                        "APPROVED"
                    } else {
                        "not approved (run with --approve after inspecting)"
                    }
                );
            });
            Ok(())
        }
        SupportCommand::Report {
            session,
            template,
            repo,
            open,
            gh,
            yes,
        } => {
            if open && gh {
                return Err(Error::invalid_params(
                    "pass either `--open` or `--gh`, not both",
                ));
            }
            let store = SupportStore::default_user()?;
            let session_id = store.resolve_session_id(session.as_deref())?;
            let tmpl = template.map(Into::into);
            let result = if open {
                submit_report_open(
                    &store,
                    &session_id,
                    tmpl,
                    repo.as_deref(),
                    yes,
                    &SystemBrowserOpener,
                )?
            } else if gh {
                submit_report_gh(
                    &store,
                    &session_id,
                    tmpl,
                    repo.as_deref(),
                    yes,
                    &SystemGhRunner,
                )?
            } else {
                render_report_draft(&store, &session_id, tmpl, repo.as_deref())?
            };
            out.emit(&result, &[], || {
                let mut stdout = io::stdout().lock();
                if result.submitted {
                    if let Some(ref url) = result.url {
                        let _ = writeln!(stdout, "Issue URL: {url}");
                    }
                    if let Some(ref instr) = result.attach_instruction {
                        let _ = writeln!(stdout, "{instr}");
                    }
                } else {
                    let _ = writeln!(stdout, "Title: {}\n", result.title);
                    let _ = write!(stdout, "{}", result.body);
                    let _ = writeln!(stdout, "\nArchive to attach: {}", result.zip_path);
                }
            });
            Ok(())
        }
        SupportCommand::Replay {
            session,
            mark,
            confirm_device,
            accept_risk,
            yes,
        } => {
            let store = SupportStore::default_user()?;
            let enumerator = SystemEnumerator;
            let result = execute_replay(
                &store,
                &enumerator,
                &ReplayRequest {
                    session_id: session,
                    mark,
                    confirm_device,
                    accept_risk,
                    yes,
                    pace: true,
                },
                |warn| {
                    let mut stderr = io::stderr().lock();
                    let _ = writeln!(stderr, "{warn}");
                    let _ = stderr.flush();
                },
            )?;
            out.emit(&result, &[], || {
                let mut stdout = io::stdout().lock();
                let _ = writeln!(
                    stdout,
                    "Replayed {} report(s) for mark '{}' to {}:{} (recorded in session consent log).",
                    result.reports_sent, result.mark, result.vid, result.pid
                );
            });
            Ok(())
        }
    }
}

async fn run_capture(args: CaptureArgs, out: &Output) -> Result<()> {
    let store = SupportStore::default_user()?;
    let env = SystemCaptureEnvironment;
    match args.command {
        CaptureCommand::Check { session } => {
            let result = check_capture(&store, session.as_deref(), &env)?;
            out.emit(&result, &[], || {
                let mut stdout = io::stdout().lock();
                let _ = write!(stdout, "{}", render_capture_check(&result));
            });
            Ok(())
        }
        CaptureCommand::Start {
            session,
            duration,
            device,
        } => {
            let session_id = store.resolve_session_id(session.as_deref())?;
            let plan = plan_capture_start(&store, &session_id, duration, device.as_deref(), &env)?;
            let stop = Arc::new(AtomicBool::new(false));
            let stop_sig = Arc::clone(&stop);
            let sig_task = tokio::spawn(async move {
                let _ = tokio::signal::ctrl_c().await;
                stop_sig.store(true, Ordering::Relaxed);
            });
            let store_clone = store.clone();
            let plan_clone = plan.clone();
            let result = tokio::task::spawn_blocking(move || {
                execute_capture_start(&store_clone, &plan_clone, stop)
            })
            .await
            .map_err(|e| Error::internal(format!("capture task failed: {e}")))??;
            sig_task.abort();

            out.emit(&result, &[], || {
                let mut stdout = io::stdout().lock();
                let _ = writeln!(
                    stdout,
                    "Captured {} bytes ({}) to {}",
                    result.file_size, result.link_type, result.capture_path
                );
            });
            Ok(())
        }
        CaptureCommand::Import {
            session,
            file,
            offset_ms,
        } => {
            let result = import_capture(&store, &session, &file, offset_ms)?;
            out.emit(&result, &[], || {
                let mut stdout = io::stdout().lock();
                let _ = writeln!(
                    stdout,
                    "Imported {} bytes ({}) into session {}",
                    result.file_size, result.link_type, result.session_id
                );
                let _ = writeln!(stdout, "  saved: {}", result.capture_path);
            });
            Ok(())
        }
    }
}

fn run_session(args: SessionArgs, out: &Output) -> Result<()> {
    let store = SupportStore::default_user()?;
    match args.command {
        SessionCommand::Start {
            device,
            vid,
            pid,
            name,
        } => {
            let selection = DeviceSelection::from_args(
                device.as_deref(),
                vid.as_deref(),
                pid.as_deref(),
            )?
            .ok_or_else(|| {
                Error::invalid_params("a target device is required to start a session").with_hint(
                    "Pass `--vid <hex> --pid <hex>` or a device id from `lightsmith support enumerate`.",
                )
            })?;
            let enumerator = SystemEnumerator;
            let result = start_session(&store, &enumerator, &selection, name.as_deref())?;
            out.emit(&result, &[], || {
                let mut stdout = io::stdout().lock();
                let _ = writeln!(stdout, "Started session {}", result.session_id);
                let _ = writeln!(stdout, "  dir: {}", result.session_dir);
            });
            Ok(())
        }
        SessionCommand::List => {
            let result = list_sessions(&store)?;
            out.emit(&result, &[], || {
                let mut stdout = io::stdout().lock();
                let _ = write!(stdout, "{}", render_sessions_table(&result));
            });
            Ok(())
        }
        SessionCommand::Clean { session, all, yes } => {
            let result = clean_sessions(&store, session.as_deref(), all, yes)?;
            out.emit(&result, &[], || {
                let mut stdout = io::stdout().lock();
                if result.removed.is_empty() {
                    let _ = writeln!(stdout, "No support sessions to delete.");
                } else {
                    for id in &result.removed {
                        let _ = writeln!(stdout, "Deleted session {id}");
                    }
                }
            });
            Ok(())
        }
    }
}
