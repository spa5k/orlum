// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Deterministic capture analyzer: transfer classification, mark segmentation, deduplication,
//! cross-label byte diffs, candidate annotations, and firmware/save flagging (design D6).
//!
//! Safety invariant: payload bytes of segments with kind `firmware` or flagged
//! `possible_firmware` are NEVER written to `analysis.json` or `notes.md`.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

use orlum_core::hex;
use orlum_core::{Error, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::marks::{MarkEntry, MarkKind, read_marks};
use crate::model::{
    DeviceEnumerateDoc, ToolMeta, is_standard_input_collection, is_vendor_usage_page,
};
use crate::session::SupportStore;
use crate::usbpcap::{
    EndpointMeta, TargetCaptureView, UsbPcapPacket, UsbSetupPacket, UsbTransferKind,
    load_target_packets,
};

/// Schema identifier for `analysis.json`.
pub const ANALYSIS_SCHEMA: &str = "orlum.support.analysis.v1";

/// HID report transfer type recorded in analysis and used by replay / golden export.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum HidTransferType {
    ControlSetFeature,
    ControlSetOutput,
    ControlGetFeatureReply,
    ControlGetInputReply,
    InterruptOut,
    InterruptIn,
}

impl HidTransferType {
    pub const fn is_host_to_device(self) -> bool {
        matches!(
            self,
            Self::ControlSetFeature | Self::ControlSetOutput | Self::InterruptOut
        )
    }

    pub const fn is_feature(self) -> bool {
        matches!(self, Self::ControlSetFeature | Self::ControlGetFeatureReply)
    }
}

/// One exact host-to-device report in original chronological order (used by replay and golden export).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReplayReportEntry {
    pub interface: i32,
    pub interface_class: u8,
    pub transfer: HidTransferType,
    pub report_id: u8,
    pub bytes_hex: String,
}

/// Deduplicated report summary within a segment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AggregatedReport {
    pub interface: i32,
    pub transfer: HidTransferType,
    pub report_id: u8,
    pub byte_len: usize,
    pub count: usize,
    pub bytes_hex: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub echo_of_prev: bool,
}

fn is_false(b: &bool) -> bool {
    !*b
}

/// Analysis summary of one mark interval (or `"startup"` before the first mark).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SegmentAnalysis {
    pub index: usize,
    pub label: String,
    pub kind: MarkKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_utc: Option<String>,
    pub total_host_reports: usize,
    pub total_vendor_replies: usize,
    #[serde(default)]
    pub flags: Vec<String>,
    pub payloads_omitted: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub omitted_total_bytes: Option<usize>,
    #[serde(default)]
    pub host_to_device: Vec<AggregatedReport>,
    #[serde(default)]
    pub vendor_replies: Vec<AggregatedReport>,
    /// Exact ordered host-to-device sequence for byte-identical replay (empty if `payloads_omitted`).
    #[serde(default)]
    pub replay_sequence: Vec<ReplayReportEntry>,
}

/// One byte position differing across a group of candidate-compared labels.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DifferingByte {
    pub offset: usize,
    pub values_by_label: BTreeMap<String, String>,
}

/// Candidate byte-level diff between equal-length reports across related labels.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CandidateDiff {
    pub group: String,
    pub labels: Vec<String>,
    pub interface: i32,
    pub transfer: HidTransferType,
    pub report_id: u8,
    pub byte_len: usize,
    pub constant_header_len: usize,
    pub constant_header_hex: String,
    pub differing_bytes: Vec<DifferingByte>,
    pub candidate_notes: Vec<String>,
}

/// Full deterministic `analysis.json` document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AnalysisDoc {
    pub tool: ToolMeta,
    pub schema: String,
    pub session_id: String,
    pub vid: String,
    pub pid: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_bus: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_device_address: Option<u16>,
    pub dfu_interface_detected: bool,
    pub offset_ms: i64,
    pub total_capture_packets: usize,
    pub target_packets: usize,
    pub dropped_other_device_packets: usize,
    #[serde(default)]
    pub warnings: Vec<String>,
    pub segments: Vec<SegmentAnalysis>,
    pub candidate_diffs: Vec<CandidateDiff>,
}

/// CLI / MCP output of `support analyze`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AnalyzeResult {
    pub session_id: String,
    pub analysis_path: String,
    pub notes_path: String,
    pub target_packets: usize,
    pub dropped_other_device_packets: usize,
    pub segments_count: usize,
    pub candidate_diffs_count: usize,
    pub warnings: Vec<String>,
    pub analysis: AnalysisDoc,
}

#[derive(Debug, Clone)]
struct ClassifiedEvent {
    timestamp_ns: i128,
    interface: i32,
    interface_class: u8,
    transfer: HidTransferType,
    report_id: u8,
    bytes: Vec<u8>,
    is_vendor_collection: bool,
    is_dfu_request: bool,
}

/// Run the full capture analyzer on `session_id`, writing `analysis.json` and `notes.md`.
pub fn analyze_session(
    store: &SupportStore,
    session_id: &str,
    offset_ms_override: Option<i64>,
) -> Result<AnalyzeResult> {
    let (dir, meta) = store.load_session(session_id)?;
    let enumerate_doc = store.load_enumerate(&dir)?;

    let capture_path = resolve_capture_path(&dir, meta.capture.as_ref()).ok_or_else(|| {
        Error::not_found(format!("session '{session_id}' has no capture file yet")).with_hint(
            format!(
                "Capture traffic with `orlum support capture start {session_id}` or import one with `orlum support capture import {session_id} <file.pcapng>`."
            ),
        )
    })?;

    let offset_ms =
        offset_ms_override.unwrap_or_else(|| meta.capture.as_ref().map_or(0, |c| c.offset_ms));
    let marks = read_marks(&dir)?;
    let vid = u16::from_str_radix(&meta.device.vid, 16)
        .map_err(|_| Error::internal("invalid VID in session.json"))?;
    let pid = u16::from_str_radix(&meta.device.pid, 16)
        .map_err(|_| Error::internal("invalid PID in session.json"))?;

    let view = load_target_packets(&capture_path, vid, pid, &enumerate_doc, false)?;
    let analysis = build_analysis(&meta.session_id, &enumerate_doc, &marks, offset_ms, &view);
    let notes_md = render_notes_markdown(&analysis, &enumerate_doc);

    let analysis_path = dir.join("analysis.json");
    let notes_path = dir.join("notes.md");

    let analysis_json = format!(
        "{}\n",
        serde_json::to_string_pretty(&analysis)
            .map_err(|e| Error::internal(format!("failed to serialize analysis.json: {e}")))?
    );
    std::fs::write(&analysis_path, analysis_json.as_bytes()).map_err(|e| {
        Error::internal(format!(
            "failed to write '{}': {e}",
            analysis_path.display()
        ))
    })?;
    std::fs::write(&notes_path, notes_md.as_bytes())
        .map_err(|e| Error::internal(format!("failed to write '{}': {e}", notes_path.display())))?;

    Ok(AnalyzeResult {
        session_id: meta.session_id,
        analysis_path: analysis_path.display().to_string(),
        notes_path: notes_path.display().to_string(),
        target_packets: analysis.target_packets,
        dropped_other_device_packets: analysis.dropped_other_device_packets,
        segments_count: analysis.segments.len(),
        candidate_diffs_count: analysis.candidate_diffs.len(),
        warnings: analysis.warnings.clone(),
        analysis,
    })
}

/// Locate the raw capture file inside a session directory.
pub fn resolve_capture_path(
    session_dir: &Path,
    rec: Option<&crate::session::CaptureRecord>,
) -> Option<std::path::PathBuf> {
    if let Some(c) = rec {
        let p = session_dir.join(&c.filename);
        if p.is_file() {
            return Some(p);
        }
    }
    for name in ["capture.pcapng", "capture.pcap"] {
        let p = session_dir.join(name);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

/// Pure deterministic analyzer from an already-loaded [`TargetCaptureView`], `marks`, and
/// `enumerate_doc`.
pub fn build_analysis(
    session_id: &str,
    enumerate_doc: &DeviceEnumerateDoc,
    marks: &[MarkEntry],
    offset_ms: i64,
    view: &TargetCaptureView,
) -> AnalysisDoc {
    let mut warnings = view.warnings.clone();
    let events = classify_events(&view.packets, &view.endpoint_map, enumerate_doc);

    // Determine packet time span and segment boundaries.
    let offset_ns = i128::from(offset_ms) * 1_000_000;
    let shifted_marks: Vec<(i128, &MarkEntry)> = marks
        .iter()
        .map(|m| (m.t_unix_ns.saturating_add(offset_ns), m))
        .collect();

    let (min_ts, max_ts) = if view.packets.is_empty() {
        (None, None)
    } else {
        let lo = view.packets.iter().map(|p| p.timestamp_ns).min();
        let hi = view.packets.iter().map(|p| p.timestamp_ns).max();
        (lo, hi)
    };

    let marks_in_span = match (min_ts, max_ts) {
        (Some(lo), Some(hi)) => shifted_marks.iter().any(|(t, _)| *t >= lo && *t <= hi),
        _ => false,
    };

    if !marks.is_empty() && min_ts.is_some() && !marks_in_span {
        warnings.push(
            "None of the session's marks fall within the capture's time span; all traffic was placed in 'startup'. Re-run with `--offset-ms <ms>` if the capture clock differs from system UTC."
                .to_owned(),
        );
    }

    // Partition events into segments: 0 = startup, 1..=N = marks (unless marks are outside span).
    let use_marks = !shifted_marks.is_empty() && marks_in_span;
    let segment_count = if use_marks {
        1 + shifted_marks.len()
    } else {
        1
    };
    let mut buckets: Vec<Vec<&ClassifiedEvent>> = vec![Vec::new(); segment_count];
    for ev in &events {
        let idx = if use_marks {
            let mut chosen = 0usize;
            for (i, (mt, _)) in shifted_marks.iter().enumerate() {
                if ev.timestamp_ns >= *mt {
                    chosen = i + 1;
                } else {
                    break;
                }
            }
            chosen
        } else {
            0
        };
        buckets[idx].push(ev);
    }

    // Collect command signatures seen exclusively under `save` marks so we can flag `possible_save`.
    let mut save_only_sigs: BTreeSet<(HidTransferType, u8, Vec<u8>)> = BTreeSet::new();
    let mut normal_sigs: BTreeSet<(HidTransferType, u8, Vec<u8>)> = BTreeSet::new();
    if use_marks {
        for (idx, bucket) in buckets.iter().enumerate() {
            let kind = if idx == 0 {
                MarkKind::Normal
            } else {
                shifted_marks[idx - 1].1.kind
            };
            for ev in bucket {
                if !ev.transfer.is_host_to_device() || ev.is_dfu_request {
                    continue;
                }
                let sig = report_signature(ev);
                match kind {
                    MarkKind::Save => {
                        save_only_sigs.insert(sig);
                    }
                    MarkKind::Normal => {
                        normal_sigs.insert(sig);
                    }
                    MarkKind::Firmware => {}
                }
            }
        }
    }
    // Signatures seen under `save` and NOT under `normal` remain in `save_only_sigs`.
    for s in &normal_sigs {
        save_only_sigs.remove(s);
    }

    // Build per-segment summaries.
    let mut segments = Vec::with_capacity(segment_count);
    for (idx, bucket) in buckets.iter().enumerate() {
        let (label, kind, start_utc) = if idx == 0 {
            ("startup".to_owned(), MarkKind::Normal, None)
        } else {
            let m = shifted_marks[idx - 1].1;
            (m.label.clone(), m.kind, Some(m.t_utc.clone()))
        };
        segments.push(build_segment(
            idx,
            label,
            kind,
            start_utc,
            bucket,
            &save_only_sigs,
        ));
    }

    let candidate_diffs = compute_candidate_diffs(&segments);

    AnalysisDoc {
        tool: ToolMeta::current(),
        schema: ANALYSIS_SCHEMA.to_owned(),
        session_id: session_id.to_owned(),
        vid: enumerate_doc.device.vid.clone(),
        pid: enumerate_doc.device.pid.clone(),
        target_bus: view.target_addr.map(|(b, _)| b),
        target_device_address: view.target_addr.map(|(_, d)| d),
        dfu_interface_detected: view.dfu_interface_detected,
        offset_ms,
        total_capture_packets: view.total_packets,
        target_packets: view.packets.len(),
        dropped_other_device_packets: view.other_device_packets,
        warnings,
        segments,
        candidate_diffs,
    }
}

/// Identify timestamp ranges `[start_ns, end_ns)` of firmware / possible_firmware segments so
/// [`crate::pcap_filter`] can drop those packets from `capture.filtered.pcapng`.
pub fn firmware_time_ranges(
    enumerate_doc: &DeviceEnumerateDoc,
    marks: &[MarkEntry],
    offset_ms: i64,
    view: &TargetCaptureView,
) -> Vec<(i128, i128)> {
    let analysis = build_analysis("filter", enumerate_doc, marks, offset_ms, view);
    let offset_ns = i128::from(offset_ms) * 1_000_000;
    let shifted: Vec<i128> = marks
        .iter()
        .map(|m| m.t_unix_ns.saturating_add(offset_ns))
        .collect();

    let mut ranges = Vec::new();
    for seg in &analysis.segments {
        let is_fw =
            seg.kind == MarkKind::Firmware || seg.flags.iter().any(|f| f == "possible_firmware");
        if !is_fw {
            continue;
        }
        if seg.index == 0 {
            let end = shifted.first().copied().unwrap_or(i128::MAX);
            ranges.push((i128::MIN, end));
        } else {
            let mark_i = seg.index - 1;
            if let Some(&start) = shifted.get(mark_i) {
                let end = shifted.get(mark_i + 1).copied().unwrap_or(i128::MAX);
                ranges.push((start, end));
            }
        }
    }
    ranges
}

fn report_signature(ev: &ClassifiedEvent) -> (HidTransferType, u8, Vec<u8>) {
    let prefix_len = ev.bytes.len().min(4);
    (ev.transfer, ev.report_id, ev.bytes[..prefix_len].to_vec())
}

fn classify_events(
    packets: &[UsbPcapPacket],
    endpoint_map: &BTreeMap<u8, EndpointMeta>,
    enumerate_doc: &DeviceEnumerateDoc,
) -> Vec<ClassifiedEvent> {
    let mut events = Vec::new();
    // Track pending Control GET_REPORT requests by `irp_id`: (interface, class, report_type, report_id).
    let mut pending_get: HashMap<u64, (i32, u8, u8, u8)> = HashMap::new();

    for pkt in packets {
        match pkt.transfer {
            UsbTransferKind::Control => {
                if !pkt.from_device && pkt.control_stage == Some(0) {
                    let Some(setup) = UsbSetupPacket::parse(&pkt.payload) else {
                        continue;
                    };
                    let iface_num = i32::from(setup.w_index & 0x00FF);
                    let iface_class = interface_class_for(iface_num, endpoint_map, enumerate_doc);

                    // DFU class request on DFU interface (class 0xFE, subclass 0x01)
                    if is_dfu_interface(iface_num, endpoint_map, enumerate_doc)
                        && (setup.bm_request_type & 0x60) == 0x20
                    {
                        events.push(ClassifiedEvent {
                            timestamp_ns: pkt.timestamp_ns,
                            interface: iface_num,
                            interface_class: iface_class,
                            transfer: HidTransferType::ControlSetFeature,
                            report_id: 0,
                            bytes: pkt.payload[8..].to_vec(),
                            is_vendor_collection: false,
                            is_dfu_request: true,
                        });
                        continue;
                    }

                    // HID Class SET_REPORT: bmRequestType=0x21, bRequest=0x09
                    if setup.bm_request_type == 0x21 && setup.b_request == 0x09 {
                        let report_type = (setup.w_value >> 8) as u8;
                        let report_id = (setup.w_value & 0xFF) as u8;
                        let transfer = match report_type {
                            3 => HidTransferType::ControlSetFeature,
                            _ => HidTransferType::ControlSetOutput,
                        };
                        let data = pkt.payload[8..].to_vec();
                        if !data.is_empty() {
                            events.push(ClassifiedEvent {
                                timestamp_ns: pkt.timestamp_ns,
                                interface: iface_num,
                                interface_class: iface_class,
                                transfer,
                                report_id,
                                bytes: data,
                                is_vendor_collection: interface_has_vendor_collection(
                                    iface_num,
                                    enumerate_doc,
                                ),
                                is_dfu_request: false,
                            });
                        }
                    } else if setup.bm_request_type == 0xA1 && setup.b_request == 0x01 {
                        // HID Class GET_REPORT: bmRequestType=0xA1, bRequest=0x01
                        let report_type = (setup.w_value >> 8) as u8;
                        let report_id = (setup.w_value & 0xFF) as u8;
                        pending_get
                            .insert(pkt.irp_id, (iface_num, iface_class, report_type, report_id));
                    }
                } else if pkt.from_device
                    && let Some((iface_num, iface_class, report_type, report_id)) =
                        pending_get.remove(&pkt.irp_id)
                {
                    if pkt.payload.is_empty() {
                        continue;
                    }
                    let transfer = match report_type {
                        3 => HidTransferType::ControlGetFeatureReply,
                        _ => HidTransferType::ControlGetInputReply,
                    };
                    let is_vendor = interface_has_vendor_collection(iface_num, enumerate_doc);
                    events.push(ClassifiedEvent {
                        timestamp_ns: pkt.timestamp_ns,
                        interface: iface_num,
                        interface_class: iface_class,
                        transfer,
                        report_id,
                        bytes: pkt.payload.clone(),
                        is_vendor_collection: is_vendor,
                        is_dfu_request: false,
                    });
                }
            }
            UsbTransferKind::Interrupt => {
                if pkt.payload.is_empty() {
                    continue;
                }
                let ep_meta = endpoint_map.get(&pkt.endpoint).copied();
                let iface_num = ep_meta.map_or_else(
                    || infer_interface_for_endpoint(pkt.endpoint, enumerate_doc),
                    |m| m.interface_number,
                );
                let iface_class = ep_meta.map_or_else(
                    || interface_class_for(iface_num, endpoint_map, enumerate_doc),
                    |m| m.class,
                );
                let is_in = (pkt.endpoint & 0x80) != 0;

                // Host -> Device interrupt OUT (`!from_device && !is_in`)
                if !pkt.from_device && !is_in {
                    let report_id = infer_report_id(iface_num, &pkt.payload, true, enumerate_doc);
                    events.push(ClassifiedEvent {
                        timestamp_ns: pkt.timestamp_ns,
                        interface: iface_num,
                        interface_class: iface_class,
                        transfer: HidTransferType::InterruptOut,
                        report_id,
                        bytes: pkt.payload.clone(),
                        is_vendor_collection: interface_has_vendor_collection(
                            iface_num,
                            enumerate_doc,
                        ),
                        is_dfu_request: false,
                    });
                } else if pkt.from_device && is_in {
                    // Device -> Host interrupt IN: keep ONLY for vendor collections (never standard
                    // keyboard/mouse/consumer input!).
                    let report_id = infer_report_id(iface_num, &pkt.payload, false, enumerate_doc);
                    let is_vendor = is_vendor_input_report(iface_num, report_id, enumerate_doc);
                    if is_vendor {
                        events.push(ClassifiedEvent {
                            timestamp_ns: pkt.timestamp_ns,
                            interface: iface_num,
                            interface_class: iface_class,
                            transfer: HidTransferType::InterruptIn,
                            report_id,
                            bytes: pkt.payload.clone(),
                            is_vendor_collection: true,
                            is_dfu_request: false,
                        });
                    }
                }
            }
            _ => {}
        }
    }

    events
}

fn interface_class_for(
    iface_num: i32,
    endpoint_map: &BTreeMap<u8, EndpointMeta>,
    doc: &DeviceEnumerateDoc,
) -> u8 {
    if let Some(m) = endpoint_map
        .values()
        .find(|m| m.interface_number == iface_num)
    {
        return m.class;
    }
    doc.interfaces
        .iter()
        .find(|i| i.number == iface_num)
        .map_or(3, |i| i.class)
}

fn is_dfu_interface(
    iface_num: i32,
    endpoint_map: &BTreeMap<u8, EndpointMeta>,
    doc: &DeviceEnumerateDoc,
) -> bool {
    if endpoint_map
        .values()
        .any(|m| m.interface_number == iface_num && m.class == 0xFE && m.subclass == 0x01)
    {
        return true;
    }
    doc.interfaces
        .iter()
        .any(|i| i.number == iface_num && i.class == 0xFE && i.subclass == 0x01)
}

/// Fallback endpoint -> interface heuristic when no Configuration Descriptor was captured.
pub fn infer_interface_for_endpoint(endpoint: u8, doc: &DeviceEnumerateDoc) -> i32 {
    let ep_num = i32::from(endpoint & 0x0F);
    // Common USB HID convention: EP n maps to interface n - 1.
    if ep_num > 0 && doc.interfaces.iter().any(|i| i.number == ep_num - 1) {
        return ep_num - 1;
    }
    if let Some(v) = doc
        .interfaces
        .iter()
        .find(|i| i.collections.iter().any(|c| c.vendor_defined))
    {
        return v.number;
    }
    doc.interfaces.first().map_or(0, |i| i.number)
}

fn infer_report_id(iface_num: i32, payload: &[u8], is_out: bool, doc: &DeviceEnumerateDoc) -> u8 {
    let Some(iface) = doc.interfaces.iter().find(|i| i.number == iface_num) else {
        return payload.first().copied().unwrap_or(0);
    };
    let mut has_nonzero = false;
    for col in &iface.collections {
        let list = if is_out {
            &col.reports.output
        } else {
            &col.reports.input
        };
        for r in list {
            if r.id != 0 {
                has_nonzero = true;
                if payload.first() == Some(&r.id) {
                    return r.id;
                }
            }
        }
    }
    if has_nonzero {
        payload.first().copied().unwrap_or(0)
    } else {
        0
    }
}

fn interface_has_vendor_collection(iface_num: i32, doc: &DeviceEnumerateDoc) -> bool {
    doc.interfaces
        .iter()
        .find(|i| i.number == iface_num)
        .is_some_and(|i| {
            i.collections.iter().any(|c| {
                c.vendor_defined
                    || u16::from_str_radix(&c.usage_page, 16).is_ok_and(is_vendor_usage_page)
            })
        })
}

/// Returns `true` ONLY when an input report on `iface_num` with `report_id` belongs to a
/// vendor-defined collection (and NOT to a standard keyboard/keypad/mouse/consumer collection).
pub fn is_vendor_input_report(iface_num: i32, report_id: u8, doc: &DeviceEnumerateDoc) -> bool {
    let Some(iface) = doc.interfaces.iter().find(|i| i.number == iface_num) else {
        return false;
    };
    // First try exact report_id match across collections on this interface.
    let mut matched_any = false;
    for col in &iface.collections {
        if col.reports.input.iter().any(|r| r.id == report_id) {
            matched_any = true;
            let page = u16::from_str_radix(&col.usage_page, 16).unwrap_or(0);
            let usage = u16::from_str_radix(&col.usage, 16).unwrap_or(0);
            if is_standard_input_collection(page, usage) {
                return false;
            }
            if col.vendor_defined || is_vendor_usage_page(page) {
                return true;
            }
        }
    }
    if matched_any {
        return false;
    }
    // If report_id wasn't matched directly, allow ONLY if the interface has vendor collections
    // and ZERO standard input collections.
    let has_std = iface.collections.iter().any(|c| {
        let page = u16::from_str_radix(&c.usage_page, 16).unwrap_or(0);
        let usage = u16::from_str_radix(&c.usage, 16).unwrap_or(0);
        is_standard_input_collection(page, usage)
    });
    !has_std && interface_has_vendor_collection(iface_num, doc)
}

fn build_segment(
    index: usize,
    label: String,
    kind: MarkKind,
    start_utc: Option<String>,
    bucket: &[&ClassifiedEvent],
    save_only_sigs: &BTreeSet<(HidTransferType, u8, Vec<u8>)>,
) -> SegmentAnalysis {
    let mut flags: BTreeSet<String> = BTreeSet::new();

    // Detect firmware-like transfers: explicit kind, DFU class requests, or sustained bulk/large
    // unique sequential transfers (>= 16 reports >= 64 B, >= 4096 B total, > 80% distinct).
    let mut host_events: Vec<&ClassifiedEvent> = Vec::new();
    let mut vendor_replies_raw: Vec<&ClassifiedEvent> = Vec::new();
    let mut has_dfu = false;
    for &ev in bucket {
        if ev.is_dfu_request {
            has_dfu = true;
            continue;
        }
        if ev.transfer.is_host_to_device() {
            host_events.push(ev);
        } else if ev.is_vendor_collection {
            vendor_replies_raw.push(ev);
        }
    }

    let large_host: Vec<&ClassifiedEvent> = host_events
        .iter()
        .copied()
        .filter(|e| e.bytes.len() >= 64)
        .collect();
    let large_total_bytes: usize = large_host.iter().map(|e| e.bytes.len()).sum();
    let unique_large: BTreeSet<&[u8]> = large_host.iter().map(|e| e.bytes.as_slice()).collect();
    let firmware_heuristic = large_host.len() >= 16
        && large_total_bytes >= 4096
        && unique_large.len() * 10 > large_host.len() * 8;

    let possible_firmware = kind == MarkKind::Firmware || has_dfu || firmware_heuristic;
    if possible_firmware {
        flags.insert("possible_firmware".to_owned());
    }

    let possible_save = kind == MarkKind::Save
        || host_events
            .iter()
            .any(|ev| save_only_sigs.contains(&report_signature(ev)));
    if possible_save {
        flags.insert("possible_save".to_owned());
    }

    // SAFETY: NEVER write payload bytes for firmware / possible_firmware segments!
    if possible_firmware {
        let total_bytes: usize = bucket.iter().map(|e| e.bytes.len()).sum();
        return SegmentAnalysis {
            index,
            label,
            kind,
            start_utc,
            total_host_reports: host_events.len(),
            total_vendor_replies: vendor_replies_raw.len(),
            flags: flags.into_iter().collect(),
            payloads_omitted: true,
            omitted_total_bytes: Some(total_bytes),
            host_to_device: Vec::new(),
            vendor_replies: Vec::new(),
            replay_sequence: Vec::new(),
        };
    }

    let replay_sequence: Vec<ReplayReportEntry> = host_events
        .iter()
        .map(|e| ReplayReportEntry {
            interface: e.interface,
            interface_class: e.interface_class,
            transfer: e.transfer,
            report_id: e.report_id,
            bytes_hex: hex::encode_spaced(&e.bytes),
        })
        .collect();

    let host_to_device = aggregate_reports(&host_events, None);
    let last_host_bytes: Vec<&[u8]> = host_events.iter().map(|e| e.bytes.as_slice()).collect();
    let vendor_replies = aggregate_reports(&vendor_replies_raw, Some(&last_host_bytes));

    SegmentAnalysis {
        index,
        label,
        kind,
        start_utc,
        total_host_reports: host_events.len(),
        total_vendor_replies: vendor_replies_raw.len(),
        flags: flags.into_iter().collect(),
        payloads_omitted: false,
        omitted_total_bytes: None,
        host_to_device,
        vendor_replies,
        replay_sequence,
    }
}

fn aggregate_reports(
    events: &[&ClassifiedEvent],
    host_sent_for_echo: Option<&[&[u8]]>,
) -> Vec<AggregatedReport> {
    let mut order: Vec<(i32, HidTransferType, u8, Vec<u8>)> = Vec::new();
    let mut counts: BTreeMap<(i32, HidTransferType, u8, Vec<u8>), usize> = BTreeMap::new();
    for ev in events {
        let key = (ev.interface, ev.transfer, ev.report_id, ev.bytes.clone());
        let entry = counts.entry(key.clone()).or_insert(0);
        if *entry == 0 {
            order.push(key);
        }
        *entry += 1;
    }

    order
        .into_iter()
        .map(|key| {
            let count = counts[&key];
            let (interface, transfer, report_id, bytes) = key;
            let echo_of_prev = host_sent_for_echo.is_some_and(|sent| {
                sent.iter().any(|s| {
                    s.len() == bytes.len()
                        && (s == &bytes.as_slice() || shared_prefix_len(s, &bytes) >= 4)
                })
            });
            AggregatedReport {
                interface,
                transfer,
                report_id,
                byte_len: bytes.len(),
                count,
                bytes_hex: hex::encode_spaced(&bytes),
                echo_of_prev,
            }
        })
        .collect()
}

fn shared_prefix_len(a: &[u8], b: &[u8]) -> usize {
    a.iter().zip(b.iter()).take_while(|(x, y)| x == y).count()
}

/// Group related `normal` segments (sharing a common leading prefix word such as `"DPI 800"` and
/// `"DPI 1600"`) and compute candidate byte-level diffs across equal-length reports with the same
/// `(interface, transfer, report_id)`.
fn compute_candidate_diffs(segments: &[SegmentAnalysis]) -> Vec<CandidateDiff> {
    let mut groups: BTreeMap<String, Vec<&SegmentAnalysis>> = BTreeMap::new();
    for seg in segments {
        if seg.index == 0
            || seg.kind != MarkKind::Normal
            || seg.payloads_omitted
            || seg.host_to_device.is_empty()
        {
            continue;
        }
        let key = label_group_key(&seg.label);
        groups.entry(key).or_default().push(seg);
    }

    let mut diffs = Vec::new();
    for (group_name, members) in groups {
        if members.len() < 2 {
            continue;
        }
        type ShapeKey = (i32, HidTransferType, u8, usize);
        type LabeledSample = (String, Vec<u8>);
        // Index representative reports per (interface, transfer, report_id, byte_len) across labels.
        let mut by_shape: BTreeMap<ShapeKey, Vec<LabeledSample>> = BTreeMap::new();
        for seg in &members {
            for r in &seg.host_to_device {
                let Ok(bytes) = crate::model::parse_hex_bytes(&r.bytes_hex) else {
                    continue;
                };
                let entry = by_shape
                    .entry((r.interface, r.transfer, r.report_id, r.byte_len))
                    .or_default();
                if !entry.iter().any(|(l, _)| l == &seg.label) {
                    entry.push((seg.label.clone(), bytes));
                }
            }
        }

        for ((interface, transfer, report_id, byte_len), samples) in by_shape {
            if samples.len() < 2 || byte_len == 0 {
                continue;
            }
            let first = &samples[0].1;
            let mut constant_header_len = 0usize;
            while constant_header_len < byte_len
                && samples
                    .iter()
                    .all(|(_, b)| b[constant_header_len] == first[constant_header_len])
            {
                constant_header_len += 1;
            }

            let mut differing_bytes = Vec::new();
            for offset in 0..byte_len {
                if samples.iter().any(|(_, b)| b[offset] != first[offset]) {
                    let mut values_by_label = BTreeMap::new();
                    for (label, b) in &samples {
                        values_by_label.insert(label.clone(), format!("{:02x}", b[offset]));
                    }
                    differing_bytes.push(DifferingByte {
                        offset,
                        values_by_label,
                    });
                }
            }
            if differing_bytes.is_empty() {
                continue;
            }

            let mut notes = Vec::new();
            if constant_header_len > 0 {
                notes.push(format!(
                    "candidate constant header: bytes 0..{} ({})",
                    constant_header_len,
                    hex::encode_spaced(&first[..constant_header_len])
                ));
            }

            let mut checksum_offsets = BTreeSet::new();
            if differing_bytes.len() >= 2
                && let Some(last_diff) = differing_bytes.last()
                && (last_diff.offset == byte_len - 1 || last_diff.offset == byte_len - 2)
            {
                let check_kind = check_trailing_checksum(&samples, last_diff.offset);
                checksum_offsets.insert(last_diff.offset);
                notes.push(format!(
                    "candidate checksum-like byte at offset {} ({check_kind})",
                    last_diff.offset
                ));
            }

            let mut counter_offsets = BTreeSet::new();
            for d in &differing_bytes {
                if is_monotonic_counter(&samples, d.offset) {
                    counter_offsets.insert(d.offset);
                    notes.push(format!(
                        "candidate sequence counter at offset {} (increments by +1)",
                        d.offset
                    ));
                }
            }

            let value_offsets: Vec<String> = differing_bytes
                .iter()
                .filter(|d| {
                    !checksum_offsets.contains(&d.offset) && !counter_offsets.contains(&d.offset)
                })
                .map(|d| format!("{}", d.offset))
                .collect();
            if !value_offsets.is_empty() {
                notes.push(format!(
                    "candidate '{group_name}' value byte(s) at offset(s): {}",
                    value_offsets.join(", ")
                ));
            }

            let any_echo = members
                .iter()
                .any(|s| s.vendor_replies.iter().any(|r| r.echo_of_prev));
            if any_echo {
                notes.push(
                    "candidate echo reply observed on vendor collection after host-to-device write"
                        .to_owned(),
                );
            }

            let constant_header_hex = hex::encode_spaced(&first[..constant_header_len]);
            let labels: Vec<String> = samples.into_iter().map(|(l, _)| l).collect();
            diffs.push(CandidateDiff {
                group: group_name.clone(),
                labels,
                interface,
                transfer,
                report_id,
                byte_len,
                constant_header_len,
                constant_header_hex,
                differing_bytes,
                candidate_notes: notes,
            });
        }
    }

    diffs
}

fn label_group_key(label: &str) -> String {
    let words: Vec<&str> = label.split_whitespace().collect();
    if words.len() >= 2 {
        words[..words.len() - 1].join(" ").to_ascii_lowercase()
    } else {
        label.trim().to_ascii_lowercase()
    }
}

fn check_trailing_checksum(samples: &[(String, Vec<u8>)], offset: usize) -> &'static str {
    let sum_match = samples.iter().all(|(_, b)| {
        let sum: u8 = b[..offset].iter().fold(0u8, |acc, &x| acc.wrapping_add(x));
        b[offset] == sum || b[offset] == sum.wrapping_neg()
    });
    if sum_match {
        return "matches 8-bit sum / two's-complement checksum";
    }
    let xor_match = samples.iter().all(|(_, b)| {
        let x: u8 = b[..offset].iter().fold(0u8, |acc, &v| acc ^ v);
        b[offset] == x
    });
    if xor_match {
        return "matches 8-bit XOR checksum";
    }
    "changes alongside payload bytes — may be a checksum or CRC"
}

fn is_monotonic_counter(samples: &[(String, Vec<u8>)], offset: usize) -> bool {
    if samples.len() < 3 {
        return false;
    }
    samples
        .windows(2)
        .all(|w| w[0].1[offset].wrapping_add(1) == w[1].1[offset])
}

/// Render human-readable, deterministic `notes.md` separating observed bytes from candidate notes.
pub fn render_notes_markdown(analysis: &AnalysisDoc, doc: &DeviceEnumerateDoc) -> String {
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
        "# Protocol Notes (Candidate): {title} ({}:{})\n",
        doc.device.vid, doc.device.pid
    );
    let _ = writeln!(
        out,
        "> **Note:** Interpretations below are **candidates** derived automatically by observing vendor-app USB traffic. Maintainers verify every field against golden captures and hardware tests before writing a driver.\n"
    );

    let _ = writeln!(out, "## Capture Overview\n");
    let _ = writeln!(out, "- Session: `{}`", analysis.session_id);
    let _ = writeln!(
        out,
        "- Target device packets: {} (dropped {} packets from other USB devices)",
        analysis.target_packets, analysis.dropped_other_device_packets
    );
    if let (Some(bus), Some(addr)) = (analysis.target_bus, analysis.target_device_address) {
        let _ = writeln!(
            out,
            "- Captured USB bus/address: bus `{bus}`, address `{addr}`"
        );
    }
    let _ = writeln!(
        out,
        "- DFU interface detected: `{}`",
        analysis.dfu_interface_detected
    );
    if analysis.offset_ms != 0 {
        let _ = writeln!(
            out,
            "- Applied mark clock offset: `{} ms`",
            analysis.offset_ms
        );
    }
    if !analysis.warnings.is_empty() {
        let _ = writeln!(out, "\n### Warnings\n");
        for w in &analysis.warnings {
            let _ = writeln!(out, "- {w}");
        }
    }

    let _ = writeln!(out, "\n## Observed Reports by Mark\n");
    for seg in &analysis.segments {
        let flag_str = if seg.flags.is_empty() {
            String::new()
        } else {
            format!(" — flags: `{}`", seg.flags.join("`, `"))
        };
        let _ = writeln!(
            out,
            "### {}. {} (`{}`){flag_str}\n",
            seg.index, seg.label, seg.kind
        );
        if seg.payloads_omitted {
            let _ = writeln!(
                out,
                "*Payloads omitted for safety (`possible_firmware` / `firmware` mark; {} host-to-device packets, {} total bytes).*\n",
                seg.total_host_reports,
                seg.omitted_total_bytes.unwrap_or(0)
            );
            continue;
        }
        if seg.host_to_device.is_empty() && seg.vendor_replies.is_empty() {
            let _ = writeln!(out, "*No HID reports observed in this interval.*\n");
            continue;
        }
        if !seg.host_to_device.is_empty() {
            let _ = writeln!(
                out,
                "**Host → Device ({} total):**\n",
                seg.total_host_reports
            );
            let _ = writeln!(out, "| Count | If | Transfer | Report ID | Len | Hex |");
            let _ = writeln!(out, "| ---: | ---: | --- | --- | ---: | --- |");
            for r in &seg.host_to_device {
                let _ = writeln!(
                    out,
                    "| {} | {} | `{:?}` | `0x{:02x}` | {} | `{}` |",
                    r.count, r.interface, r.transfer, r.report_id, r.byte_len, r.bytes_hex
                );
            }
            let _ = writeln!(out);
        }
        if !seg.vendor_replies.is_empty() {
            let _ = writeln!(
                out,
                "**Device → Host vendor replies ({} total):**\n",
                seg.total_vendor_replies
            );
            let _ = writeln!(
                out,
                "| Count | If | Transfer | Report ID | Len | Echo | Hex |"
            );
            let _ = writeln!(out, "| ---: | ---: | --- | --- | ---: | --- | --- |");
            for r in &seg.vendor_replies {
                let _ = writeln!(
                    out,
                    "| {} | {} | `{:?}` | `0x{:02x}` | {} | {} | `{}` |",
                    r.count,
                    r.interface,
                    r.transfer,
                    r.report_id,
                    r.byte_len,
                    if r.echo_of_prev { "yes" } else { "no" },
                    r.bytes_hex
                );
            }
            let _ = writeln!(out);
        }
    }

    let _ = writeln!(out, "## Candidate Field Differences\n");
    if analysis.candidate_diffs.is_empty() {
        let _ = writeln!(
            out,
            "No equal-length reports differed across paired mark labels. Record at least two values per setting (for example `\"DPI 800\"` and `\"DPI 1600\"`) to surface candidate fields.\n"
        );
    } else {
        for diff in &analysis.candidate_diffs {
            let _ = writeln!(
                out,
                "### Group `{}` (if {}, `{:?}`, report `0x{:02x}`, {} bytes)\n",
                diff.group, diff.interface, diff.transfer, diff.report_id, diff.byte_len
            );
            let _ = writeln!(out, "- Labels compared: {}", diff.labels.join(", "));
            for note in &diff.candidate_notes {
                let _ = writeln!(out, "- {note}");
            }
            let _ = writeln!(out, "\n| Offset | Values by label |");
            let _ = writeln!(out, "| ---: | --- |");
            for d in &diff.differing_bytes {
                let vals = d
                    .values_by_label
                    .iter()
                    .map(|(k, v)| format!("{k}=`0x{v}`"))
                    .collect::<Vec<_>>()
                    .join(", ");
                let _ = writeln!(out, "| {} | {vals} |", d.offset);
            }
            let _ = writeln!(out);
        }
    }

    let _ = writeln!(out, "## Open Questions\n");
    let _ = writeln!(
        out,
        "- Confirm whether any trailing varying byte is a checksum/CRC or sequence counter."
    );
    let _ = writeln!(
        out,
        "- Confirm whether changes are volatile or written to onboard memory (`save` marks)."
    );
    out
}
