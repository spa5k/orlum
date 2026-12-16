// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Portable USBPcap / pcap / pcapng packet parser and target-device selector (design D6).
//!
//! Parses USBPcap link-layer headers (`DLT_USBPCAP = 249`) in pure Rust without calling
//! Wireshark or tshark, identifies the target device's `(bus, device)` USB address, maps
//! endpoints from Configuration Descriptors, and discards every other device's packets in memory.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs::File;
use std::path::Path;

use orlum_core::{Error, Result};
use pcap_file::DataLink;
use pcap_file::pcap::PcapReader;
use pcap_file::pcapng::PcapNgReader;
use pcap_file::pcapng::blocks::Block;

use crate::model::DeviceEnumerateDoc;

/// USBPcap transfer type field (offset 22).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UsbTransferKind {
    Isochronous,
    Interrupt,
    Control,
    Bulk,
    Unknown(u8),
}

impl From<u8> for UsbTransferKind {
    fn from(v: u8) -> Self {
        match v {
            0 => Self::Isochronous,
            1 => Self::Interrupt,
            2 => Self::Control,
            3 => Self::Bulk,
            other => Self::Unknown(other),
        }
    }
}

/// Decoded USBPcap header + payload slice owned in memory.
#[derive(Debug, Clone)]
pub struct UsbPcapPacket {
    pub timestamp_ns: i128,
    pub header_len: usize,
    pub irp_id: u64,
    pub status: u32,
    pub function: u16,
    /// `false` = host -> device (FDO->PDO), `true` = device -> host (PDO->FDO).
    pub from_device: bool,
    pub bus: u16,
    pub device: u16,
    pub endpoint: u8,
    pub transfer: UsbTransferKind,
    pub control_stage: Option<u8>,
    pub payload: Vec<u8>,
    /// Original link-layer bytes (kept only when rewriting a filtered capture).
    pub raw_bytes: Vec<u8>,
}

/// 8-byte standard USB Setup packet at the start of a Control SETUP payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UsbSetupPacket {
    pub bm_request_type: u8,
    pub b_request: u8,
    pub w_value: u16,
    pub w_index: u16,
    pub w_length: u16,
}

impl UsbSetupPacket {
    pub fn parse(payload: &[u8]) -> Option<Self> {
        if payload.len() < 8 {
            return None;
        }
        Some(Self {
            bm_request_type: payload[0],
            b_request: payload[1],
            w_value: u16::from_le_bytes([payload[2], payload[3]]),
            w_index: u16::from_le_bytes([payload[4], payload[5]]),
            w_length: u16::from_le_bytes([payload[6], payload[7]]),
        })
    }
}

/// Endpoint metadata extracted from a captured USB Configuration Descriptor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EndpointMeta {
    pub interface_number: i32,
    pub class: u8,
    pub subclass: u8,
    pub protocol: u8,
}

/// Result of scanning a capture for the target device's USB address and descriptors.
#[derive(Debug, Clone)]
pub struct TargetCaptureView {
    pub total_packets: usize,
    pub other_device_packets: usize,
    pub target_addr: Option<(u16, u16)>,
    pub serial_string_index: Option<u8>,
    pub dfu_interface_detected: bool,
    pub endpoint_map: BTreeMap<u8, EndpointMeta>,
    pub packets: Vec<UsbPcapPacket>,
    pub warnings: Vec<String>,
}

/// Parse one USBPcap link-layer packet buffer (`DLT_USBPCAP = 249`).
pub fn parse_usbpcap_packet(
    timestamp_ns: i128,
    data: &[u8],
    keep_raw: bool,
) -> Option<UsbPcapPacket> {
    if data.len() < 27 {
        return None;
    }
    let header_len = u16::from_le_bytes([data[0], data[1]]) as usize;
    if header_len < 27 || header_len > data.len() {
        return None;
    }
    let irp_id = u64::from_le_bytes(data[2..10].try_into().ok()?);
    let status = u32::from_le_bytes(data[10..14].try_into().ok()?);
    let function = u16::from_le_bytes([data[14], data[15]]);
    let info = data[16];
    let bus = u16::from_le_bytes([data[17], data[18]]);
    let device = u16::from_le_bytes([data[19], data[20]]);
    let endpoint = data[21];
    let transfer = UsbTransferKind::from(data[22]);
    let data_len = u32::from_le_bytes(data[23..27].try_into().ok()?) as usize;

    let control_stage = if transfer == UsbTransferKind::Control && header_len >= 28 {
        Some(data[27])
    } else {
        None
    };

    let avail = data.len().saturating_sub(header_len);
    let payload_len = data_len.min(avail);
    let payload = data[header_len..header_len + payload_len].to_vec();

    Some(UsbPcapPacket {
        timestamp_ns,
        header_len,
        irp_id,
        status,
        function,
        from_device: (info & 0x01) != 0,
        bus,
        device,
        endpoint,
        transfer,
        control_stage,
        payload,
        raw_bytes: if keep_raw { data.to_vec() } else { Vec::new() },
    })
}

/// Read all USBPcap packets from a `.pcapng` or `.pcap` file, identify the target device's
/// `(bus, device)` address, and drop every other device's packets in memory.
pub fn load_target_packets(
    path: &Path,
    target_vid: u16,
    target_pid: u16,
    enumerate_doc: &DeviceEnumerateDoc,
    keep_raw: bool,
) -> Result<TargetCaptureView> {
    let all_packets = read_all_usbpcap_packets(path, keep_raw)?;
    Ok(filter_target_packets(
        all_packets,
        target_vid,
        target_pid,
        enumerate_doc,
    ))
}

/// Read every raw USBPcap packet from either `.pcapng` or `.pcap`.
pub fn read_all_usbpcap_packets(path: &Path, keep_raw: bool) -> Result<Vec<UsbPcapPacket>> {
    // Try PcapNg first.
    if let Ok(file) = File::open(path)
        && let Ok(mut reader) = PcapNgReader::new(file)
    {
        let mut usbpcap_ifaces: BTreeSet<u32> = BTreeSet::new();
        let mut next_iface_id = 0u32;
        let mut packets = Vec::new();
        while let Some(res) = reader.next_block() {
            let (block, _) = res.map_err(|e| {
                Error::invalid_params(format!("failed reading pcapng '{}'", path.display()))
                    .with_source(e)
            })?;
            match block {
                Block::InterfaceDescription(idb) => {
                    if idb.linktype == DataLink::USBPCAP {
                        usbpcap_ifaces.insert(next_iface_id);
                    }
                    next_iface_id += 1;
                }
                Block::EnhancedPacket(epb) if usbpcap_ifaces.contains(&epb.interface_id) => {
                    let ts_ns = i128::try_from(epb.timestamp.as_nanos()).unwrap_or(0);
                    if let Some(pkt) = parse_usbpcap_packet(ts_ns, &epb.data, keep_raw) {
                        packets.push(pkt);
                    }
                }
                _ => {}
            }
        }
        return Ok(packets);
    }

    // Fallback to classic Pcap.
    if let Ok(file) = File::open(path)
        && let Ok(mut reader) = PcapReader::new(file)
    {
        if reader.header().datalink != DataLink::USBPCAP {
            return Err(Error::invalid_params(format!(
                "capture '{}' uses link type {:?}; the analyzer currently requires USBPcap (DLT 249)",
                path.display(),
                reader.header().datalink
            )));
        }
        let mut packets = Vec::new();
        while let Some(res) = reader.next_packet() {
            let pkt = res.map_err(|e| {
                Error::invalid_params(format!("failed reading pcap '{}'", path.display()))
                    .with_source(e)
            })?;
            let ts_ns = i128::try_from(pkt.timestamp().as_nanos()).unwrap_or(0);
            if let Some(parsed) = parse_usbpcap_packet(ts_ns, pkt.data(), keep_raw) {
                packets.push(parsed);
            }
        }
        return Ok(packets);
    }

    Err(Error::invalid_params(format!(
        "'{}' could not be parsed as a pcap or pcapng file",
        path.display()
    )))
}

/// Identify the target `(bus, device)` from descriptor exchanges (or fallback heuristics) and
/// retain ONLY that device's packets in memory.
pub fn filter_target_packets(
    all_packets: Vec<UsbPcapPacket>,
    target_vid: u16,
    target_pid: u16,
    enumerate_doc: &DeviceEnumerateDoc,
) -> TargetCaptureView {
    let total_packets = all_packets.len();
    let mut warnings = Vec::new();

    // Pass 1: inspect GET_DESCRIPTOR Device & Configuration exchanges across all devices.
    // Track pending GET_DESCRIPTOR requests by `irp_id`: (bus, device, desc_type).
    let mut pending_desc: HashMap<u64, (u16, u16, u8)> = HashMap::new();
    let mut matched_addr: Option<(u16, u16)> = None;
    let mut serial_string_index: Option<u8> = None;
    let mut config_descs: BTreeMap<(u16, u16), Vec<u8>> = BTreeMap::new();

    for pkt in &all_packets {
        if pkt.transfer == UsbTransferKind::Control
            && !pkt.from_device
            && pkt.control_stage == Some(0)
            && let Some(setup) = UsbSetupPacket::parse(&pkt.payload)
            && setup.bm_request_type == 0x80
            && setup.b_request == 0x06
        {
            let desc_type = (setup.w_value >> 8) as u8;
            if desc_type == 0x01 || desc_type == 0x02 {
                pending_desc.insert(pkt.irp_id, (pkt.bus, pkt.device, desc_type));
            }
        } else if pkt.transfer == UsbTransferKind::Control
            && pkt.from_device
            && let Some((bus, dev, desc_type)) = pending_desc.remove(&pkt.irp_id)
        {
            if desc_type == 0x01 && pkt.payload.len() >= 18 && pkt.payload[1] == 0x01 {
                let vid = u16::from_le_bytes([pkt.payload[8], pkt.payload[9]]);
                let pid = u16::from_le_bytes([pkt.payload[10], pkt.payload[11]]);
                if vid == target_vid && pid == target_pid {
                    matched_addr = Some((bus, dev));
                    let iserial = pkt.payload[16];
                    if iserial != 0 {
                        serial_string_index = Some(iserial);
                    }
                }
            } else if desc_type == 0x02 && pkt.payload.len() >= 9 && pkt.payload[1] == 0x02 {
                // Keep the longest configuration descriptor seen for each (bus, dev).
                let entry = config_descs.entry((bus, dev)).or_default();
                if pkt.payload.len() > entry.len() {
                    entry.clone_from(&pkt.payload);
                }
            }
        }
    }

    // Fallback when capture did not include device enumeration (e.g. Wireshark started without `-A`):
    if matched_addr.is_none() {
        let mut active_devs: BTreeSet<(u16, u16)> = BTreeSet::new();
        let mut matching_report_devs: BTreeSet<(u16, u16)> = BTreeSet::new();
        let known_report_lens = collect_declared_report_lengths(enumerate_doc);

        for pkt in &all_packets {
            if pkt.device == 0 {
                continue;
            }
            active_devs.insert((pkt.bus, pkt.device));
            if pkt.transfer == UsbTransferKind::Control
                && !pkt.from_device
                && let Some(setup) = UsbSetupPacket::parse(&pkt.payload)
                && setup.bm_request_type == 0x21
                && setup.b_request == 0x09
            {
                let data_len = pkt.payload.len().saturating_sub(8);
                if known_report_lens.contains(&data_len)
                    || known_report_lens.contains(&(data_len + 1))
                {
                    matching_report_devs.insert((pkt.bus, pkt.device));
                }
            } else if pkt.transfer == UsbTransferKind::Interrupt
                && !pkt.payload.is_empty()
                && (known_report_lens.contains(&pkt.payload.len())
                    || known_report_lens.contains(&(pkt.payload.len() + 1)))
            {
                matching_report_devs.insert((pkt.bus, pkt.device));
            }
        }

        if matching_report_devs.len() == 1 {
            matched_addr = matching_report_devs.into_iter().next();
            warnings.push(
                "Target device address was inferred from matching HID report sizes because no USB Device Descriptor appeared in the capture; capture with USBPcap `-A` or replug the device for exact VID/PID matching."
                    .to_owned(),
            );
        } else if active_devs.len() == 1 {
            matched_addr = active_devs.into_iter().next();
            warnings.push(
                "Target device address was inferred as the sole active USB device in the capture because no USB Device Descriptor appeared."
                    .to_owned(),
            );
        } else {
            warnings.push(format!(
                "Could not identify USB address for {:04x}:{:04x} in the capture ({} active devices, no matching Device Descriptor). Capture with USBPcap `-A` or briefly replug the device after starting capture.",
                target_vid,
                target_pid,
                active_devs.len()
            ));
        }
    }

    let mut endpoint_map = BTreeMap::new();
    let mut dfu_interface_detected = false;
    if let Some(addr) = matched_addr
        && let Some(cfg) = config_descs.get(&addr)
    {
        parse_config_descriptor(cfg, &mut endpoint_map, &mut dfu_interface_detected);
    }

    // Immediately drop every packet belonging to any other device!
    let packets: Vec<UsbPcapPacket> = match matched_addr {
        Some((bus, dev)) => all_packets
            .into_iter()
            .filter(|p| p.bus == bus && p.device == dev)
            .collect(),
        None => Vec::new(),
    };
    let other_device_packets = total_packets.saturating_sub(packets.len());

    TargetCaptureView {
        total_packets,
        other_device_packets,
        target_addr: matched_addr,
        serial_string_index,
        dfu_interface_detected,
        endpoint_map,
        packets,
        warnings,
    }
}

fn collect_declared_report_lengths(doc: &DeviceEnumerateDoc) -> BTreeSet<usize> {
    let mut set = BTreeSet::new();
    for iface in &doc.interfaces {
        for col in &iface.collections {
            for r in col
                .reports
                .input
                .iter()
                .chain(col.reports.output.iter())
                .chain(col.reports.feature.iter())
            {
                if r.bytes > 0 {
                    set.insert(r.bytes);
                }
            }
        }
    }
    set
}

/// Walk a USB Configuration Descriptor to map endpoint addresses to their owning interface
/// `(number, class, subclass, protocol)` and detect DFU interfaces (`0xFE / 0x01`).
fn parse_config_descriptor(
    bytes: &[u8],
    endpoint_map: &mut BTreeMap<u8, EndpointMeta>,
    dfu_detected: &mut bool,
) {
    let mut i = 0usize;
    let mut current_iface: Option<EndpointMeta> = None;
    while i + 2 <= bytes.len() {
        let len = bytes[i] as usize;
        let dtype = bytes[i + 1];
        if len < 2 || i + len > bytes.len() {
            break;
        }
        match dtype {
            0x04 if len >= 9 => {
                // Interface descriptor
                let meta = EndpointMeta {
                    interface_number: i32::from(bytes[i + 2]),
                    class: bytes[i + 5],
                    subclass: bytes[i + 6],
                    protocol: bytes[i + 7],
                };
                if meta.class == 0xFE && meta.subclass == 0x01 {
                    *dfu_detected = true;
                }
                current_iface = Some(meta);
            }
            0x05 if len >= 7 => {
                // Endpoint descriptor
                if let Some(meta) = current_iface {
                    let ep_addr = bytes[i + 2];
                    endpoint_map.insert(ep_addr, meta);
                }
            }
            _ => {}
        }
        i += len;
    }
}
