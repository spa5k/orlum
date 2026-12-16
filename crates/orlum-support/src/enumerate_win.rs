// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Windows Level 0 passive HID/USB enumerator (design D2, D3).
//!
//! Safety invariant: NO report request (`HidD_GetFeature`, `HidD_GetInputReport`,
//! `HidD_SetFeature`, `HidD_SetOutputReport`, `ReadFile`, `WriteFile`) is imported or callable
//! from this module. HID collection handles are opened strictly with `dwDesiredAccess = 0`
//! (query-only) to read OS-cached attributes and preparsed descriptor metadata.

use std::collections::BTreeMap;
use std::mem::size_of;

use orlum_core::Result;
use orlum_core::hex;
use orlum_drivers::hid::{HID_DETECTORS, HidCandidate, scan_candidates};
use orlum_drivers::{Candidate, Stability};
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    CM_Get_DevNode_PropertyW, CM_Get_Device_IDW, CM_Get_Device_Interface_PropertyW, CM_Get_Parent,
    CM_LOCATE_DEVNODE_NORMAL, CM_Locate_DevNodeW, CONFIGRET, CR_BUFFER_SMALL, CR_SUCCESS,
};
use windows::Win32::Devices::HumanInterfaceDevice::{
    HIDD_ATTRIBUTES, HIDP_BUTTON_CAPS, HIDP_CAPS, HIDP_REPORT_TYPE, HIDP_STATUS_SUCCESS,
    HIDP_VALUE_CAPS, HidD_FreePreparsedData, HidD_GetAttributes, HidD_GetPreparsedData,
    HidP_Feature, HidP_GetButtonCaps, HidP_GetCaps, HidP_GetValueCaps, HidP_Input, HidP_Output,
    PHIDP_PREPARSED_DATA,
};
use windows::Win32::Devices::Properties::{
    DEVPKEY_Device_CompatibleIds, DEVPKEY_Device_ContainerId, DEVPKEY_Device_DriverInfPath,
    DEVPKEY_Device_DriverProvider, DEVPKEY_Device_HardwareIds, DEVPKEY_Device_InstanceId,
    DEVPKEY_Device_LocationPaths, DEVPKEY_Device_Service, DEVPROPTYPE,
};
use windows::Win32::Foundation::{CloseHandle, DEVPROPKEY, HANDLE, INVALID_HANDLE_VALUE};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows::Win32::System::Performance::QueryPerformanceCounter;
use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
use windows::core::{PCWSTR, w};

use crate::enumerate::{RawCollectionPath, RawEnumeratedDevice, normalize_arch};
use crate::model::{
    CollectionInfo, DriverBinding, HostInfo, InterfaceInfo, OrlumInfo, ReportEntry, ReportSet,
    hex4, is_vendor_usage_page,
};

type DevInst = u32;

/// Passive host OS and arch description from the registry (never includes username or hostname).
pub(crate) fn host_info() -> HostInfo {
    let build = reg_sz(
        w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion"),
        w!("CurrentBuildNumber"),
    );
    let os = match build.as_deref().and_then(|b| b.parse::<u32>().ok()) {
        Some(n) if n >= 22000 => format!("Windows 11 {n}"),
        Some(n) => format!("Windows 10 {n}"),
        None => "Windows".to_owned(),
    };
    HostInfo {
        os,
        arch: normalize_arch(std::env::consts::ARCH),
    }
}

fn reg_sz(subkey: PCWSTR, value: PCWSTR) -> Option<String> {
    let mut buf = [0u16; 128];
    let mut size = u32::try_from(size_of_val(&buf)).unwrap_or(0);
    // SAFETY: `buf` is a writable UTF-16 buffer of `size` bytes; `subkey` and `value` are
    // NUL-terminated static wide strings.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            subkey,
            value,
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&raw mut size),
        )
    };
    if status.is_err() {
        return None;
    }
    let chars = (size as usize / 2).min(buf.len());
    let s = String::from_utf16_lossy(&buf[..chars]);
    let s = s.trim_end_matches('\0').trim().to_owned();
    (!s.is_empty()).then_some(s)
}

/// Passively scan every connected USB/HID device using OS-cached descriptors only.
pub(crate) fn scan_raw() -> Result<Vec<RawEnumeratedDevice>> {
    let candidates = scan_candidates()?;
    let mut out = Vec::with_capacity(candidates.len());
    for cand in candidates {
        out.push(inspect_candidate(&cand));
    }
    Ok(out)
}

fn inspect_candidate(cand: &HidCandidate) -> RawEnumeratedDevice {
    let phys_dn = locate_devnode(&cand.instance_id);
    let container_id = phys_dn.and_then(devnode_container_id);
    let port_chain = phys_dn
        .and_then(|dn| {
            devnode_multi_string(dn, &DEVPKEY_Device_LocationPaths)
                .into_iter()
                .next()
        })
        .or_else(|| {
            if cand.location == cand.instance_id {
                None
            } else {
                Some(cand.location.clone())
            }
        });
    let driver = phys_dn.map_or(
        DriverBinding {
            service: None,
            provider: None,
            inf: None,
        },
        read_driver_binding,
    );
    let usb_class = phys_dn.and_then(read_usb_device_class);

    // Passive match against Orlum's registered HID detectors (never calls `open`).
    let wrapped = Candidate::Hid(cand.clone());
    // A verified driver is on by default, so it is named before an experimental one that
    // also matches, as the daemon picks it unless the user switched the other one on.
    let matching = || {
        HID_DETECTORS
            .iter()
            .copied()
            .filter(|d| d.matches(&wrapped))
    };
    let matched = matching()
        .find(|d| d.stability() == Stability::Verified)
        .or_else(|| matching().next());
    let orlum = OrlumInfo {
        known: matched.is_some(),
        driver: matched.map(|d| d.name().to_owned()),
        status: matched.map(|d| {
            match d.stability() {
                Stability::Verified => "verified",
                Stability::Experimental => "experimental",
            }
            .to_owned()
        }),
    };

    let mut bcd_device: Option<String> = None;
    let mut by_iface: BTreeMap<i32, IfaceAccum> = BTreeMap::new();
    let mut collection_paths = Vec::with_capacity(cand.interfaces.len());

    for iface in &cand.interfaces {
        collection_paths.push(RawCollectionPath {
            interface_number: iface.interface_number,
            usage_page: iface.usage_page,
            usage: iface.usage,
            path: iface.path.clone(),
        });

        let query = query_collection_passive(&iface.path);
        if bcd_device.is_none() {
            bcd_device = query.bcd_device;
        }
        let reports = query.reports;
        let desc_bytes = query.reconstructed_descriptor;

        // Read interface class/subclass/protocol from the HID interface's parent USB interface
        // devnode when available; default to standard HID (0x03/0x00/0x00).
        let (class, subclass, protocol) = interface_class_triple(&iface.path).unwrap_or((3, 0, 0));

        let entry = by_iface
            .entry(iface.interface_number)
            .or_insert_with(|| IfaceAccum {
                class,
                subclass,
                protocol,
                collections: Vec::new(),
                descriptor_bytes: Vec::new(),
            });
        entry.collections.push(CollectionInfo {
            usage_page: hex4(iface.usage_page),
            usage: hex4(iface.usage),
            vendor_defined: is_vendor_usage_page(iface.usage_page),
            reports,
        });
        if !desc_bytes.is_empty() {
            entry.descriptor_bytes.extend_from_slice(&desc_bytes);
        }
    }

    let interfaces = by_iface
        .into_iter()
        .map(|(number, acc)| {
            let (source, hex) = if acc.descriptor_bytes.is_empty() {
                (None, None)
            } else {
                (
                    Some("reconstructed".to_owned()),
                    Some(hex::encode_spaced(&acc.descriptor_bytes)),
                )
            };
            InterfaceInfo {
                number,
                class: acc.class,
                subclass: acc.subclass,
                protocol: acc.protocol,
                collections: acc.collections,
                report_descriptor_source: source,
                report_descriptor_hex: hex,
            }
        })
        .collect();

    RawEnumeratedDevice {
        id: cand.id.to_string(),
        bus: "hid".to_owned(),
        vid: cand.vid,
        pid: cand.pid,
        manufacturer: cand.manufacturer.clone(),
        product: cand.product.clone(),
        serial: cand.serial.clone(),
        bcd_device,
        usb_class,
        usb_speed: None,
        port_chain,
        container_id,
        instance_id: cand.instance_id.clone(),
        driver,
        interfaces,
        orlum,
        lamparray: cand.lamparray_interface().is_some(),
        collection_paths,
    }
}

struct IfaceAccum {
    class: u8,
    subclass: u8,
    protocol: u8,
    collections: Vec<CollectionInfo>,
    descriptor_bytes: Vec<u8>,
}

struct PassiveCollectionQuery {
    bcd_device: Option<String>,
    reports: ReportSet,
    reconstructed_descriptor: Vec<u8>,
}

/// Zero-access handle wrapper ensuring `CloseHandle` on drop.
struct QueryHandle(HANDLE);

impl QueryHandle {
    /// Open a HID device interface with ZERO access rights (query-only, Level 0 passive).
    fn open_zero_access(path: &str) -> Option<Self> {
        let wide: Vec<u16> = path.encode_utf16().chain(Some(0)).collect();
        // SAFETY: `wide` is a NUL-terminated UTF-16 path alive for the call; `dwDesiredAccess = 0`
        // requests query-only metadata access with no read/write I/O permission.
        let handle = unsafe {
            CreateFileW(
                PCWSTR(wide.as_ptr()),
                0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                None,
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL,
                None,
            )
        }
        .ok()?;
        if handle == INVALID_HANDLE_VALUE || handle.is_invalid() {
            return None;
        }
        Some(Self(handle))
    }
}

impl Drop for QueryHandle {
    fn drop(&mut self) {
        // SAFETY: `self.0` is a valid handle from `CreateFileW`, closed once.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// RAII wrapper around `PHIDP_PREPARSED_DATA`.
struct PreparsedGuard(PHIDP_PREPARSED_DATA);

impl PreparsedGuard {
    fn load(handle: &QueryHandle) -> Option<Self> {
        let mut pp = PHIDP_PREPARSED_DATA::default();
        // SAFETY: `handle.0` is a valid HID query handle and `pp` is a valid out pointer.
        let ok = unsafe { HidD_GetPreparsedData(handle.0, &raw mut pp) };
        (ok != 0 && pp.0 != 0).then_some(Self(pp))
    }
}

impl Drop for PreparsedGuard {
    fn drop(&mut self) {
        // SAFETY: `self.0` was returned by `HidD_GetPreparsedData` and is freed once.
        let _ = unsafe { HidD_FreePreparsedData(self.0) };
    }
}

/// Query OS-cached HID attributes, report IDs/sizes, and a reconstructed report descriptor using
/// strictly a zero-access handle.
fn query_collection_passive(path: &str) -> PassiveCollectionQuery {
    let Some(handle) = QueryHandle::open_zero_access(path) else {
        return PassiveCollectionQuery {
            bcd_device: None,
            reports: ReportSet::default(),
            reconstructed_descriptor: Vec::new(),
        };
    };

    let mut attrs = HIDD_ATTRIBUTES {
        Size: size_of::<HIDD_ATTRIBUTES>() as u32,
        ..Default::default()
    };
    // SAFETY: `handle.0` is valid and `attrs.Size` is set to the struct size.
    let bcd_device = if unsafe { HidD_GetAttributes(handle.0, &raw mut attrs) } != 0 {
        Some(hex4(attrs.VersionNumber))
    } else {
        None
    };

    let Some(pp) = PreparsedGuard::load(&handle) else {
        return PassiveCollectionQuery {
            bcd_device,
            reports: ReportSet::default(),
            reconstructed_descriptor: Vec::new(),
        };
    };

    let mut caps = HIDP_CAPS::default();
    // SAFETY: `pp.0` is valid preparsed data and `caps` is a valid out pointer.
    if unsafe { HidP_GetCaps(pp.0, &raw mut caps) } != HIDP_STATUS_SUCCESS {
        return PassiveCollectionQuery {
            bcd_device,
            reports: ReportSet::default(),
            reconstructed_descriptor: Vec::new(),
        };
    }

    let input = extract_reports(
        pp.0,
        HidP_Input,
        caps.NumberInputButtonCaps,
        caps.NumberInputValueCaps,
        caps.InputReportByteLength as usize,
    );
    let output = extract_reports(
        pp.0,
        HidP_Output,
        caps.NumberOutputButtonCaps,
        caps.NumberOutputValueCaps,
        caps.OutputReportByteLength as usize,
    );
    let feature = extract_reports(
        pp.0,
        HidP_Feature,
        caps.NumberFeatureButtonCaps,
        caps.NumberFeatureValueCaps,
        caps.FeatureReportByteLength as usize,
    );

    let reports = ReportSet {
        input,
        output,
        feature,
    };
    let reconstructed_descriptor = reconstruct_minimal_descriptor(&caps, &reports);

    PassiveCollectionQuery {
        bcd_device,
        reports,
        reconstructed_descriptor,
    }
}

fn extract_reports(
    pp: PHIDP_PREPARSED_DATA,
    kind: HIDP_REPORT_TYPE,
    num_buttons: u16,
    num_values: u16,
    max_byte_len: usize,
) -> Vec<ReportEntry> {
    if max_byte_len == 0 && num_buttons == 0 && num_values == 0 {
        return Vec::new();
    }

    // Track total declared payload bits per ReportID.
    let mut bits_by_id: BTreeMap<u8, u32> = BTreeMap::new();

    if num_buttons > 0 {
        let mut len = num_buttons;
        let mut buf = vec![HIDP_BUTTON_CAPS::default(); usize::from(num_buttons)];
        // SAFETY: `buf` has space for `len` entries and `pp` is valid preparsed data.
        let status = unsafe { HidP_GetButtonCaps(kind, buf.as_mut_ptr(), &raw mut len, pp) };
        if status == HIDP_STATUS_SUCCESS {
            for cap in &buf[..usize::from(len).min(buf.len())] {
                let count = if cap.IsRange != 0 {
                    // SAFETY: `IsRange != 0` selects the `Range` union member.
                    let r = unsafe { cap.Anonymous.Range };
                    u32::from(r.UsageMax.saturating_sub(r.UsageMin)) + 1
                } else {
                    u32::from(cap.ReportCount.max(1))
                };
                *bits_by_id.entry(cap.ReportID).or_insert(0) += count;
            }
        }
    }

    if num_values > 0 {
        let mut len = num_values;
        let mut buf = vec![HIDP_VALUE_CAPS::default(); usize::from(num_values)];
        // SAFETY: `buf` has space for `len` entries and `pp` is valid preparsed data.
        let status = unsafe { HidP_GetValueCaps(kind, buf.as_mut_ptr(), &raw mut len, pp) };
        if status == HIDP_STATUS_SUCCESS {
            for cap in &buf[..usize::from(len).min(buf.len())] {
                let count = if cap.IsRange != 0 {
                    // SAFETY: `IsRange != 0` selects the `Range` union member.
                    let r = unsafe { cap.Anonymous.Range };
                    let range_len = u32::from(r.UsageMax.saturating_sub(r.UsageMin)) + 1;
                    range_len.max(u32::from(cap.ReportCount))
                } else {
                    u32::from(cap.ReportCount.max(1))
                };
                let bits = count.saturating_mul(u32::from(cap.BitSize));
                *bits_by_id.entry(cap.ReportID).or_insert(0) += bits;
            }
        }
    }

    if bits_by_id.is_empty() {
        if max_byte_len > 0 {
            return vec![ReportEntry {
                id: 0,
                bytes: max_byte_len,
            }];
        }
        return Vec::new();
    }

    // When a single report ID exists in this collection for this direction, Windows'
    // `HIDP_CAPS.*ReportByteLength` includes any trailing constant padding bits verbatim.
    if bits_by_id.len() == 1
        && max_byte_len > 0
        && let Some((&id, _)) = bits_by_id.iter().next()
    {
        return vec![ReportEntry {
            id,
            bytes: max_byte_len,
        }];
    }

    bits_by_id
        .into_iter()
        .map(|(id, bits)| {
            let mut bytes = (bits.div_ceil(8) as usize) + 1;
            if max_byte_len > 0 && bytes > max_byte_len {
                bytes = max_byte_len;
            }
            ReportEntry { id, bytes }
        })
        .collect()
}

/// Build a valid reconstructed HID report descriptor byte sequence from `HIDP_CAPS` and the
/// discovered report IDs and byte lengths (parseable by `ReportDescriptor::parse`).
fn reconstruct_minimal_descriptor(caps: &HIDP_CAPS, reports: &ReportSet) -> Vec<u8> {
    let mut out = Vec::new();
    // Usage Page (Global tag 0x0)
    push_item(&mut out, 0x04, u32::from(caps.UsagePage));
    // Usage (Local tag 0x0)
    push_item(&mut out, 0x08, u32::from(caps.Usage));
    // Collection (Application = 0x01)
    out.push(0xA1);
    out.push(0x01);
    // Logical Minimum (0), Logical Maximum (255), Report Size (8)
    out.extend_from_slice(&[0x15, 0x00, 0x26, 0xFF, 0x00, 0x75, 0x08]);

    let mut emit_group = |list: &[ReportEntry], main_tag: u8| {
        for r in list {
            if r.id != 0 {
                out.push(0x85);
                out.push(r.id);
            }
            let payload_bytes = r.bytes.saturating_sub(1).max(1);
            push_item(&mut out, 0x94, payload_bytes as u32); // Report Count
            push_item(&mut out, 0x08, 0x01); // Usage (0x01)
            out.push(main_tag);
            out.push(0x02); // Data, Var, Abs
        }
    };

    emit_group(&reports.input, 0x81);
    emit_group(&reports.output, 0x91);
    emit_group(&reports.feature, 0xB1);

    // End Collection
    out.push(0xC0);
    out
}

fn push_item(out: &mut Vec<u8>, prefix_base: u8, value: u32) {
    if value <= 0xFF {
        out.push(prefix_base | 0x01);
        out.push(value as u8);
    } else if value <= 0xFFFF {
        out.push(prefix_base | 0x02);
        out.extend_from_slice(&(value as u16).to_le_bytes());
    } else {
        out.push(prefix_base | 0x03);
        out.extend_from_slice(&value.to_le_bytes());
    }
}

// -----------------------------------------------------------------------------------------------
// CfgMgr32 read-only property helpers

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

fn read_property(mut get: impl FnMut(Option<*mut u8>, &mut u32) -> CONFIGRET) -> Option<Vec<u8>> {
    let mut size = 0u32;
    let ret = get(None, &mut size);
    if (ret != CR_BUFFER_SMALL && ret != CR_SUCCESS) || size == 0 {
        return None;
    }
    let mut buf = vec![0u8; size as usize];
    let ret = get(Some(buf.as_mut_ptr()), &mut size);
    if ret != CR_SUCCESS {
        return None;
    }
    buf.truncate(size as usize);
    Some(buf)
}

fn devnode_property(dn: DevInst, key: &DEVPROPKEY) -> Option<Vec<u8>> {
    let mut ty = DEVPROPTYPE::default();
    read_property(|buf, size| {
        // SAFETY: `key`, `ty`, and `size` are valid locals; `buf` is either None (size query)
        // or a writable slice of `*size` bytes.
        unsafe { CM_Get_DevNode_PropertyW(dn, key, &raw mut ty, buf, size, 0) }
    })
}

fn utf16_strings(bytes: &[u8]) -> Vec<String> {
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes(*c))
        .collect();
    units
        .split(|&u| u == 0)
        .filter(|s| !s.is_empty())
        .map(String::from_utf16_lossy)
        .collect()
}

fn devnode_string(dn: DevInst, key: &DEVPROPKEY) -> Option<String> {
    devnode_property(dn, key)
        .and_then(|b| utf16_strings(&b).into_iter().next())
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
}

fn devnode_multi_string(dn: DevInst, key: &DEVPROPKEY) -> Vec<String> {
    devnode_property(dn, key).map_or_default(|b| utf16_strings(&b))
}

fn locate_devnode(instance_id: &str) -> Option<DevInst> {
    let id_w = wide(instance_id);
    let mut dn: DevInst = 0;
    // SAFETY: `dn` is a valid out pointer and `id_w` is NUL-terminated.
    let ret =
        unsafe { CM_Locate_DevNodeW(&raw mut dn, PCWSTR(id_w.as_ptr()), CM_LOCATE_DEVNODE_NORMAL) };
    (ret == CR_SUCCESS).then_some(dn)
}

fn parent_devnode(dn: DevInst) -> Option<DevInst> {
    let mut p: DevInst = 0;
    // SAFETY: `p` is a valid out pointer.
    let ret = unsafe { CM_Get_Parent(&raw mut p, dn, 0) };
    (ret == CR_SUCCESS).then_some(p)
}

fn devnode_device_id(dn: DevInst) -> Option<String> {
    let mut buf = [0u16; 512];
    // SAFETY: `buf` is a writable UTF-16 buffer passed with its capacity.
    let ret = unsafe { CM_Get_Device_IDW(dn, &mut buf, 0) };
    if ret != CR_SUCCESS {
        return None;
    }
    let len = buf.iter().position(|&u| u == 0).unwrap_or(buf.len());
    Some(String::from_utf16_lossy(&buf[..len]))
}

fn interface_instance_id(path: &str) -> Option<String> {
    let path_w = wide(path);
    let mut ty = DEVPROPTYPE::default();
    let bytes = read_property(|buf, size| {
        // SAFETY: `path_w` is a NUL-terminated UTF-16 path; other pointers are valid locals.
        unsafe {
            CM_Get_Device_Interface_PropertyW(
                PCWSTR(path_w.as_ptr()),
                &DEVPKEY_Device_InstanceId,
                &raw mut ty,
                buf,
                size,
                0,
            )
        }
    })?;
    utf16_strings(&bytes).into_iter().next()
}

fn devnode_container_id(dn: DevInst) -> Option<String> {
    let b = devnode_property(dn, &DEVPKEY_Device_ContainerId)?;
    if b.len() != 16 {
        return None;
    }
    let d1 = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
    let d2 = u16::from_le_bytes([b[4], b[5]]);
    let d3 = u16::from_le_bytes([b[6], b[7]]);
    Some(format!(
        "{d1:08x}-{d2:04x}-{d3:04x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]
    ))
}

fn read_driver_binding(dn: DevInst) -> DriverBinding {
    DriverBinding {
        service: devnode_string(dn, &DEVPKEY_Device_Service),
        provider: devnode_string(dn, &DEVPKEY_Device_DriverProvider),
        inf: devnode_string(dn, &DEVPKEY_Device_DriverInfPath),
    }
}

fn read_usb_device_class(dn: DevInst) -> Option<u8> {
    let mut ids = devnode_multi_string(dn, &DEVPKEY_Device_CompatibleIds);
    ids.extend(devnode_multi_string(dn, &DEVPKEY_Device_HardwareIds));
    for id in &ids {
        if let Some(c) = parse_usb_devclass(id) {
            return Some(c);
        }
        if let Some((c, _, _)) = parse_usb_class_triple(id) {
            return Some(c);
        }
    }
    // Composite devices report USB class 0 (defined at interface level).
    if ids
        .iter()
        .any(|id| id.to_ascii_uppercase().contains("USB\\COMPOSITE"))
    {
        return Some(0);
    }
    None
}

fn interface_class_triple(hid_path: &str) -> Option<(u8, u8, u8)> {
    let inst = interface_instance_id(hid_path)?;
    let mut current = locate_devnode(&inst)?;
    for _ in 0..4 {
        let mut ids = devnode_multi_string(current, &DEVPKEY_Device_CompatibleIds);
        ids.extend(devnode_multi_string(current, &DEVPKEY_Device_HardwareIds));
        for id in &ids {
            if let Some(triple) = parse_usb_class_triple(id) {
                return Some(triple);
            }
        }
        current = parent_devnode(current)?;
    }
    None
}

fn parse_usb_devclass(id: &str) -> Option<u8> {
    let upper = id.to_ascii_uppercase();
    let idx = upper.find("DEVCLASS_")?;
    let hex = upper.get(idx + 9..idx + 11)?;
    u8::from_str_radix(hex, 16).ok()
}

fn parse_usb_class_triple(id: &str) -> Option<(u8, u8, u8)> {
    let upper = id.to_ascii_uppercase();
    let c_idx = upper.find("CLASS_")?;
    let class = u8::from_str_radix(upper.get(c_idx + 6..c_idx + 8)?, 16).ok()?;
    let subclass = upper
        .find("SUBCLASS_")
        .and_then(|i| upper.get(i + 9..i + 11))
        .and_then(|h| u8::from_str_radix(h, 16).ok())
        .unwrap_or(0);
    let protocol = upper
        .find("PROT_")
        .and_then(|i| upper.get(i + 5..i + 7))
        .and_then(|h| u8::from_str_radix(h, 16).ok())
        .unwrap_or(0);
    Some((class, subclass, protocol))
}

/// Walk the CfgMgr32 parent chain from `instance_id` up to its `USB\ROOT_HUB...` ancestor.
/// Used by `support capture check` to tell the user which root hub holds the target device.
pub(crate) fn find_root_hub_instance_id(instance_id: &str) -> Option<String> {
    let mut current = locate_devnode(instance_id)?;
    for _ in 0..16 {
        if let Some(id) = devnode_device_id(current) {
            let upper = id.to_ascii_uppercase();
            if upper.starts_with("USB\\ROOT_HUB") {
                return Some(id);
            }
            if upper.starts_with("PCI\\") || upper == "HTREE\\ROOT\\0" {
                break;
            }
        }
        current = parent_devnode(current)?;
    }
    None
}

/// High-resolution Windows monotonic performance counter value (`QueryPerformanceCounter`).
pub(crate) fn qpc_now() -> u64 {
    let mut counter: i64 = 0;
    // SAFETY: `counter` is a valid out pointer.
    let _ = unsafe { QueryPerformanceCounter(&raw mut counter) };
    counter.max(0) as u64
}
