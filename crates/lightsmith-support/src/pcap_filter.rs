// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! Filtered target-only `.pcapng` writer for `--include-pcap` (design D7).
//!
//! Safety invariants:
//! - Never copies the raw capture directly; rewrites a clean pcapng with no host metadata.
//! - Retains ONLY packets for the target USB device.
//! - Drops ALL packets inside `firmware` / `possible_firmware` intervals.
//! - Strips ALL standard HID keyboard/keypad/mouse/consumer input reports unless
//!   `include_standard_input` is explicitly true.
//! - Overwrites serial strings (both string descriptor responses matching `iSerialNumber` and
//!   any UTF-16LE / ASCII occurrences of `local_secrets.serials`) with same-length filler.

#![forbid(unsafe_code)]

use std::borrow::Cow;
use std::collections::HashSet;
use std::fs::File;
use std::path::Path;
use std::time::Duration;

use lightsmith_core::{Error, Result};
use pcap_file::pcapng::PcapNgWriter;
use pcap_file::pcapng::blocks::enhanced_packet::EnhancedPacketBlock;
use pcap_file::pcapng::blocks::interface_description::InterfaceDescriptionBlock;
use pcap_file::pcapng::blocks::section_header::SectionHeaderBlock;
use pcap_file::{DataLink, Endianness};

use crate::analyze::{
    firmware_time_ranges, infer_interface_for_endpoint, is_vendor_input_report,
    resolve_capture_path,
};
use crate::bundle::FilteredCaptureOutcome;
use crate::marks::read_marks;
use crate::model::DeviceEnumerateDoc;
use crate::redact::scrub_serials_in_bytes;
use crate::session::SessionMeta;
use crate::usbpcap::{UsbSetupPacket, UsbTransferKind, load_target_packets};

/// Write a sanitized, target-device-only `capture.filtered.pcapng` for bundling.
pub fn write_filtered_pcapng(
    session_dir: &Path,
    out_pcapng: &Path,
    include_standard_input: bool,
    meta: &SessionMeta,
    enumerate_doc: &DeviceEnumerateDoc,
) -> Result<FilteredCaptureOutcome> {
    let raw_path = resolve_capture_path(session_dir, meta.capture.as_ref()).ok_or_else(|| {
        Error::not_found(format!(
            "cannot include filtered capture: session '{}' has no capture file",
            meta.session_id
        ))
        .with_hint(format!(
            "Import or record a capture first, or omit `--include-pcap` when running `lightsmith support bundle {}`.",
            meta.session_id
        ))
    })?;

    let vid = u16::from_str_radix(&meta.device.vid, 16)
        .map_err(|_| Error::internal("invalid VID in session.json"))?;
    let pid = u16::from_str_radix(&meta.device.pid, 16)
        .map_err(|_| Error::internal("invalid PID in session.json"))?;
    let offset_ms = meta.capture.as_ref().map_or(0, |c| c.offset_ms);
    let marks = read_marks(session_dir)?;

    let view = load_target_packets(&raw_path, vid, pid, enumerate_doc, true)?;
    let fw_ranges = firmware_time_ranges(enumerate_doc, &marks, offset_ms, &view);

    // Track `irp_id`s of GET_DESCRIPTOR String Descriptor requests for `iSerialNumber` so we
    // can overwrite the serial string descriptor reply even if the serial was unavailable via hidapi.
    let mut serial_string_irps: HashSet<u64> = HashSet::new();

    let out_file = File::create(out_pcapng).map_err(|e| {
        Error::internal(format!("failed to create '{}': {e}", out_pcapng.display()))
    })?;
    let shb = SectionHeaderBlock {
        endianness: Endianness::Little,
        major_version: 1,
        minor_version: 0,
        section_length: -1,
        options: vec![],
    };
    let mut writer = PcapNgWriter::with_section_header(out_file, shb).map_err(|e| {
        Error::internal(format!("failed to initialize filtered pcapng writer: {e}"))
    })?;
    writer
        .write_pcapng_block(InterfaceDescriptionBlock {
            linktype: DataLink::USBPCAP,
            snaplen: 65535,
            options: vec![],
        })
        .map_err(|e| Error::internal(format!("failed to write pcapng IDB: {e}")))?;

    let mut kept_packets = 0usize;
    let mut dropped_firmware = 0usize;
    let mut dropped_standard_input = 0usize;
    let mut serial_overwrites = 0usize;

    for pkt in &view.packets {
        // Track string descriptor requests targeting `iSerialNumber`.
        if pkt.transfer == UsbTransferKind::Control
            && !pkt.from_device
            && pkt.control_stage == Some(0)
            && let Some(setup) = UsbSetupPacket::parse(&pkt.payload)
            && setup.bm_request_type == 0x80
            && setup.b_request == 0x06
            && (setup.w_value >> 8) == 0x03
        {
            let str_idx = (setup.w_value & 0xFF) as u8;
            if str_idx != 0 && view.serial_string_index == Some(str_idx) {
                serial_string_irps.insert(pkt.irp_id);
            }
        }

        // 1. Drop any packet inside a firmware / possible_firmware segment.
        if fw_ranges
            .iter()
            .any(|&(s, e)| pkt.timestamp_ns >= s && pkt.timestamp_ns < e)
        {
            dropped_firmware += 1;
            continue;
        }

        // 2. Drop standard HID keyboard/mouse/consumer input reports unless explicitly opted in.
        if !include_standard_input
            && pkt.transfer == UsbTransferKind::Interrupt
            && pkt.from_device
            && (pkt.endpoint & 0x80) != 0
        {
            let iface_num = view
                .endpoint_map
                .get(&pkt.endpoint)
                .map(|m| m.interface_number)
                .unwrap_or_else(|| infer_interface_for_endpoint(pkt.endpoint, enumerate_doc));
            let report_id = pkt.payload.first().copied().unwrap_or(0);
            if !is_vendor_input_report(iface_num, report_id, enumerate_doc) {
                dropped_standard_input += 1;
                continue;
            }
        }

        // 3. Scrub serial strings in packet payload bytes (in-place, preserving exact length).
        let mut raw = pkt.raw_bytes.clone();
        if pkt.header_len < raw.len() {
            let payload_slice = &mut raw[pkt.header_len..];
            if pkt.from_device
                && serial_string_irps.remove(&pkt.irp_id)
                && payload_slice.len() >= 4
                && payload_slice[1] == 0x03
            {
                for chunk in payload_slice[2..].as_chunks_mut::<2>().0 {
                    chunk[0] = b'X';
                    chunk[1] = 0;
                }
                serial_overwrites += 1;
            }
            serial_overwrites += scrub_serials_in_bytes(payload_slice, &meta.local_secrets.serials);
        }

        let ts = Duration::from_nanos(u64::try_from(pkt.timestamp_ns.max(0)).unwrap_or(0));
        let epb = EnhancedPacketBlock {
            interface_id: 0,
            timestamp: ts,
            original_len: raw.len() as u32,
            data: Cow::Borrowed(&raw),
            options: vec![],
        };
        writer
            .write_pcapng_block(epb)
            .map_err(|e| Error::internal(format!("failed to write filtered packet: {e}")))?;
        kept_packets += 1;
    }

    Ok(FilteredCaptureOutcome {
        total_packets: view.total_packets,
        kept_packets,
        dropped_other_devices: view.other_device_packets,
        dropped_standard_input,
        dropped_firmware,
        serial_overwrites,
    })
}
