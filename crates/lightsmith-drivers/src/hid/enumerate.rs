// SPDX-License-Identifier: GPL-3.0-or-later
//! HID enumeration through hidapi plus devnode-based merging (design D2). Opens no handles
//! beyond what hidapi's own enumeration needs.

use std::collections::BTreeMap;

use lightsmith_core::{DeviceId, Error, Result, discriminator_from};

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

/// Enumerate and merge all present HID interfaces into candidates with stable ids.
pub(crate) fn scan() -> Result<Vec<HidCandidate>> {
    let api = hidapi::HidApi::new().map_err(|e| {
        Error::device_io(format!("HID enumeration failed: {e}")).with_hint(
            "Windows HID enumeration failed; check the Windows event log for driver problems",
        )
    })?;
    let raws: Vec<RawInterface> = api
        .device_list()
        .map(|d| RawInterface {
            vid: d.vendor_id(),
            pid: d.product_id(),
            serial: d.serial_number().map(str::to_owned),
            manufacturer: d.manufacturer_string().map(str::to_owned),
            product: d.product_string().map(str::to_owned),
            iface: HidInterface {
                path: d.path().to_string_lossy().into_owned(),
                interface_number: d.interface_number(),
                usage_page: d.usage_page(),
                usage: d.usage(),
            },
        })
        .collect();
    Ok(merge(raws))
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
        let (key, devinst) = match physical {
            Some((dn, id)) => (id.to_ascii_uppercase(), Some(dn)),
            None => (raw.iface.path.to_ascii_uppercase(), None),
        };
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
            group.serial = usable_serial(raw.serial.as_deref());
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
        let location = location_path
            .clone()
            .unwrap_or_else(|| g.instance_id.clone());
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
