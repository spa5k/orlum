// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Passive USB/HID device enumeration orchestration (design D2, D3).
//!
//! Enumeration is Level 0 (passive): it reads only OS-cached descriptors and properties and
//! never issues any GET/SET report or USB control request to the device.

#![forbid(unsafe_code)]

use orlum_core::{Error, Result};

use crate::model::{
    DeviceDescriptorInfo, DeviceEnumerateDoc, DeviceSelection, DeviceSummaryEntry, DriverBinding,
    EnumerateSummary, HostInfo, InterfaceInfo, InterfaceSummary, OrlumInfo, RedactionRecord,
    ToolMeta, UsbInfo, hex4, is_vendor_usage_page,
};
use crate::redact::{HostIdentity, LocalSecrets, Redactor};

/// Raw (pre-redaction) device description returned by an OS enumerator or test double.
///
/// Never serialized directly to disk or stdout; always passed through [`redact_device`].
#[derive(Debug, Clone)]
pub struct RawEnumeratedDevice {
    pub id: String,
    pub bus: String,
    pub vid: u16,
    pub pid: u16,
    pub manufacturer: Option<String>,
    pub product: Option<String>,
    pub serial: Option<String>,
    pub bcd_device: Option<String>,
    pub usb_class: Option<u8>,
    pub usb_speed: Option<String>,
    pub port_chain: Option<String>,
    pub container_id: Option<String>,
    pub instance_id: String,
    pub driver: DriverBinding,
    pub interfaces: Vec<InterfaceInfo>,
    pub orlum: OrlumInfo,
    pub lamparray: bool,
    /// Per-collection OS interface paths (local only; used by probe/replay, never serialized).
    pub collection_paths: Vec<RawCollectionPath>,
}

/// Local-only mapping from an interface/collection to its OS device path.
#[derive(Debug, Clone)]
pub struct RawCollectionPath {
    pub interface_number: i32,
    pub usage_page: u16,
    pub usage: u16,
    pub path: String,
}

/// Passive device enumerator interface (real Windows backend or injected fake).
pub trait DeviceEnumerator {
    fn host_info(&self) -> HostInfo;
    fn scan_raw(&self) -> Result<Vec<RawEnumeratedDevice>>;
}

/// Real OS passive enumerator (Windows CfgMgr32 + zero-access HidD/HidP; empty on non-Windows).
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemEnumerator;

impl DeviceEnumerator for SystemEnumerator {
    fn host_info(&self) -> HostInfo {
        #[cfg(windows)]
        {
            crate::enumerate_win::host_info()
        }
        #[cfg(not(windows))]
        {
            HostInfo {
                os: std::env::consts::OS.to_owned(),
                arch: normalize_arch(std::env::consts::ARCH),
            }
        }
    }

    fn scan_raw(&self) -> Result<Vec<RawEnumeratedDevice>> {
        #[cfg(windows)]
        {
            crate::enumerate_win::scan_raw()
        }
        #[cfg(not(windows))]
        {
            Ok(Vec::new())
        }
    }
}

/// Map Rust target arch names to short display names (`x64`, `arm64`, `x86`).
pub fn normalize_arch(arch: &str) -> String {
    match arch {
        "x86_64" => "x64".to_owned(),
        "aarch64" => "arm64".to_owned(),
        "x86" => "x86".to_owned(),
        other => other.to_owned(),
    }
}

/// Redact one raw enumerated device into an `orlum.support.v1` document plus its local secrets.
pub fn redact_device(
    raw: &RawEnumeratedDevice,
    host: HostInfo,
    redactor: &mut Redactor,
) -> (DeviceEnumerateDoc, LocalSecrets) {
    let mut secrets = LocalSecrets::default();
    let mut redactions: Vec<RedactionRecord> = Vec::new();

    if let Some(ref c) = raw.container_id {
        secrets.add_container_id(c.clone());
    }
    secrets.add_instance_id(raw.instance_id.clone());

    let serial = raw.serial.as_ref().map(|s| {
        secrets.add_serial(s.clone());
        redactions.push(RedactionRecord {
            field: "device.serial".to_owned(),
            rule: "serial".to_owned(),
        });
        redactor.redact_identifier("serial", s)
    });

    let port_chain = raw.port_chain.as_ref().map(|p| {
        secrets.add_port_chain(p.clone());
        redactions.push(RedactionRecord {
            field: "device.usb.port_chain".to_owned(),
            rule: "port_chain".to_owned(),
        });
        redactor.redact_identifier("port_chain", p)
    });

    let device_id = redact_device_id(
        &raw.id,
        raw.serial.as_deref(),
        redactor,
        Some(&mut redactions),
    );

    let mut interfaces = raw.interfaces.clone();
    interfaces.sort_by_key(|i| i.number);
    for iface in &mut interfaces {
        iface.collections.sort_by(|a, b| {
            (a.usage_page.as_str(), a.usage.as_str())
                .cmp(&(b.usage_page.as_str(), b.usage.as_str()))
        });
        for c in &mut iface.collections {
            c.reports.input.sort();
            c.reports.output.sort();
            c.reports.feature.sort();
        }
    }

    let vendor_interfaces = interfaces
        .iter()
        .any(|i| i.collections.iter().any(|c| c.vendor_defined));

    redactions.sort();

    let doc = DeviceEnumerateDoc {
        tool: ToolMeta::current(),
        host,
        device: DeviceDescriptorInfo {
            id: device_id,
            bus: raw.bus.clone(),
            vid: hex4(raw.vid),
            pid: hex4(raw.pid),
            manufacturer: raw.manufacturer.clone(),
            product: raw.product.clone(),
            serial,
            usb: UsbInfo {
                bcd_device: raw.bcd_device.clone(),
                class: raw.usb_class,
                speed: raw.usb_speed.clone(),
                port_chain,
            },
            driver: raw.driver.clone(),
        },
        interfaces,
        orlum: raw.orlum.clone(),
        vendor_interfaces,
        redactions,
    };
    (doc, secrets)
}

/// Enumerate all connected USB HID devices in summary form (no device argument).
pub fn enumerate_summary(enumerator: &dyn DeviceEnumerator) -> Result<EnumerateSummary> {
    let mut redactor = Redactor::ephemeral();
    let host = enumerator.host_info();
    let mut raws = enumerator.scan_raw()?;
    raws.sort_by(|a, b| (a.vid, a.pid, &a.id).cmp(&(b.vid, b.pid, &b.id)));

    let mut devices = Vec::with_capacity(raws.len());
    for raw in &raws {
        let serial = raw
            .serial
            .as_ref()
            .map(|s| redactor.redact_identifier("serial", s));
        let device_id = redact_device_id(&raw.id, raw.serial.as_deref(), &mut redactor, None);
        let mut ifaces = Vec::new();
        for iface in &raw.interfaces {
            for col in &iface.collections {
                ifaces.push(InterfaceSummary {
                    number: iface.number,
                    usage_page: col.usage_page.clone(),
                    usage: col.usage.clone(),
                    vendor_defined: col.vendor_defined,
                });
            }
        }
        ifaces.sort_by(|a, b| {
            (a.number, a.usage_page.as_str(), a.usage.as_str()).cmp(&(
                b.number,
                b.usage_page.as_str(),
                b.usage.as_str(),
            ))
        });
        let vendor_interfaces = ifaces.iter().any(|i| i.vendor_defined);
        devices.push(DeviceSummaryEntry {
            id: device_id,
            bus: raw.bus.clone(),
            vid: hex4(raw.vid),
            pid: hex4(raw.pid),
            manufacturer: raw.manufacturer.clone(),
            product: raw.product.clone(),
            serial_present: raw.serial.is_some(),
            serial,
            vendor_interfaces,
            lamparray: raw.lamparray,
            orlum: raw.orlum.clone(),
            interfaces: ifaces,
        });
    }

    Ok(EnumerateSummary {
        tool: ToolMeta::current(),
        host,
        devices,
    })
}

/// Find and passively enumerate one selected device, using `salt` for deterministic redaction.
pub fn enumerate_device_with_salt(
    enumerator: &dyn DeviceEnumerator,
    selection: &DeviceSelection,
    salt: Vec<u8>,
) -> Result<(DeviceEnumerateDoc, LocalSecrets, RawEnumeratedDevice)> {
    let host = enumerator.host_info();
    let raws = enumerator.scan_raw()?;
    let matched = find_matching_device(&raws, selection)?;
    let mut redactor = Redactor::new(salt, LocalSecrets::default(), HostIdentity::from_env());
    let (doc, secrets) = redact_device(matched, host, &mut redactor);
    Ok((doc, secrets, matched.clone()))
}

/// Find and passively enumerate one selected device with a fresh ephemeral redaction salt.
pub fn enumerate_device(
    enumerator: &dyn DeviceEnumerator,
    selection: &DeviceSelection,
) -> Result<DeviceEnumerateDoc> {
    let mut salt = vec![0u8; 32];
    fastrand::fill(&mut salt);
    let (doc, _, _) = enumerate_device_with_salt(enumerator, selection, salt)?;
    Ok(doc)
}

/// Locate the single device matching `selection`, or return `not_found`.
pub fn find_matching_device<'a>(
    raws: &'a [RawEnumeratedDevice],
    selection: &DeviceSelection,
) -> Result<&'a RawEnumeratedDevice> {
    match selection {
        DeviceSelection::VidPid { vid, pid } => raws
            .iter()
            .find(|d| d.vid == *vid && d.pid == *pid)
            .ok_or_else(|| {
                Error::not_found(format!(
                    "no connected USB HID device found with VID:PID {vid:04x}:{pid:04x}"
                ))
                .with_hint("Run `orlum support enumerate` to list all connected USB HID devices.")
            }),
        DeviceSelection::DeviceId(id) => raws
            .iter()
            .find(|d| d.id.eq_ignore_ascii_case(id))
            .ok_or_else(|| {
                Error::not_found(format!("no connected USB HID device found with id '{id}'"))
                    .with_hint(
                        "Run `orlum support enumerate` to list all connected USB HID devices.",
                    )
            }),
    }
}

/// Format an `EnumerateSummary` as a human-readable inventory table (same style as
/// `docs/hardware-inventory.md`).
pub fn render_summary_table(summary: &EnumerateSummary) -> String {
    if summary.devices.is_empty() {
        return "No USB HID devices found.\n".to_owned();
    }
    let mut out = String::new();
    let mut rows: Vec<(String, String, String, String, String)> = Vec::new();
    for d in &summary.devices {
        let vid_pid = format!("{}:{}", d.vid, d.pid);
        let name = match (&d.manufacturer, &d.product) {
            (Some(m), Some(p)) => format!("{m} / {p}"),
            (None, Some(p)) => p.clone(),
            (Some(m), None) => m.clone(),
            (None, None) => "(unnamed)".to_owned(),
        };
        let ifaces = d
            .interfaces
            .iter()
            .map(|i| format!("{}:{}/{}", i.number, i.usage_page, i.usage))
            .collect::<Vec<_>>()
            .join(", ");
        let vendor = if d.vendor_interfaces { "yes" } else { "no" };
        let known = match (&d.orlum.known, &d.orlum.driver) {
            (true, Some(drv)) => match d.orlum.status.as_deref() {
                Some("experimental") => format!("{drv} (experimental)"),
                _ => drv.clone(),
            },
            (true, None) => "yes".to_owned(),
            (false, _) => "no".to_owned(),
        };
        rows.push((vid_pid, name, vendor.to_owned(), known, ifaces));
    }

    let vp_w = rows.iter().map(|r| r.0.len()).max().unwrap_or(7).max(7);
    let name_w = rows.iter().map(|r| r.1.len()).max().unwrap_or(6).max(6);
    let drv_w = rows.iter().map(|r| r.3.len()).max().unwrap_or(6).max(6);

    use std::fmt::Write as _;
    let _ = writeln!(
        out,
        "{:<vp_w$}  {:<name_w$}  VENDOR  {:<drv_w$}  INTERFACES (iface:page/usage)",
        "VID:PID", "DEVICE", "DRIVER"
    );
    for (vp, name, vendor, known, ifaces) in rows {
        let _ = writeln!(
            out,
            "{vp:<vp_w$}  {name:<name_w$}  {vendor:<6}  {known:<drv_w$}  {ifaces}"
        );
    }
    out
}

/// Format a single `DeviceEnumerateDoc` for human terminal reading.
pub fn render_device_human(doc: &DeviceEnumerateDoc) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    let d = &doc.device;
    let title = match (&d.manufacturer, &d.product) {
        (Some(m), Some(p)) => format!("{m} / {p}"),
        (None, Some(p)) => p.clone(),
        (Some(m), None) => m.clone(),
        (None, None) => format!("{}:{}", d.vid, d.pid),
    };
    let _ = writeln!(out, "{title} ({}:{})", d.vid, d.pid);
    let _ = writeln!(out, "  id:         {}", d.id);
    let _ = writeln!(out, "  bus:        {}", d.bus);
    let _ = writeln!(
        out,
        "  serial:     {}",
        d.serial.as_deref().unwrap_or("none")
    );
    if let Some(ref bcd) = d.usb.bcd_device {
        let _ = writeln!(out, "  bcd_device: {bcd}");
    }
    if let Some(ref pc) = d.usb.port_chain {
        let _ = writeln!(out, "  port_chain: {pc}");
    }
    let _ = writeln!(
        out,
        "  driver:     service={} provider={} inf={}",
        d.driver.service.as_deref().unwrap_or("-"),
        d.driver.provider.as_deref().unwrap_or("-"),
        d.driver.inf.as_deref().unwrap_or("-")
    );
    let _ = writeln!(
        out,
        "  orlum: known={} driver={} status={}",
        doc.orlum.known,
        doc.orlum.driver.as_deref().unwrap_or("none"),
        doc.orlum.status.as_deref().unwrap_or("none")
    );
    let _ = writeln!(out, "  vendor_if:  {}", doc.vendor_interfaces);
    for iface in &doc.interfaces {
        let _ = writeln!(
            out,
            "  interface {} (class {:02x} subclass {:02x} protocol {:02x}):",
            iface.number, iface.class, iface.subclass, iface.protocol
        );
        for col in &iface.collections {
            let tag = if col.vendor_defined { " [vendor]" } else { "" };
            let _ = writeln!(out, "    collection {}/{}{tag}", col.usage_page, col.usage);
            if !col.reports.input.is_empty() {
                let _ = writeln!(out, "      input:   {}", fmt_reports(&col.reports.input));
            }
            if !col.reports.output.is_empty() {
                let _ = writeln!(out, "      output:  {}", fmt_reports(&col.reports.output));
            }
            if !col.reports.feature.is_empty() {
                let _ = writeln!(out, "      feature: {}", fmt_reports(&col.reports.feature));
            }
        }
    }
    if !doc.redactions.is_empty() {
        let _ = writeln!(out, "  redactions: {}", doc.redactions.len());
    }
    out
}

fn fmt_reports(reports: &[crate::model::ReportEntry]) -> String {
    reports
        .iter()
        .map(|r| format!("0x{:02x} ({} B)", r.id, r.bytes))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Helper used by Windows enumeration and analyzer to classify a usage page hex string.
pub fn is_vendor_page_str(usage_page_hex: &str) -> bool {
    u16::from_str_radix(usage_page_hex, 16).is_ok_and(is_vendor_usage_page)
}

/// Replace any case-insensitive occurrence of `raw_serial` inside an Orlum device id with the
/// session's deterministic `redacted:<8hex>` token.
fn redact_device_id(
    id: &str,
    raw_serial: Option<&str>,
    redactor: &mut Redactor,
    mut redactions: Option<&mut Vec<RedactionRecord>>,
) -> String {
    let Some(raw_serial) = raw_serial else {
        return id.to_owned();
    };
    if raw_serial.len() < 3 {
        return id.to_owned();
    }
    let lower_id = id.to_ascii_lowercase();
    let lower_serial = raw_serial.to_ascii_lowercase();
    if let Some(pos) = lower_id.find(&lower_serial) {
        let tok = redactor.token_for("serial", raw_serial);
        if let Some(list) = redactions.as_mut() {
            list.push(RedactionRecord {
                field: "device.id".to_owned(),
                rule: "serial".to_owned(),
            });
        }
        let mut out = String::with_capacity(id.len() + tok.len());
        out.push_str(&id[..pos]);
        out.push_str(&tok);
        out.push_str(&id[pos + raw_serial.len()..]);
        out
    } else {
        id.to_owned()
    }
}
