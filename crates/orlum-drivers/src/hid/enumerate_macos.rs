// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! HID enumeration on macOS (add-macos-app D9): hidapi's device list plus IORegistry
//! properties, merged into the same [`HidCandidate`] values the Windows enumeration produces.
//! Opens no device.
//!
//! # How macOS entries map onto [`HidInterface`]
//!
//! Windows has one device path per top-level collection. macOS has one `IOHIDDevice` per USB
//! interface, and hidapi lists it once per usage pair (`DeviceUsagePairs`), every time with
//! the same `DevSrvsID:<registry entry id>` path. Each such hidapi entry becomes one
//! [`HidInterface`]: its usage page and usage are the pair's, its path is the shared path, and
//! its report lists hold the reports of the interface's report descriptor whose top-level
//! collection is that pair (reports outside any collection go to every pair). So a driver
//! that matches on interface number, usage and declared reports sees what it sees on Windows,
//! and opening any pair opens the whole USB interface.
//!
//! # Grouping and ids
//!
//! The entries of one physical device are merged by the IORegistry `LocationID` (USB port
//! chain; also present on the built-in SPI keyboard and trackpad), keyed with the transport
//! and VID:PID. An entry without a location falls back to its serial, then to its own path.
//! The device id discriminator is the serial, else a hash of the location, with `#<n>` for
//! identical siblings, as on Windows.

use std::collections::BTreeMap;

use orlum_core::{DeviceId, Error, Result, discriminator_from};

use super::descriptor::{ReportDescriptor, ReportKind};
use super::{HidCandidate, HidInterface};

/// IORegistry properties of one `IOHIDDevice` (shared by all its usage pairs).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct RegistryProps {
    /// `LocationID` of the entry or its nearest ancestor (USB port chain).
    pub(crate) location_id: Option<u32>,
    /// `Transport` (`USB`, `Bluetooth`, `Bluetooth Low Energy`, `SPI`, `FIFO`, ...).
    pub(crate) transport: Option<String>,
    /// Raw `ReportDescriptor`.
    pub(crate) report_descriptor: Option<Vec<u8>>,
}

/// One `IOHIDDevice` as the hotplug poll sees it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ServiceKey {
    pub(crate) path: String,
    pub(crate) vid: u16,
    pub(crate) pid: u16,
}

/// One hidapi entry (one usage pair of one `IOHIDDevice`) with its registry properties.
#[derive(Debug, Clone)]
pub(crate) struct RawEntry {
    pub(crate) path: String,
    pub(crate) vid: u16,
    pub(crate) pid: u16,
    pub(crate) serial: Option<String>,
    pub(crate) manufacturer: Option<String>,
    pub(crate) product: Option<String>,
    pub(crate) interface_number: i32,
    pub(crate) usage_page: u16,
    pub(crate) usage: u16,
    pub(crate) registry: RegistryProps,
}

/// Trimmed serial, or `None` when empty, whitespace-only or all zeros. The same rule as
/// `enumerate::usable_serial` (a Windows-only file), duplicated here.
fn usable_serial(raw: Option<&str>) -> Option<String> {
    let s = raw?.trim();
    if s.is_empty() || s.chars().all(|c| c == '0') {
        return None;
    }
    Some(s.to_owned())
}

/// The registry entry id in a hidapi macOS path (`DevSrvsID:<id>`).
pub(crate) fn entry_id(path: &str) -> Option<u64> {
    path.strip_prefix("DevSrvsID:")?.parse().ok()
}

/// Enumerate and merge all present HID devices into candidates with stable ids.
pub(crate) fn scan() -> Result<Vec<HidCandidate>> {
    let listed = super::hidapi_macos::with_api(|api| {
        api.refresh_devices().map_err(|e| {
            Error::device_io("HID enumeration failed")
                .with_source(e)
                .with_hint("macOS HID enumeration failed; check Console.app for IOHIDFamily errors")
        })?;
        Ok(api
            .device_list()
            .map(|d| RawEntry {
                path: d.path().to_string_lossy().into_owned(),
                vid: d.vendor_id(),
                pid: d.product_id(),
                serial: d.serial_number().map(str::to_owned),
                manufacturer: d.manufacturer_string().map(str::to_owned),
                product: d.product_string().map(str::to_owned),
                interface_number: d.interface_number(),
                usage_page: d.usage_page(),
                usage: d.usage(),
                registry: RegistryProps::default(),
            })
            .collect::<Vec<_>>())
    })?;
    // Registry reads need no hidapi state; do them here, once per IOHIDDevice.
    let mut props: BTreeMap<String, RegistryProps> = BTreeMap::new();
    let raws = listed
        .into_iter()
        .map(|mut raw| {
            raw.registry = props
                .entry(raw.path.clone())
                .or_insert_with(|| {
                    entry_id(&raw.path)
                        .and_then(super::iokit::registry_props)
                        .unwrap_or_default()
                })
                .clone();
            raw
        })
        .collect();
    Ok(merge(raws))
}

/// Declared `(report_id, byte_len)` lists (length including the report-id byte) of the
/// reports of `desc` in the top-level collection `(page, usage)`.
pub(crate) fn reports_for(desc: &ReportDescriptor, page: u16, usage: u16) -> [Vec<(u8, usize)>; 3] {
    let list = |kind: ReportKind| {
        let mut out: Vec<(u8, usize)> = desc
            .reports_of(kind)
            .filter(|r| {
                r.collections
                    .first()
                    .is_none_or(|&top| top == (page, usage))
            })
            .map(|r| (r.id, 1 + r.byte_len()))
            .collect();
        out.sort_unstable();
        out
    };
    [
        list(ReportKind::Input),
        list(ReportKind::Output),
        list(ReportKind::Feature),
    ]
}

/// `(grouping key, location)` of an entry: by `LocationID`, else serial, else path.
fn placement(raw: &RawEntry) -> (String, String) {
    let transport = raw
        .registry
        .transport
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map_or_else(
            || "hid".to_owned(),
            |t| t.to_ascii_lowercase().replace(' ', "-"),
        );
    let location = if let Some(loc) = raw.registry.location_id.filter(|&l| l != 0) {
        format!("{transport}@{loc:08x}")
    } else if let Some(serial) = usable_serial(raw.serial.as_deref()) {
        format!("{transport}:{serial}")
    } else {
        return (raw.path.clone(), raw.path.clone());
    };
    (
        format!("{:04x}:{:04x}@{location}", raw.vid, raw.pid),
        location,
    )
}

struct Group {
    vid: u16,
    pid: u16,
    location: String,
    serial: Option<String>,
    manufacturer: Option<String>,
    product: Option<String>,
    interfaces: Vec<HidInterface>,
}

/// Merge hidapi entries into candidates (pure; the unit tests feed it recorded data).
pub(crate) fn merge(raws: Vec<RawEntry>) -> Vec<HidCandidate> {
    let mut parsed: BTreeMap<String, ReportDescriptor> = BTreeMap::new();
    let mut groups: BTreeMap<String, Group> = BTreeMap::new();
    for raw in raws {
        let (key, location) = placement(&raw);
        let desc = parsed.entry(raw.path.clone()).or_insert_with(|| {
            raw.registry
                .report_descriptor
                .as_deref()
                .map_or_else(ReportDescriptor::default, ReportDescriptor::parse)
        });
        let [input_reports, output_reports, feature_reports] =
            reports_for(desc, raw.usage_page, raw.usage);
        let group = groups.entry(key).or_insert_with(|| Group {
            vid: raw.vid,
            pid: raw.pid,
            location,
            serial: None,
            manufacturer: None,
            product: None,
            interfaces: Vec::new(),
        });
        if group.serial.is_none() {
            group.serial = usable_serial(raw.serial.as_deref());
        }
        if group.manufacturer.is_none() {
            group.manufacturer = raw.manufacturer.filter(|s| !s.trim().is_empty());
        }
        if group.product.is_none() {
            group.product = raw.product.filter(|s| !s.trim().is_empty());
        }
        let iface = HidInterface {
            path: raw.path,
            interface_number: raw.interface_number,
            usage_page: raw.usage_page,
            usage: raw.usage,
            input_reports,
            output_reports,
            feature_reports,
        };
        if !group.interfaces.contains(&iface) {
            group.interfaces.push(iface);
        }
    }

    // (vid, pid, discriminator) -> candidates, ordered by location then grouping key.
    let mut by_disc: BTreeMap<(u16, u16, String), Vec<HidCandidate>> = BTreeMap::new();
    for (key, mut g) in groups {
        g.interfaces.sort_by(|a, b| {
            (a.interface_number, a.usage_page, a.usage, &a.path).cmp(&(
                b.interface_number,
                b.usage_page,
                b.usage,
                &b.path,
            ))
        });
        let disc_input = g.serial.clone().unwrap_or_else(|| g.location.clone());
        let disc = discriminator_from(disc_input.as_bytes());
        let id = match DeviceId::new("hid", g.vid, g.pid, disc.clone()) {
            Ok(id) => id,
            Err(error) => {
                tracing::warn!(bus = "hid", %error, key = %key, "skipping HID device with invalid id");
                continue;
            }
        };
        by_disc
            .entry((g.vid, g.pid, disc))
            .or_default()
            .push(HidCandidate {
                id,
                vid: g.vid,
                pid: g.pid,
                manufacturer: g.manufacturer,
                product: g.product,
                serial: g.serial,
                instance_id: key,
                location: g.location,
                interfaces: g.interfaces,
            });
    }

    let mut out = Vec::new();
    for (_, mut siblings) in by_disc {
        siblings.sort_by(|a, b| (&a.location, &a.instance_id).cmp(&(&b.location, &b.instance_id)));
        for (n, mut cand) in siblings.into_iter().enumerate() {
            if n > 0 {
                let Some(ordinal) = n.checked_add(1).and_then(|o| u32::try_from(o).ok()) else {
                    continue;
                };
                match cand.id.clone().with_ordinal(ordinal) {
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
    use super::{RawEntry, RegistryProps, entry_id, merge, reports_for};
    use crate::hid::descriptor::ReportDescriptor;

    /// A keyboard interface: boot keyboard (no report id) is not used; this one has two
    /// top-level collections, keyboard (1:6, input id 1 of 8 bytes, output id 1 of 1 byte)
    /// and a vendor page (0xFF60:0x61, input and output id 2 of 32 bytes), like a VIA
    /// keyboard's interfaces would if they shared one USB interface.
    const TWO_COLLECTIONS: &[u8] = &[
        0x05, 0x01, 0x09, 0x06, 0xA1,
        0x01, // Usage Page (Generic Desktop), Usage (Keyboard), Collection (Application)
        0x85, 0x01, // Report ID 1
        0x05, 0x07, 0x19, 0xE0, 0x29, 0xE7, 0x15, 0x00, 0x25, 0x01, 0x75, 0x01, 0x95, 0x08, 0x81,
        0x02, // Input: 8 modifier bits
        0x95, 0x07, 0x75, 0x08, 0x26, 0xFF, 0x00, 0x05, 0x07, 0x19, 0x00, 0x29, 0xFF, 0x81,
        0x00, // Input: 7 key bytes
        0x05, 0x08, 0x19, 0x01, 0x29, 0x05, 0x95, 0x05, 0x75, 0x01, 0x91,
        0x02, // Output: 5 LEDs
        0x95, 0x01, 0x75, 0x03, 0x91, 0x01, // Output: 3 padding bits
        0xC0, // End Collection
        0x06, 0x60, 0xFF, 0x09, 0x61, 0xA1,
        0x01, // Usage Page (0xFF60), Usage (0x61), Collection
        0x85, 0x02, // Report ID 2
        0x09, 0x62, 0x15, 0x00, 0x26, 0xFF, 0x00, 0x95, 0x20, 0x75, 0x08, 0x81,
        0x02, // Input 32
        0x09, 0x63, 0x95, 0x20, 0x75, 0x08, 0x91, 0x02, // Output 32
        0xC0,
    ];

    /// A lighting interface without report ids: feature report of 64 bytes.
    const NO_REPORT_IDS: &[u8] = &[
        0x06, 0x00, 0xFF, 0x09, 0x01, 0xA1, 0x01, 0x09, 0x02, 0x15, 0x00, 0x26, 0xFF, 0x00, 0x75,
        0x08, 0x95, 0x40, 0xB1, 0x02, 0xC0,
    ];

    #[expect(clippy::too_many_arguments, reason = "test fixture builder")]
    fn entry(
        path: &str,
        vid: u16,
        pid: u16,
        serial: Option<&str>,
        interface_number: i32,
        (usage_page, usage): (u16, u16),
        location_id: Option<u32>,
        descriptor: &[u8],
    ) -> RawEntry {
        RawEntry {
            path: path.to_owned(),
            vid,
            pid,
            serial: serial.map(str::to_owned),
            manufacturer: Some("Maker".to_owned()),
            product: Some("Thing".to_owned()),
            interface_number,
            usage_page,
            usage,
            registry: RegistryProps {
                location_id,
                transport: Some("USB".to_owned()),
                report_descriptor: Some(descriptor.to_vec()),
            },
        }
    }

    #[test]
    fn paths_carry_the_registry_entry_id() {
        assert_eq!(entry_id("DevSrvsID:4294971423"), Some(4_294_971_423));
        assert_eq!(entry_id("IOService:/AppleARMPE/..."), None);
        assert_eq!(entry_id("DevSrvsID:x"), None);
    }

    #[test]
    fn reports_are_split_by_top_level_collection() {
        let desc = ReportDescriptor::parse(TWO_COLLECTIONS);
        let [input, output, feature] = reports_for(&desc, 0x01, 0x06);
        assert_eq!(input, vec![(1, 9)]);
        assert_eq!(output, vec![(1, 2)]);
        assert!(feature.is_empty());
        let [input, output, feature] = reports_for(&desc, 0xFF60, 0x61);
        assert_eq!(input, vec![(2, 33)]);
        assert_eq!(output, vec![(2, 33)]);
        assert!(feature.is_empty());
        // A pair the descriptor does not declare gets no reports.
        assert_eq!(reports_for(&desc, 0x0C, 0x01), [vec![], vec![], vec![]]);
    }

    #[test]
    fn a_descriptor_without_report_ids_counts_the_zero_id_byte() {
        let desc = ReportDescriptor::parse(NO_REPORT_IDS);
        let [input, output, feature] = reports_for(&desc, 0xFF00, 0x01);
        assert!(input.is_empty() && output.is_empty());
        assert_eq!(feature, vec![(0, 65)]);
    }

    #[test]
    fn usb_interfaces_of_one_device_merge_by_location() {
        let loc = Some(0x1410_0000);
        let raws = vec![
            // Interface 0: one IOHIDDevice with two usage pairs (two hidapi entries).
            entry(
                "DevSrvsID:100",
                0x3434,
                0x0121,
                None,
                0,
                (0x01, 0x06),
                loc,
                TWO_COLLECTIONS,
            ),
            entry(
                "DevSrvsID:100",
                0x3434,
                0x0121,
                None,
                0,
                (0xFF60, 0x61),
                loc,
                TWO_COLLECTIONS,
            ),
            // Interface 1: lighting.
            entry(
                "DevSrvsID:101",
                0x3434,
                0x0121,
                None,
                1,
                (0xFF00, 0x01),
                loc,
                NO_REPORT_IDS,
            ),
            // Another device on another port.
            entry(
                "DevSrvsID:200",
                0x1234,
                0x5678,
                None,
                0,
                (0xFF00, 0x01),
                Some(0x1420_0000),
                NO_REPORT_IDS,
            ),
        ];
        let out = merge(raws);
        assert_eq!(out.len(), 2);
        let kb = out.iter().find(|c| c.vid == 0x3434).unwrap();
        assert_eq!(kb.location, "usb@14100000");
        assert_eq!(kb.instance_id, "3434:0121@usb@14100000");
        assert_eq!(kb.interfaces.len(), 3);
        let via = kb
            .interfaces
            .iter()
            .find(|i| i.usage_page == 0xFF60)
            .unwrap();
        assert_eq!(via.path, "DevSrvsID:100");
        assert!(via.has_input_report(2, 33) && via.has_output_report(2, 33));
        assert!(!via.has_input_report(1, 9));
        let light = kb
            .interfaces
            .iter()
            .find(|i| i.interface_number == 1)
            .unwrap();
        assert_eq!(light.feature_reports, vec![(0, 65)]);
        // No serial: the discriminator is a hash of the location.
        let expected = orlum_core::discriminator_from(b"usb@14100000");
        assert_eq!(kb.id.to_string(), format!("hid:3434:0121:{expected}"));
    }

    #[test]
    fn a_serial_is_the_discriminator_wherever_the_device_is_plugged() {
        let a = merge(vec![entry(
            "DevSrvsID:1",
            0x1b1c,
            0x0c1c,
            Some(" ABC123 "),
            0,
            (0xFF42, 1),
            Some(0x1410_0000),
            NO_REPORT_IDS,
        )]);
        let b = merge(vec![entry(
            "DevSrvsID:9",
            0x1b1c,
            0x0c1c,
            Some("ABC123"),
            0,
            (0xFF42, 1),
            Some(0x0210_0000),
            NO_REPORT_IDS,
        )]);
        assert_eq!(a[0].id.to_string(), "hid:1b1c:0c1c:ABC123");
        assert_eq!(a[0].id, b[0].id);
        assert_eq!(a[0].serial.as_deref(), Some("ABC123"));
    }

    #[test]
    fn identical_siblings_get_ordinals_in_location_order() {
        // Same serial on two devices (cheap controllers share one): ordinals by location.
        let out = merge(vec![
            entry(
                "DevSrvsID:2",
                0x0db0,
                0x0076,
                Some("SAME"),
                0,
                (0x0001, 0),
                Some(0x1420_0000),
                NO_REPORT_IDS,
            ),
            entry(
                "DevSrvsID:1",
                0x0db0,
                0x0076,
                Some("SAME"),
                0,
                (0x0001, 0),
                Some(0x1410_0000),
                NO_REPORT_IDS,
            ),
        ]);
        let ids: Vec<(String, String)> = out
            .iter()
            .map(|c| (c.id.to_string(), c.location.clone()))
            .collect();
        assert_eq!(
            ids,
            vec![
                ("hid:0db0:0076:SAME".to_owned(), "usb@14100000".to_owned()),
                ("hid:0db0:0076:SAME#2".to_owned(), "usb@14200000".to_owned()),
            ]
        );
    }

    #[test]
    fn entries_without_a_location_group_by_serial_then_path() {
        let mut bt = entry(
            "DevSrvsID:7",
            0x046d,
            0xb023,
            Some("AA-BB-CC"),
            -1,
            (0xFF43, 0x0202),
            None,
            NO_REPORT_IDS,
        );
        bt.registry.transport = Some("Bluetooth Low Energy".to_owned());
        let mut bt2 = bt.clone();
        bt2.path = "DevSrvsID:8".to_owned();
        bt2.usage = 0x0204;
        let lonely = entry(
            "DevSrvsID:9",
            0x05ac,
            0x0001,
            Some("000000"),
            -1,
            (0x0C, 0x01),
            Some(0),
            NO_REPORT_IDS,
        );
        let out = merge(vec![bt, bt2, lonely]);
        assert_eq!(out.len(), 2);
        let mouse = out.iter().find(|c| c.vid == 0x046d).unwrap();
        assert_eq!(mouse.interfaces.len(), 2);
        assert_eq!(mouse.location, "bluetooth-low-energy:AA-BB-CC");
        // LocationID 0 and an all-zero serial: the path is the only key left.
        let headset = out.iter().find(|c| c.vid == 0x05ac).unwrap();
        assert_eq!(headset.location, "DevSrvsID:9");
        assert_eq!(headset.instance_id, "DevSrvsID:9");
        assert!(headset.serial.is_none());
    }

    #[test]
    fn a_pair_listed_twice_is_one_interface() {
        let e = entry(
            "DevSrvsID:3",
            1,
            2,
            None,
            0,
            (0xFF00, 1),
            Some(5),
            NO_REPORT_IDS,
        );
        let out = merge(vec![e.clone(), e]);
        assert_eq!(out[0].interfaces.len(), 1);
    }

    /// Prints what this Mac lists (read-only; opens nothing). Run with `--ignored --nocapture`.
    #[test]
    #[ignore = "lists the HID devices of the machine it runs on"]
    fn list_this_mac() {
        for c in super::scan().unwrap() {
            println!("{} at {} ({:?})", c.id, c.location, c.product);
            for i in &c.interfaces {
                println!(
                    "  {} if={} {:04x}:{:04x} in={:?} out={:?} feat={:?}",
                    i.path,
                    i.interface_number,
                    i.usage_page,
                    i.usage,
                    i.input_reports,
                    i.output_reports,
                    i.feature_reports
                );
            }
        }
    }
}
