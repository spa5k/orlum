// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Level 2 fenced replay planner and executor (`support replay`, design D8).
//!
//! Binding safety invariants enforced in code:
//! - Only host-to-device reports present in this session's `analysis.json`, sent byte-identically
//!   and in original captured order, on the same HID interface and report type.
//! - Only from marks of kind `normal`; segments with kind `firmware`/`save` or flagged
//!   `possible_firmware`/`possible_save` are refused unconditionally.
//! - HID interfaces only (interface class `0x03`); devices exposing a DFU interface
//!   (`0xFE / 0x01`) or matching the built-in bootloader VID/PID blocklist are refused.
//! - Capped at 64 reports per run and at most 1 report per 20 ms; one mark per run.
//! - Requires `--confirm-device <vid4>:<pid4>`, `--accept-risk`, and `--yes` (`consent_required`
//!   otherwise), holds `Global\Orlum.HardwareOwner` while sending, prints a fixed warning
//!   to stderr, and appends the replay to the session's consent log.

#![forbid(unsafe_code)]

use std::time::{Duration, Instant};

use orlum_core::hex;
use orlum_core::{Error, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::analyze::{AnalysisDoc, HidTransferType};
use crate::enumerate::{DeviceEnumerator, find_matching_device};
use crate::marks::MarkKind;
use crate::model::{DeviceEnumerateDoc, DeviceSelection, hex4, parse_hex_bytes, parse_vid_pid};
use crate::session::SupportStore;

/// Maximum number of host-to-device reports allowed in a single replay run.
pub const MAX_REPLAY_REPORTS: usize = 64;

/// Minimum spacing between consecutive replayed reports (at most 50 reports/s, 1 per 20 ms).
pub const MIN_REPLAY_INTERVAL: Duration = Duration::from_millis(20);

/// Fixed warning printed to stderr before sending any replayed bytes.
pub const REPLAY_RISK_WARNING: &str = "WARNING: Replaying captured vendor commands can change device settings. Orlum cannot guarantee how an unsupported device will react.";

/// Built-in bootloader / DFU VID:PID blocklist (exact pairs and ranges).
pub fn is_known_bootloader(vid: u16, pid: u16) -> bool {
    match (vid, pid) {
        (0x0483, 0xDF11) => true,                   // STMicroelectronics STM32 DFU
        (0x03EB, 0x2FF0..=0x2FFF) => true,          // Atmel / Microchip DFU bootloaders
        (0x2E8A, 0x0003) => true,                   // Raspberry Pi RP2040 BOOTSEL
        (0x16C0, 0x0478) => true,                   // PJRC Teensy HalfKay bootloader
        (0x2341, 0x0036 | 0x0037) => true,          // Arduino Leonardo / Micro bootloader
        (0x1B4F, 0x9203 | 0x9205 | 0x9207) => true, // SparkFun bootloader
        (0x04B4, 0x8613 | 0x00F3) => true,          // Cypress FX2/FX3 bootloader
        (0x1915, 0x521F) => true,                   // Nordic Semiconductor USB DFU
        (0x04D8, 0x003C) => true,                   // Microchip HID bootloader
        (0x046D, 0xAAAA | 0xAAAB) => true,          // Logitech firmware bootloader
        (0x093A, 0x0000) => true,                   // Generic invalid / recovery PID
        _ => false,
    }
}

/// One byte-identical host-to-device report scheduled by [`plan_replay`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReplayOp {
    pub interface: i32,
    pub transfer: HidTransferType,
    pub report_id: u8,
    pub bytes: Vec<u8>,
}

/// Validated, ordered replay plan produced by the pure planner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplayPlan {
    pub session_id: String,
    pub vid: u16,
    pub pid: u16,
    pub mark_label: String,
    pub ops: Vec<ReplayOp>,
}

/// Output of `support replay`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReplayResult {
    pub session_id: String,
    pub vid: String,
    pub pid: String,
    pub mark: String,
    pub reports_sent: usize,
    pub warning: String,
}

/// Injectable replay transport (real Windows HID handle or recording fake).
pub trait ReplayTransport {
    fn send_op(&mut self, op: &ReplayOp) -> Result<()>;
}

/// Parameters for executing `support replay`.
#[derive(Debug, Clone)]
pub struct ReplayRequest {
    pub session_id: String,
    pub mark: String,
    pub confirm_device: String,
    pub accept_risk: bool,
    pub yes: bool,
    /// Pace reports at `MIN_REPLAY_INTERVAL` (20 ms). Always true in CLI.
    pub pace: bool,
}

/// Pure function planning a replay from a session's enumeration, analysis, mark label, and
/// `--confirm-device` argument. Performs NO I/O and refuses every unsafe case.
pub fn plan_replay(
    session_id: &str,
    enumerate_doc: &DeviceEnumerateDoc,
    analysis: &AnalysisDoc,
    mark_label: &str,
    confirm_device: &str,
) -> Result<ReplayPlan> {
    let (confirm_vid, confirm_pid) = parse_vid_pid(confirm_device)?;
    let session_vid = u16::from_str_radix(&enumerate_doc.device.vid, 16)
        .map_err(|_| Error::internal("invalid VID in enumerate.json"))?;
    let session_pid = u16::from_str_radix(&enumerate_doc.device.pid, 16)
        .map_err(|_| Error::internal("invalid PID in enumerate.json"))?;

    if confirm_vid != session_vid || confirm_pid != session_pid {
        return Err(Error::invalid_params(format!(
            "`--confirm-device {confirm_device}` does not match session device {session_vid:04x}:{session_pid:04x}"
        ))
        .with_hint(format!(
            "Pass `--confirm-device {session_vid:04x}:{session_pid:04x}` to confirm the target device."
        )));
    }

    // Refuse bootloader VID/PIDs and any device exposing a DFU interface.
    if is_known_bootloader(session_vid, session_pid) {
        return Err(Error::unsupported(format!(
            "refusing to replay to known bootloader/DFU device {session_vid:04x}:{session_pid:04x}"
        )));
    }
    let has_dfu_iface = analysis.dfu_interface_detected
        || enumerate_doc
            .interfaces
            .iter()
            .any(|i| i.class == 0xFE && i.subclass == 0x01);
    if has_dfu_iface {
        return Err(Error::unsupported(
            "refusing to replay to a device exposing a USB DFU / firmware-update interface",
        ));
    }

    let wanted = mark_label.trim();
    if wanted.is_empty() {
        return Err(Error::invalid_params("`--mark` label cannot be empty"));
    }

    let segment = analysis
        .segments
        .iter()
        .find(|s| s.label == wanted)
        .ok_or_else(|| {
            Error::not_found(format!(
                "no mark named '{wanted}' in session '{session_id}' analysis"
            ))
            .with_hint("Check available mark labels in `analysis.json` or `notes.md`.")
        })?;

    // Refuse firmware and save marks unconditionally.
    match segment.kind {
        MarkKind::Firmware => {
            return Err(Error::unsupported(format!(
                "refusing to replay mark '{wanted}': firmware marks can never be replayed"
            )));
        }
        MarkKind::Save => {
            return Err(Error::unsupported(format!(
                "refusing to replay mark '{wanted}': save marks (persistent memory writes) can never be replayed"
            )));
        }
        MarkKind::Normal => {}
    }

    if segment.payloads_omitted || segment.flags.iter().any(|f| f == "possible_firmware") {
        return Err(Error::unsupported(format!(
            "refusing to replay mark '{wanted}': interval is flagged `possible_firmware`"
        )));
    }
    if segment.flags.iter().any(|f| f == "possible_save") {
        return Err(Error::unsupported(format!(
            "refusing to replay mark '{wanted}': interval is flagged `possible_save`"
        )));
    }

    if segment.replay_sequence.is_empty() {
        return Err(Error::invalid_params(format!(
            "mark '{wanted}' contains no host-to-device reports to replay"
        )));
    }
    if segment.replay_sequence.len() > MAX_REPLAY_REPORTS {
        return Err(Error::invalid_params(format!(
            "mark '{wanted}' contains {} host-to-device reports, exceeding the safety cap of {MAX_REPLAY_REPORTS}",
            segment.replay_sequence.len()
        ))
        .with_hint(
            "Record a narrower mark covering a single setting change with at most 64 reports.",
        ));
    }

    let mut ops = Vec::with_capacity(segment.replay_sequence.len());
    for entry in &segment.replay_sequence {
        if !entry.transfer.is_host_to_device() {
            return Err(Error::unsupported(
                "refusing to replay non-host-to-device transfer",
            ));
        }
        let enum_class = enumerate_doc
            .interfaces
            .iter()
            .find(|i| i.number == entry.interface)
            .map_or(entry.interface_class, |i| i.class);
        if entry.interface_class != 3 || enum_class != 3 {
            return Err(Error::unsupported(format!(
                "refusing to replay to non-HID interface {} (class 0x{:02x})",
                entry.interface, enum_class
            )));
        }
        let bytes = parse_hex_bytes(&entry.bytes_hex)?;
        if bytes.is_empty() {
            return Err(Error::invalid_params(
                "cannot replay an empty report payload",
            ));
        }
        ops.push(ReplayOp {
            interface: entry.interface,
            transfer: entry.transfer,
            report_id: entry.report_id,
            bytes,
        });
    }

    Ok(ReplayPlan {
        session_id: session_id.to_owned(),
        vid: session_vid,
        pid: session_pid,
        mark_label: wanted.to_owned(),
        ops,
    })
}

/// Validate consent flags, plan the replay, acquire hardware ownership, execute the plan over
/// `transport`, and log the replay into `session.json`.
pub fn execute_replay_with<F>(
    store: &SupportStore,
    enumerator: &dyn DeviceEnumerator,
    req: &ReplayRequest,
    acquire_owner: impl FnOnce() -> Result<Box<dyn std::any::Any>>,
    open_transport: F,
    mut on_warning: impl FnMut(&str),
) -> Result<ReplayResult>
where
    F: FnOnce(&crate::enumerate::RawEnumeratedDevice) -> Result<Box<dyn ReplayTransport>>,
{
    // 1. Consent flags checked FIRST before touching hardware or mutex.
    if !req.accept_risk || !req.yes {
        return Err(Error::invalid_params(
            "refusing to replay captured reports without both `--accept-risk` and `--yes`",
        )
        .with_reason(orlum_core::reason::CONSENT_REQUIRED)
        .with_hint(
            "Pass `--confirm-device <vid4>:<pid4> --accept-risk --yes` to replay byte-identical \
             host-to-device reports captured under this `normal` mark.",
        ));
    }

    // 2. Load session, enumeration, and analysis.
    let (dir, mut meta) = store.load_session(&req.session_id)?;
    let enumerate_doc = store.load_enumerate(&dir)?;
    let analysis_path = dir.join("analysis.json");
    if !analysis_path.is_file() {
        return Err(
            Error::not_found(format!("session '{}' has no analysis yet", req.session_id))
                .with_hint(format!(
                    "Run `orlum support analyze {}` first.",
                    req.session_id
                )),
        );
    }
    let analysis_raw = std::fs::read_to_string(&analysis_path).map_err(|e| {
        Error::internal(format!("failed to read '{}'", analysis_path.display())).with_source(e)
    })?;
    let analysis: AnalysisDoc = serde_json::from_str(&analysis_raw).map_err(|e| {
        Error::internal(format!("corrupted '{}'", analysis_path.display())).with_source(e)
    })?;

    // 3. Run the pure planner (enforces device match, DFU/bootloader check, mark kind/flags,
    //    HID-only, <= 64 reports).
    let plan = plan_replay(
        &req.session_id,
        &enumerate_doc,
        &analysis,
        &req.mark,
        &req.confirm_device,
    )?;

    // 4. Confirm the device is currently connected.
    let raws = enumerator.scan_raw()?;
    let connected = find_matching_device(
        &raws,
        &DeviceSelection::VidPid {
            vid: plan.vid,
            pid: plan.pid,
        },
    )?;

    // 5. Acquire the hardware-owner mutex (`Global\Orlum.HardwareOwner`).
    let _owner_guard = acquire_owner()?;

    // 6. Emit the fixed warning to stderr before sending anything.
    on_warning(REPLAY_RISK_WARNING);

    // 7. Send each captured report byte-identically, in order, paced >= 20 ms apart.
    let mut transport = open_transport(connected)?;
    let mut last_send: Option<Instant> = None;
    let mut sent = 0usize;
    for op in &plan.ops {
        if req.pace
            && let Some(prev) = last_send
        {
            let elapsed = prev.elapsed();
            if elapsed < MIN_REPLAY_INTERVAL {
                std::thread::sleep(MIN_REPLAY_INTERVAL.saturating_sub(elapsed));
            }
        }
        last_send = Some(Instant::now());
        transport.send_op(op)?;
        sent += 1;
        tracing::debug!(
            vid = %hex4(plan.vid),
            pid = %hex4(plan.pid),
            interface = op.interface,
            report_id = op.report_id,
            bytes = %hex::encode_spaced(&op.bytes),
            "replayed captured HID report"
        );
    }

    // 8. Record in the session's consent log.
    meta.log_consent(
        "replay",
        vec![
            format!("--mark {}", plan.mark_label),
            format!("--confirm-device {:04x}:{:04x}", plan.vid, plan.pid),
            "--accept-risk".to_owned(),
            "--yes".to_owned(),
        ],
        format!(
            "replayed {sent} captured HID report(s) for mark '{}' to {:04x}:{:04x}",
            plan.mark_label, plan.vid, plan.pid
        ),
    );
    store.save_session(&dir, &meta)?;

    Ok(ReplayResult {
        session_id: plan.session_id,
        vid: hex4(plan.vid),
        pid: hex4(plan.pid),
        mark: plan.mark_label,
        reports_sent: sent,
        warning: REPLAY_RISK_WARNING.to_owned(),
    })
}

/// Real OS replay entry point used by the CLI.
pub fn execute_replay(
    store: &SupportStore,
    enumerator: &dyn DeviceEnumerator,
    req: &ReplayRequest,
    on_warning: impl FnMut(&str),
) -> Result<ReplayResult> {
    execute_replay_with(
        store,
        enumerator,
        req,
        acquire_system_owner,
        open_system_replay_transport,
        on_warning,
    )
}

#[cfg_attr(
    not(windows),
    expect(
        clippy::unnecessary_wraps,
        reason = "only the Windows hardware owner lock can fail"
    )
)]
fn acquire_system_owner() -> Result<Box<dyn std::any::Any>> {
    #[cfg(windows)]
    {
        Ok(Box::new(
            crate::ownership_win::HardwareOwnerGuard::acquire()?
        ))
    }
    #[cfg(not(windows))]
    {
        Ok(Box::new(()))
    }
}

#[cfg_attr(
    windows,
    expect(
        clippy::unnecessary_wraps,
        reason = "replay is unsupported on other OSes, where this returns an error"
    )
)]
fn open_system_replay_transport(
    target: &crate::enumerate::RawEnumeratedDevice,
) -> Result<Box<dyn ReplayTransport>> {
    #[cfg(windows)]
    {
        Ok(Box::new(crate::replay_win::WindowsReplayTransport::new(
            target.clone(),
        )))
    }
    #[cfg(not(windows))]
    {
        let _ = target;
        Err(Error::unsupported(
            "HID command replay is only supported on Windows",
        ))
    }
}
