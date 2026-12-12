// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! Data types for the `lightsmith.support.v1` device support schema (design D3).

#![forbid(unsafe_code)]

use lightsmith_core::{Error, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Schema identifier for support enumeration and metadata documents.
pub const SUPPORT_SCHEMA: &str = "lightsmith.support.v1";

/// Tool identification metadata included in support documents.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ToolMeta {
    pub lightsmith: String,
    pub schema: String,
}

impl ToolMeta {
    pub fn current() -> Self {
        Self {
            lightsmith: env!("CARGO_PKG_VERSION").to_owned(),
            schema: SUPPORT_SCHEMA.to_owned(),
        }
    }
}

/// Host operating system and architecture summary (no hostname or username).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct HostInfo {
    pub os: String,
    pub arch: String,
}

/// USB device descriptor / bus metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct UsbInfo {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bcd_device: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port_chain: Option<String>,
}

/// Windows driver binding details for a device devnode.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DriverBinding {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub service: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inf: Option<String>,
}

/// Redacted device identification block inside `enumerate.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DeviceDescriptorInfo {
    pub id: String,
    pub bus: String,
    pub vid: String,
    pub pid: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manufacturer: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub product: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub serial: Option<String>,
    pub usb: UsbInfo,
    pub driver: DriverBinding,
}

/// One declared HID report id and its total length in bytes (including the report-id byte).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema)]
pub struct ReportEntry {
    pub id: u8,
    pub bytes: usize,
}

/// Declared input, output, and feature reports for one HID top-level collection.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReportSet {
    #[serde(default)]
    pub input: Vec<ReportEntry>,
    #[serde(default)]
    pub output: Vec<ReportEntry>,
    #[serde(default)]
    pub feature: Vec<ReportEntry>,
}

/// One HID top-level collection exposed on an interface.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CollectionInfo {
    pub usage_page: String,
    pub usage: String,
    pub vendor_defined: bool,
    pub reports: ReportSet,
}

/// One USB/HID interface of a physical device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct InterfaceInfo {
    pub number: i32,
    pub class: u8,
    pub subclass: u8,
    pub protocol: u8,
    pub collections: Vec<CollectionInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub report_descriptor_source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub report_descriptor_hex: Option<String>,
}

/// Whether Lightsmith already knows how to drive this device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct LightsmithInfo {
    pub known: bool,
    pub driver: Option<String>,
    pub status: Option<String>,
}

/// Record of one redaction performed when producing a document.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema)]
pub struct RedactionRecord {
    pub field: String,
    pub rule: String,
}

/// Full `enumerate.json` document for one selected device (`lightsmith.support.v1`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DeviceEnumerateDoc {
    pub tool: ToolMeta,
    pub host: HostInfo,
    pub device: DeviceDescriptorInfo,
    pub interfaces: Vec<InterfaceInfo>,
    pub lightsmith: LightsmithInfo,
    pub vendor_interfaces: bool,
    pub redactions: Vec<RedactionRecord>,
}

/// Compact interface summary used in multi-device enumeration tables.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct InterfaceSummary {
    pub number: i32,
    pub usage_page: String,
    pub usage: String,
    pub vendor_defined: bool,
}

/// Summary row for one device when enumerating all USB HID devices.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DeviceSummaryEntry {
    pub id: String,
    pub bus: String,
    pub vid: String,
    pub pid: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manufacturer: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub product: Option<String>,
    pub serial_present: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub serial: Option<String>,
    pub vendor_interfaces: bool,
    pub lamparray: bool,
    pub lightsmith: LightsmithInfo,
    pub interfaces: Vec<InterfaceSummary>,
}

/// Output of `lightsmith support enumerate` without a device filter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct EnumerateSummary {
    pub tool: ToolMeta,
    pub host: HostInfo,
    pub devices: Vec<DeviceSummaryEntry>,
}

/// How a caller selects a single device for enumeration or session creation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeviceSelection {
    VidPid { vid: u16, pid: u16 },
    DeviceId(String),
}

impl DeviceSelection {
    /// Validate and construct a selector from optional CLI / MCP inputs.
    pub fn from_args(
        device: Option<&str>,
        vid: Option<&str>,
        pid: Option<&str>,
    ) -> Result<Option<Self>> {
        match (device, vid, pid) {
            (None, None, None) => Ok(None),
            (Some(dev), None, None) => {
                let trimmed = dev.trim();
                if trimmed.is_empty() {
                    return Err(Error::invalid_params("device selector cannot be empty"));
                }
                // Also accept `<vid4>:<pid4>` shorthand if passed as positional device argument.
                if let Ok((v, p)) = parse_vid_pid(trimmed) {
                    return Ok(Some(Self::VidPid { vid: v, pid: p }));
                }
                Ok(Some(Self::DeviceId(trimmed.to_owned())))
            }
            (None, Some(v), Some(p)) => Ok(Some(Self::VidPid {
                vid: parse_hex_u16("VID", v)?,
                pid: parse_hex_u16("PID", p)?,
            })),
            (None, Some(_), None) | (None, None, Some(_)) => Err(Error::invalid_params(
                "both --vid and --pid must be provided together",
            )
            .with_hint(
                "Pass both `--vid <4-hex>` and `--pid <4-hex>`, e.g. `--vid 093a --pid 522c`.",
            )),
            (Some(_), _, _) => Err(Error::invalid_params(
                "specify either a device id or --vid/--pid, not both",
            )),
        }
    }
}

/// Parse a 4-digit hexadecimal USB VID or PID (optional `0x` prefix).
pub fn parse_hex_u16(label: &str, raw: &str) -> Result<u16> {
    let trimmed = raw.trim();
    let hex = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
        .unwrap_or(trimmed);
    if hex.is_empty() || hex.len() > 4 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(Error::invalid_params(format!(
            "invalid {label} '{raw}': expected up to 4 hexadecimal digits"
        ))
        .with_hint(format!("Example {label}: `093a`.")));
    }
    u16::from_str_radix(hex, 16)
        .map_err(|_| Error::invalid_params(format!("invalid {label} '{raw}'")))
}

/// Parse `<vid4>:<pid4>` (strict 4 hex digits each side, case-insensitive).
pub fn parse_vid_pid(raw: &str) -> Result<(u16, u16)> {
    let Some((v, p)) = raw.trim().split_once(':') else {
        return Err(Error::invalid_params(format!(
            "invalid device VID:PID '{raw}': expected <vid4>:<pid4>"
        ))
        .with_hint("Example: `093a:522c`."));
    };
    if v.len() != 4
        || p.len() != 4
        || !v.chars().all(|c| c.is_ascii_hexdigit())
        || !p.chars().all(|c| c.is_ascii_hexdigit())
    {
        return Err(Error::invalid_params(format!(
            "invalid device VID:PID '{raw}': expected 4 lowercase hex digits each side"
        ))
        .with_hint("Example: `093a:522c`."));
    }
    let vid = u16::from_str_radix(v, 16)
        .map_err(|_| Error::invalid_params(format!("invalid VID in '{raw}'")))?;
    let pid = u16::from_str_radix(p, 16)
        .map_err(|_| Error::invalid_params(format!("invalid PID in '{raw}'")))?;
    Ok((vid, pid))
}

/// Returns `true` for vendor-defined HID usage pages (`0xFF00..=0xFFFF`).
pub const fn is_vendor_usage_page(usage_page: u16) -> bool {
    usage_page >= 0xFF00
}

/// Returns `true` for standard HID input collections whose input reports can carry keystrokes,
/// pointer movements, or media keys (Generic Desktop pointer/mouse/keyboard/keypad/system control,
/// Keyboard/Keypad page, Consumer page).
pub const fn is_standard_input_collection(usage_page: u16, usage: u16) -> bool {
    match usage_page {
        0x0001 => matches!(usage, 0x0001 | 0x0002 | 0x0006 | 0x0007 | 0x0080),
        0x0007 | 0x000C => true,
        _ => false,
    }
}

/// Format a u16 as 4 lowercase hex digits.
pub fn hex4(v: u16) -> String {
    format!("{v:04x}")
}

/// Format a byte slice as space-separated lowercase hex.
pub fn hex_bytes(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().saturating_mul(3));
    for (i, b) in bytes.iter().enumerate() {
        if i > 0 {
            out.push(' ');
        }
        use std::fmt::Write as _;
        let _ = write!(out, "{b:02x}");
    }
    out
}

/// Parse space-separated (or contiguous) hex bytes.
pub fn parse_hex_bytes(s: &str) -> Result<Vec<u8>> {
    let cleaned: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    if !cleaned.len().is_multiple_of(2) {
        return Err(Error::invalid_params(format!(
            "odd number of hex digits in '{s}'"
        )));
    }
    let mut out = Vec::with_capacity(cleaned.len() / 2);
    for chunk in cleaned.as_bytes().as_chunks::<2>().0 {
        let pair = std::str::from_utf8(chunk)
            .map_err(|_| Error::invalid_params("non-ASCII hex string"))?;
        let byte = u8::from_str_radix(pair, 16)
            .map_err(|_| Error::invalid_params(format!("invalid hex byte '{pair}'")))?;
        out.push(byte);
    }
    Ok(out)
}
