// SPDX-License-Identifier: GPL-3.0-or-later
//! HID enumeration through hidapi plus devnode-based merging (design D2). Opens no handles
//! beyond what hidapi's own enumeration needs.

use std::collections::BTreeMap;

use orlum_core::{DeviceId, Error, Result, discriminator_from};
use windows::Win32::Devices::HumanInterfaceDevice::{
    HIDP_BUTTON_CAPS, HIDP_CAPS, HIDP_REPORT_TYPE, HIDP_STATUS_SUCCESS, HIDP_VALUE_CAPS,
    HidD_FreePreparsedData, HidD_GetPreparsedData, HidP_Feature, HidP_GetButtonCaps, HidP_GetCaps,
    HidP_GetValueCaps, HidP_Input, HidP_Output, PHIDP_PREPARSED_DATA,
};
use windows::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows::core::PCWSTR;

use super::devnode;
use super::{HidCandidate, HidInterface};

struct RawInterface {
    vid: u16,
    pid: u16,
    serial: Option<String>,
    manufacturer: Option<String>,
    product: Option<String>,
    iface: HidInterface,
}

/// Trimmed serial, or `None` when empty, whitespace-only or all zeros.
pub(crate) fn usable_serial(raw: Option<&str>) -> Option<String> {
    let s = raw?.trim();
    if s.is_empty() || s.chars().all(|c| c == '0') {
        return None;
    }
    Some(s.to_owned())
}

/// The serial to identify a device by: `live`, or the one in its USB instance id when `live` is
/// only a part of that. Some firmware drops a packet of its string descriptor now and then (MSI
/// `0db0:0076` answers `240920A2` for `7E59240920A2`), and the device must keep its id.
fn settled_serial(live: String, instance_id: &str) -> String {
    match instance_id.rsplit_once('\\') {
        // An `&` marks an id that Windows made up, not a serial.
        Some((bus, whole))
            if bus.to_ascii_uppercase().starts_with("USB\\")
                && !whole.contains('&')
                && whole.len() > live.len()
                && whole.contains(&live) =>
        {
            whole.to_owned()
        }
        _ => live,
    }
}

/// Enumerate and merge all present HID interfaces into candidates with stable ids.
pub(crate) fn scan() -> Result<Vec<HidCandidate>> {
    let api =
        hidapi::HidApi::new().map_err(|e| {
            Error::device_io("HID enumeration failed").with_source(e).with_hint(
            "Windows HID enumeration failed; check the Windows event log for driver problems",
        )
        })?;
    let raws: Vec<RawInterface> = api
        .device_list()
        .map(|d| {
            let path = d.path().to_string_lossy().into_owned();
            let reports = query_reports_passive(&path);
            RawInterface {
                vid: d.vendor_id(),
                pid: d.product_id(),
                serial: d.serial_number().map(str::to_owned),
                manufacturer: d.manufacturer_string().map(str::to_owned),
                product: d.product_string().map(str::to_owned),
                iface: HidInterface {
                    path,
                    interface_number: d.interface_number(),
                    usage_page: d.usage_page(),
                    usage: d.usage(),
                    input_reports: reports.input,
                    output_reports: reports.output,
                    feature_reports: reports.feature,
                },
            }
        })
        .collect();
    Ok(merge(raws))
}

#[derive(Default)]
struct PassiveReports {
    input: Vec<(u8, usize)>,
    output: Vec<(u8, usize)>,
    feature: Vec<(u8, usize)>,
}

struct QueryHandle(HANDLE);

impl QueryHandle {
    /// Open a HID collection with zero access rights (query-only, no I/O).
    fn open_zero_access(path: &str) -> Option<Self> {
        let wide: Vec<u16> = path.encode_utf16().chain(Some(0)).collect();
        // SAFETY: `wide` is a NUL-terminated UTF-16 path alive for the call; `dwDesiredAccess = 0`
        // requests query-only metadata access without opening the device for I/O.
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
        // SAFETY: `self.0` is a valid handle returned by `CreateFileW`, closed once.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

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

/// Passively read declared `(report_id, byte_len)` pairs for input, output and feature reports from
/// OS-cached preparsed data. Returns empty lists if the collection cannot be queried.
fn query_reports_passive(path: &str) -> PassiveReports {
    let Some(handle) = QueryHandle::open_zero_access(path) else {
        return PassiveReports::default();
    };
    let Some(pp) = PreparsedGuard::load(&handle) else {
        return PassiveReports::default();
    };
    let mut caps = HIDP_CAPS::default();
    // SAFETY: `pp.0` is valid preparsed data and `caps` is a valid out pointer.
    if unsafe { HidP_GetCaps(pp.0, &raw mut caps) } != HIDP_STATUS_SUCCESS {
        return PassiveReports::default();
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
    PassiveReports {
        input,
        output,
        feature,
    }
}

fn extract_reports(
    pp: PHIDP_PREPARSED_DATA,
    kind: HIDP_REPORT_TYPE,
    num_buttons: u16,
    num_values: u16,
    max_byte_len: usize,
) -> Vec<(u8, usize)> {
    if max_byte_len == 0 && num_buttons == 0 && num_values == 0 {
        return Vec::new();
    }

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
        return if max_byte_len > 0 {
            vec![(0, max_byte_len)]
        } else {
            Vec::new()
        };
    }

    // When a single report ID exists in this collection for this direction, Windows'
    // `HIDP_CAPS.*ReportByteLength` includes any trailing constant padding bits verbatim.
    if bits_by_id.len() == 1 && max_byte_len > 0 {
        let (&id, _) = bits_by_id.iter().next().expect("non-empty map");
        return vec![(id, max_byte_len)];
    }

    bits_by_id
        .into_iter()
        .map(|(id, bits)| {
            let mut bytes = (bits.div_ceil(8) as usize) + 1;
            if max_byte_len > 0 && bytes > max_byte_len {
                bytes = max_byte_len;
            }
            (id, bytes)
        })
        .collect()
}

struct Group {
    vid: u16,
    pid: u16,
    instance_id: String,
    devinst: Option<devnode::DevInst>,
    serial: Option<String>,
    manufacturer: Option<String>,
    product: Option<String>,
    interfaces: Vec<HidInterface>,
}

fn merge(raws: Vec<RawInterface>) -> Vec<HidCandidate> {
    // Group key: physical-device instance id (fallback: the interface path itself).
    let mut groups: BTreeMap<String, Group> = BTreeMap::new();
    for raw in raws {
        let physical = devnode::interface_instance_id(&raw.iface.path)
            .and_then(|id| devnode::locate(&id))
            .and_then(devnode::physical_device);
        let (instance_id, devinst) = match physical {
            Some((dn, id)) => (id, Some(dn)),
            None => (raw.iface.path.clone(), None),
        };
        let key = instance_id.to_ascii_uppercase();
        let group = groups.entry(key.clone()).or_insert_with(|| Group {
            vid: raw.vid,
            pid: raw.pid,
            instance_id: key,
            devinst,
            serial: None,
            manufacturer: None,
            product: None,
            interfaces: Vec::new(),
        });
        if group.serial.is_none() {
            group.serial =
                usable_serial(raw.serial.as_deref()).map(|live| settled_serial(live, &instance_id));
        }
        if group.manufacturer.is_none() {
            group.manufacturer = raw.manufacturer.filter(|s| !s.trim().is_empty());
        }
        if group.product.is_none() {
            group.product = raw.product.filter(|s| !s.trim().is_empty());
        }
        group.interfaces.push(raw.iface);
    }

    let computer_container = devnode::root().and_then(devnode::container_id);

    // (vid, pid, discriminator) -> [(location sort key, candidate)]
    let mut by_disc: BTreeMap<(u16, u16, String), Vec<(String, HidCandidate)>> = BTreeMap::new();
    for (_, mut g) in groups {
        g.interfaces.sort_by(|a, b| {
            (a.interface_number, a.usage_page, a.usage, &a.path).cmp(&(
                b.interface_number,
                b.usage_page,
                b.usage,
                &b.path,
            ))
        });
        let location_path = g
            .devinst
            .and_then(|dn| devnode::location_paths(dn).into_iter().next());
        let container = g
            .devinst
            .and_then(devnode::container_id)
            .filter(|c| Some(c) != computer_container.as_ref());
        let location = location_path.unwrap_or_else(|| g.instance_id.clone());
        let disc_input = g
            .serial
            .clone()
            .or(container)
            .unwrap_or_else(|| location.clone());
        let disc = discriminator_from(disc_input.as_bytes());
        let id = match DeviceId::new("hid", g.vid, g.pid, disc.clone()) {
            Ok(id) => id,
            Err(error) => {
                tracing::warn!(%error, instance_id = %g.instance_id, "skipping HID device with invalid id");
                continue;
            }
        };
        let cand = HidCandidate {
            id,
            vid: g.vid,
            pid: g.pid,
            manufacturer: g.manufacturer,
            product: g.product,
            serial: g.serial,
            instance_id: g.instance_id,
            location: location.clone(),
            interfaces: g.interfaces,
        };
        by_disc
            .entry((g.vid, g.pid, disc))
            .or_default()
            .push((location, cand));
    }

    let mut out = Vec::new();
    for (_, mut siblings) in by_disc {
        siblings.sort_by(|a, b| (&a.0, &a.1.instance_id).cmp(&(&b.0, &b.1.instance_id)));
        for (n, (_, mut cand)) in siblings.into_iter().enumerate() {
            if n > 0 {
                match cand.id.clone().with_ordinal(n as u32 + 1) {
                    Ok(id) => cand.id = id,
                    Err(_) => continue,
                }
            }
            out.push(cand);
        }
    }
    out.sort_by_key(|c| c.id.to_string());
    out
}

#[cfg(test)]
mod tests {
    use super::settled_serial;

    #[test]
    fn a_serial_that_was_read_in_part_is_completed_from_the_instance_id() {
        let settle = |live: &str, id: &str| settled_serial(live.to_owned(), id);
        let msi = r"USB\VID_0DB0&PID_0076\7E59240920A2";
        assert_eq!(settle("240920A2", msi), "7E59240920A2");
        assert_eq!(settle("7E592409", msi), "7E59240920A2");
        assert_eq!(settle("7E59240920A2", msi), "7E59240920A2");
    }

    #[test]
    fn any_other_serial_stays_as_the_device_reports_it() {
        for (live, id) in [
            ("12345678", r"USB\VID_0DB0&PID_0076\7E59240920A2"),
            // Made up by Windows: no serial to compare with.
            ("308493AA", r"USB\VID_0DB0&PID_CD0E\A&308493AA&0&17"),
            ("240920A2", r"BTHLE\DEV_7E59\7E59240920A2"),
            ("A2", "no instance id"),
        ] {
            assert_eq!(settled_serial(live.to_owned(), id), live);
        }
    }
}
