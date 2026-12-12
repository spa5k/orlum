// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! Capture environment checks, USBPcap control, and manual pcap/pcapng import (design D5).
//!
//! Lightsmith never installs USBPcap or Wireshark. Automated capture requires USBPcap to be
//! installed (`unsupported`/`usbpcap_not_installed` otherwise) and an elevated terminal
//! (`permission_denied`/`not_elevated` otherwise). Manual capture via Wireshark followed by
//! `support capture import` is always available.

#![forbid(unsafe_code)]

use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use lightsmith_core::{Error, Result};
use pcap_file::DataLink;
use pcap_file::pcap::PcapReader;
use pcap_file::pcapng::PcapNgReader;
use pcap_file::pcapng::blocks::Block;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::session::{CaptureRecord, SupportStore, now_utc_rfc3339};

/// Injectable probe for capture prerequisites (USBPcap, Wireshark, elevation, root hub).
pub trait CaptureEnvironment {
    fn usbpcap_service_installed(&self) -> bool;
    fn usbpcap_cmd_path(&self) -> Option<String>;
    fn wireshark_path(&self) -> Option<String>;
    fn tshark_path(&self) -> Option<String>;
    fn is_elevated(&self) -> bool;
    fn root_hub_for_instance(&self, instance_id: &str) -> (Option<String>, Option<String>);
}

/// Real OS capture environment probe.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemCaptureEnvironment;

impl CaptureEnvironment for SystemCaptureEnvironment {
    fn usbpcap_service_installed(&self) -> bool {
        #[cfg(windows)]
        {
            crate::capture_win::usbpcap_service_installed()
        }
        #[cfg(not(windows))]
        {
            false
        }
    }

    fn usbpcap_cmd_path(&self) -> Option<String> {
        #[cfg(windows)]
        {
            crate::capture_win::find_program("USBPcapCMD.exe", &["USBPcap", "Wireshark\\extcap"])
        }
        #[cfg(not(windows))]
        {
            None
        }
    }

    fn wireshark_path(&self) -> Option<String> {
        #[cfg(windows)]
        {
            crate::capture_win::find_program("Wireshark.exe", &["Wireshark"])
        }
        #[cfg(not(windows))]
        {
            None
        }
    }

    fn tshark_path(&self) -> Option<String> {
        #[cfg(windows)]
        {
            crate::capture_win::find_program("tshark.exe", &["Wireshark"])
        }
        #[cfg(not(windows))]
        {
            None
        }
    }

    fn is_elevated(&self) -> bool {
        #[cfg(windows)]
        {
            crate::capture_win::is_elevated()
        }
        #[cfg(not(windows))]
        {
            false
        }
    }

    fn root_hub_for_instance(&self, instance_id: &str) -> (Option<String>, Option<String>) {
        #[cfg(windows)]
        {
            crate::capture_win::detect_root_hub(instance_id)
        }
        #[cfg(not(windows))]
        {
            let _ = instance_id;
            (None, None)
        }
    }
}

/// Output of `support capture check`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CaptureCheckResult {
    pub usbpcap_service_installed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usbpcap_cmd_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wireshark_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tshark_path: Option<String>,
    pub elevated: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub root_hub: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usbpcap_filter: Option<String>,
    pub ready_to_capture: bool,
    pub next_step: String,
}

/// Output of `support capture start` or `support capture import`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CaptureResult {
    pub session_id: String,
    pub capture_path: String,
    pub source: String,
    pub link_type: String,
    pub file_size: u64,
    pub offset_ms: i64,
}

/// Validated plan for spawning `USBPcapCMD.exe` against a root hub.
#[derive(Debug, Clone)]
pub struct CaptureStartPlan {
    pub session_id: String,
    pub session_dir: PathBuf,
    pub usbpcap_cmd: String,
    pub filter_device: String,
    pub output_path: PathBuf,
    pub duration_s: Option<u64>,
}

/// Inspect capture tools, elevation, and optional session root hub without modifying anything.
pub fn check_capture(
    store: &SupportStore,
    session_id: Option<&str>,
    env: &dyn CaptureEnvironment,
) -> Result<CaptureCheckResult> {
    let usbpcap_service = env.usbpcap_service_installed();
    let usbpcap_cmd = env.usbpcap_cmd_path();
    let wireshark = env.wireshark_path();
    let tshark = env.tshark_path();
    let elevated = env.is_elevated();

    let resolved_session = match session_id {
        Some(id) => Some(store.load_session(id)?.1),
        None => store
            .latest_session_id()
            .ok()
            .and_then(|id| store.load_session(&id).ok().map(|(_, m)| m)),
    };

    let (sid, root_hub, usbpcap_filter) = match resolved_session {
        Some(meta) => {
            let (hub, filt) = meta
                .local_instance_id
                .as_deref()
                .map(|inst| env.root_hub_for_instance(inst))
                .unwrap_or((None, None));
            (Some(meta.session_id), hub, filt)
        }
        None => (None, None, None),
    };

    let usbpcap_present = usbpcap_service && usbpcap_cmd.is_some();
    let ready_to_capture = usbpcap_present && elevated;

    let session_placeholder = sid.as_deref().unwrap_or("<session>");
    let next_step = if !usbpcap_present {
        format!(
            "USBPcap is not installed. Lightsmith does not install capture drivers for you. \
             Install Wireshark (checking the USBPcap component) or USBPcap directly, then reopen \
             an Administrator terminal for `lightsmith support capture start {session_placeholder}` — \
             or record a capture in Wireshark and run `lightsmith support capture import {session_placeholder} <file.pcapng>`."
        )
    } else if !elevated {
        format!(
            "USBPcap is installed, but this terminal is not elevated. Open a terminal as \
             Administrator and run `lightsmith support capture start {session_placeholder}` (keep \
             this normal terminal open to run `lightsmith support mark`), or record in Wireshark \
             and run `lightsmith support capture import {session_placeholder} <file.pcapng>`."
        )
    } else if let Some(ref filt) = usbpcap_filter {
        format!(
            "Ready to capture on {filt}. Run `lightsmith support capture start {session_placeholder}` \
             in this elevated terminal, change one setting at a time in the vendor app, and run \
             `lightsmith support mark \"<label>\"` from a second terminal."
        )
    } else {
        format!(
            "Ready to capture. Run `lightsmith support capture start {session_placeholder}` in this \
             elevated terminal, change one setting at a time in the vendor app, and add marks from \
             a second terminal."
        )
    };

    Ok(CaptureCheckResult {
        usbpcap_service_installed: usbpcap_service,
        usbpcap_cmd_path: usbpcap_cmd,
        wireshark_path: wireshark,
        tshark_path: tshark,
        elevated,
        session_id: sid,
        root_hub,
        usbpcap_filter,
        ready_to_capture,
        next_step,
    })
}

/// Validate prerequisites and construct a [`CaptureStartPlan`].
///
/// Enforces `unsupported` (`usbpcap_not_installed`) and `permission_denied` (`not_elevated`)
/// before spawning any child process.
pub fn plan_capture_start(
    store: &SupportStore,
    session_id: &str,
    duration_s: Option<u64>,
    filter_override: Option<&str>,
    env: &dyn CaptureEnvironment,
) -> Result<CaptureStartPlan> {
    let (dir, meta) = store.load_session(session_id)?;

    let usbpcap_cmd = if env.usbpcap_service_installed() {
        env.usbpcap_cmd_path()
    } else {
        None
    };
    let Some(usbpcap_cmd) = usbpcap_cmd else {
        return Err(Error::unsupported(
            "USBPcap is not installed on this machine",
        )
        .with_reason("usbpcap_not_installed")
        .with_hint(format!(
            "Install USBPcap (bundled with Wireshark), or capture manually in Wireshark and import it with `lightsmith support capture import {session_id} <file.pcapng>`."
        )));
    };

    if !env.is_elevated() {
        return Err(Error::permission_denied(
            "starting a USBPcap capture requires an elevated (Administrator) terminal",
        )
        .with_reason("not_elevated")
        .with_hint(format!(
            "Reopen a terminal as Administrator and re-run `lightsmith support capture start {session_id}`, or record in Wireshark and import with `lightsmith support capture import {session_id} <file.pcapng>`."
        )));
    }

    let filter_device = match filter_override {
        Some(f) if !f.trim().is_empty() => f.trim().to_owned(),
        _ => meta
            .local_instance_id
            .as_deref()
            .and_then(|inst| env.root_hub_for_instance(inst).1)
            .unwrap_or_else(|| r"\\.\USBPcap1".to_owned()),
    };

    Ok(CaptureStartPlan {
        session_id: meta.session_id,
        session_dir: dir.clone(),
        usbpcap_cmd,
        filter_device,
        output_path: dir.join("capture.pcapng"),
        duration_s,
    })
}

/// Execute `USBPcapCMD.exe` in the foreground until `stop` becomes true, `--duration` elapses,
/// or the child exits.
pub fn execute_capture_start(
    store: &SupportStore,
    plan: &CaptureStartPlan,
    stop: Arc<AtomicBool>,
) -> Result<CaptureResult> {
    let mut child: Child = Command::new(&plan.usbpcap_cmd)
        .args(["-d", &plan.filter_device, "-o"])
        .arg(&plan.output_path)
        .arg("-A")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::inherit())
        .spawn()
        .map_err(|e| {
            Error::internal(format!(
                "failed to start '{}' on {}: {e}",
                plan.usbpcap_cmd, plan.filter_device
            ))
        })?;

    let started = Instant::now();
    let limit = plan.duration_s.map(Duration::from_secs);

    loop {
        if let Some(_status) = child
            .try_wait()
            .map_err(|e| Error::internal(format!("failed waiting on USBPcapCMD: {e}")))?
        {
            break;
        }
        let timed_out = limit.is_some_and(|d| started.elapsed() >= d);
        if stop.load(Ordering::Relaxed) || timed_out {
            let _ = child.kill();
            let _ = child.wait();
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }

    if !plan.output_path.is_file() {
        return Err(Error::device_io(
            "USBPcapCMD exited without producing capture.pcapng",
        )
        .with_hint("Verify the root hub filter device (`--device \\\\.\\USBPcapN`) or capture in Wireshark and use `support capture import`."));
    }

    let (format, link_type) = inspect_capture_file(&plan.output_path)?;
    let _ = format;
    let file_size = std::fs::metadata(&plan.output_path)
        .map(|m| m.len())
        .unwrap_or(0);

    let (dir, mut meta) = store.load_session(&plan.session_id)?;
    let link_name = datalink_name(link_type);
    meta.capture = Some(CaptureRecord {
        filename: "capture.pcapng".to_owned(),
        source: "usbpcap".to_owned(),
        imported_at_utc: now_utc_rfc3339(),
        offset_ms: 0,
        file_size,
        link_type: link_name.clone(),
    });
    meta.log_consent(
        "capture_start",
        vec!["elevated".to_owned()],
        format!("recorded {} ({file_size} bytes)", plan.filter_device),
    );
    store.save_session(&dir, &meta)?;

    Ok(CaptureResult {
        session_id: plan.session_id.clone(),
        capture_path: plan.output_path.display().to_string(),
        source: "usbpcap".to_owned(),
        link_type: link_name,
        file_size,
        offset_ms: 0,
    })
}

/// Detected capture container format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureFormat {
    Pcap,
    PcapNg,
}

/// Validate and import a hand-recorded pcap or pcapng capture into a session.
pub fn import_capture(
    store: &SupportStore,
    session_id: &str,
    source_file: &Path,
    offset_ms: i64,
) -> Result<CaptureResult> {
    let (dir, mut meta) = store.load_session(session_id)?;
    if !source_file.is_file() {
        return Err(Error::not_found(format!(
            "capture file '{}' does not exist",
            source_file.display()
        ))
        .with_hint(
            "Pass the path to a `.pcapng` or `.pcap` file recorded with USBPcap / Wireshark.",
        ));
    }

    let (format, link_type) = inspect_capture_file(source_file)?;
    let filename = match format {
        CaptureFormat::PcapNg => "capture.pcapng",
        CaptureFormat::Pcap => "capture.pcap",
    };
    let dest = dir.join(filename);
    // Remove stale capture of the opposite format if re-importing.
    let other = dir.join(if filename == "capture.pcapng" {
        "capture.pcap"
    } else {
        "capture.pcapng"
    });
    if other.exists() {
        let _ = std::fs::remove_file(&other);
    }

    std::fs::copy(source_file, &dest).map_err(|e| {
        Error::internal(format!(
            "failed to copy capture '{}' into session: {e}",
            source_file.display()
        ))
    })?;

    let file_size = std::fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);
    let link_name = datalink_name(link_type);

    meta.capture = Some(CaptureRecord {
        filename: filename.to_owned(),
        source: "import".to_owned(),
        imported_at_utc: now_utc_rfc3339(),
        offset_ms,
        file_size,
        link_type: link_name.clone(),
    });
    store.save_session(&dir, &meta)?;

    Ok(CaptureResult {
        session_id: meta.session_id,
        capture_path: dest.display().to_string(),
        source: "import".to_owned(),
        link_type: link_name,
        file_size,
        offset_ms,
    })
}

/// Returns `true` if `dl` is a USB capture link-layer header type.
pub fn is_usb_datalink(dl: DataLink) -> bool {
    matches!(
        dl,
        DataLink::USBPCAP
            | DataLink::USB_LINUX
            | DataLink::USB_LINUX_MMAPPED
            | DataLink::USB_FREEBSD
            | DataLink::USB_DARWIN
            | DataLink::USB_2_0
            | DataLink::USB_2_0_LOW_SPEED
            | DataLink::USB_2_0_FULL_SPEED
            | DataLink::USB_2_0_HIGH_SPEED
    )
}

/// Stable display label for a USB [`DataLink`].
pub fn datalink_name(dl: DataLink) -> String {
    match dl {
        DataLink::USBPCAP => "usbpcap".to_owned(),
        DataLink::USB_LINUX => "usb_linux".to_owned(),
        DataLink::USB_LINUX_MMAPPED => "usb_linux_mmapped".to_owned(),
        DataLink::USB_FREEBSD => "usb_freebsd".to_owned(),
        DataLink::USB_DARWIN => "usb_darwin".to_owned(),
        other => format!("{other:?}").to_ascii_lowercase(),
    }
}

/// Verify that `path` is a valid `.pcapng` or `.pcap` file carrying a USB link type.
pub fn inspect_capture_file(path: &Path) -> Result<(CaptureFormat, DataLink)> {
    // Try PcapNg first.
    if let Ok(file) = File::open(path)
        && let Ok(mut reader) = PcapNgReader::new(file)
    {
        let mut usb_link: Option<DataLink> = None;
        let mut saw_any_idb = false;
        while let Some(res) = reader.next_block() {
            let (block, _) = res.map_err(|e| {
                Error::invalid_params(format!(
                    "'{}' is not a valid pcapng file: {e}",
                    path.display()
                ))
            })?;
            if let Block::InterfaceDescription(idb) = block {
                saw_any_idb = true;
                if is_usb_datalink(idb.linktype) {
                    usb_link = Some(idb.linktype);
                    break;
                }
            }
        }
        if let Some(dl) = usb_link {
            return Ok((CaptureFormat::PcapNg, dl));
        }
        if saw_any_idb {
            return Err(Error::invalid_params(format!(
                "'{}' is a pcapng file, but contains no USB capture interface (expected USBPcap / USB link type)",
                path.display()
            ))
            .with_hint("Capture from a USBPcap interface in Wireshark rather than a network adapter."));
        }
        return Err(Error::invalid_params(format!(
            "'{}' contains no capture interfaces",
            path.display()
        )));
    }

    // Try classic Pcap next.
    if let Ok(file) = File::open(path)
        && let Ok(reader) = PcapReader::new(file)
    {
        let dl = reader.header().datalink;
        if is_usb_datalink(dl) {
            return Ok((CaptureFormat::Pcap, dl));
        }
        return Err(Error::invalid_params(format!(
            "'{}' has non-USB link type {:?}; expected a USB capture (e.g. USBPcap)",
            path.display(),
            dl
        ))
        .with_hint(
            "Capture from a USBPcap interface in Wireshark rather than a network adapter.",
        ));
    }

    Err(Error::invalid_params(format!(
        "'{}' is not a valid pcap or pcapng capture file",
        path.display()
    ))
    .with_hint("Export the capture from Wireshark or USBPcap in `.pcapng` or `.pcap` format."))
}

/// Render `CaptureCheckResult` in plain text.
pub fn render_capture_check(res: &CaptureCheckResult) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    let _ = writeln!(out, "Capture environment check:");
    let _ = writeln!(
        out,
        "  USBPcap service: {}",
        if res.usbpcap_service_installed {
            "installed"
        } else {
            "not installed"
        }
    );
    let _ = writeln!(
        out,
        "  USBPcapCMD:      {}",
        res.usbpcap_cmd_path.as_deref().unwrap_or("not found")
    );
    let _ = writeln!(
        out,
        "  Wireshark:       {}",
        res.wireshark_path.as_deref().unwrap_or("not found")
    );
    let _ = writeln!(
        out,
        "  tshark:          {}",
        res.tshark_path.as_deref().unwrap_or("not found")
    );
    let _ = writeln!(
        out,
        "  Elevated shell:  {}",
        if res.elevated { "yes" } else { "no" }
    );
    if let Some(ref sid) = res.session_id {
        let _ = writeln!(out, "  Session:         {sid}");
    }
    if let Some(ref hub) = res.root_hub {
        let _ = writeln!(out, "  Root hub:        {hub}");
    }
    if let Some(ref filt) = res.usbpcap_filter {
        let _ = writeln!(out, "  USBPcap filter:  {filt}");
    }
    let _ = writeln!(
        out,
        "  Ready:           {}",
        if res.ready_to_capture { "yes" } else { "no" }
    );
    let _ = writeln!(out, "\nNext step:\n  {}", res.next_step);
    out
}
