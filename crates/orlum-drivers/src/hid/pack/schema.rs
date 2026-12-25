// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Serde types of a protocol pack file, schema 1 (openspec change add-broad-device-support,
//! design D3). These are the raw file contents; `validate` turns them into a checked
//! [`super::Pack`]. Every table rejects unknown keys.

use std::collections::BTreeMap;

use orlum_core::{DeviceKind, Direction, PropertyGroup, PropertyUnit};
use serde::Deserialize;

/// Pack `status`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PackStatus {
    Experimental,
    Verified,
}

impl PackStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Experimental => "experimental",
            Self::Verified => "verified",
        }
    }
}

/// A whole pack file.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PackFile {
    pub schema: i64,
    pub id: String,
    pub name: String,
    pub vendor: String,
    pub status: PackStatus,
    pub notes: String,
    #[serde(default = "default_frame_ms")]
    pub min_frame_interval_ms: u64,
    #[serde(default)]
    pub keepalive_ms: Option<u64>,
    #[serde(default)]
    pub interface: InterfaceDef,
    #[serde(default)]
    pub params: BTreeMap<String, i64>,
    #[serde(default, rename = "device")]
    pub devices: Vec<DeviceDef>,
    #[serde(default, rename = "zone")]
    pub zones: Vec<ZoneDef>,
    #[serde(default)]
    pub direct: Option<DirectDef>,
    #[serde(default, rename = "mode")]
    pub modes: Vec<ModeDef>,
    #[serde(default, rename = "property")]
    pub properties: Vec<PropertyDef>,
    #[serde(default, rename = "example")]
    pub examples: Vec<ExampleDef>,
}

fn default_frame_ms() -> u64 {
    33
}

/// Interface filter: every key that is set must match.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InterfaceDef {
    #[serde(default)]
    pub usage_page: Option<u16>,
    #[serde(default)]
    pub usage: Option<u16>,
    #[serde(default)]
    pub number: Option<i32>,
    /// The interface must declare this output report.
    #[serde(default)]
    pub output_report: Option<ReportDef>,
    /// The interface must declare this feature report.
    #[serde(default)]
    pub feature_report: Option<ReportDef>,
}

/// A report an interface must declare to pass the filter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReportDef {
    /// Report id; 0 for a device without report ids.
    pub id: u8,
    /// Length including the id byte. Any length when not set.
    #[serde(default)]
    pub len: Option<usize>,
}

/// `[[device]]`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DeviceDef {
    pub name: String,
    pub kind: DeviceKind,
    pub vid: u16,
    pub pid: u16,
    #[serde(default)]
    pub vendor: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub interface: Option<InterfaceDef>,
    #[serde(default)]
    pub params: BTreeMap<String, i64>,
    #[serde(default)]
    pub zones: Option<Vec<ZoneDef>>,
}

/// A zone table (`[[zone]]` or an entry of a device's `zones`).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ZoneDef {
    pub name: String,
    #[serde(default)]
    pub leds: Option<usize>,
    #[serde(default)]
    pub rows: Option<usize>,
    #[serde(default)]
    pub cols: Option<usize>,
    #[serde(default)]
    pub resizable: Option<[usize; 2]>,
    #[serde(default)]
    pub params: BTreeMap<String, i64>,
    /// Wire ids of the zone's LEDs, in LED order: integers or `"a..=b"` ranges.
    #[serde(default)]
    pub wire: Option<Vec<TokenDef>>,
    /// Names of a matrix zone's LEDs, in LED order.
    #[serde(default)]
    pub led_names: Option<Vec<String>>,
}

/// Report type a packet is sent as.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WriteKind {
    #[default]
    Output,
    Feature,
}

/// Report type a reply is read as.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReadKind {
    Input,
    Feature,
}

/// One token of a template's `data` array.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum TokenDef {
    Int(i64),
    Text(String),
}

/// Checksum algorithm names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChecksumAlgo {
    Xor,
    Sum8,
    NegSum8,
    ConstMinusSum8,
    Crc8,
    Sum16Le,
    Sum16Be,
}

impl ChecksumAlgo {
    /// Bytes written at `at`.
    pub const fn width(self) -> usize {
        match self {
            Self::Sum16Le | Self::Sum16Be => 2,
            _ => 1,
        }
    }
}

/// `checksum = { algo, from, to, at, ... }`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ChecksumDef {
    pub algo: ChecksumAlgo,
    pub from: usize,
    pub to: usize,
    pub at: usize,
    /// `const_minus_sum8`: the constant.
    #[serde(default)]
    pub value: Option<i64>,
    /// `crc8`: the polynomial.
    #[serde(default)]
    pub poly: Option<i64>,
    /// `crc8`: the initial value (default 0).
    #[serde(default)]
    pub init: Option<i64>,
}

/// `reply = { read, len, timeout_ms }` of a packet template: one report read and dropped.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DrainDef {
    pub read: ReadKind,
    pub len: usize,
    #[serde(default = "default_timeout_ms")]
    pub timeout_ms: u64,
    /// Report id put in byte 0 of a feature read (default: byte 0 of the sent packet).
    #[serde(default)]
    pub report_id: Option<u8>,
}

fn default_timeout_ms() -> u64 {
    100
}

/// A packet template.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PacketDef {
    #[serde(default)]
    pub write: WriteKind,
    pub len: usize,
    #[serde(default)]
    pub pad: u8,
    #[serde(default)]
    pub data: Vec<TokenDef>,
    #[serde(default)]
    pub checksum: Option<ChecksumDef>,
    #[serde(default)]
    pub reply: Option<DrainDef>,
    #[serde(default)]
    pub delay_ms: Option<u64>,
    #[serde(default)]
    pub when: Option<String>,
}

/// `[direct] scope`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScopeKind {
    #[default]
    Device,
    Zone,
}

/// `[direct] commit_scope`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommitScope {
    #[default]
    Frame,
    Zone,
}

/// `[direct]`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DirectDef {
    #[serde(default = "default_order")]
    pub order: String,
    #[serde(default)]
    pub scope: ScopeKind,
    #[serde(default)]
    pub chunk: Option<usize>,
    #[serde(default)]
    pub by_row: bool,
    #[serde(default = "default_true")]
    pub skip_unchanged: bool,
    #[serde(default)]
    pub commit_scope: CommitScope,
    /// Per-LED limit on `r + g + b`; brighter colours are scaled down to it.
    #[serde(default)]
    pub max_sum: Option<u16>,
    /// LEDs in the first chunk of each scope (the others take `chunk`).
    #[serde(default)]
    pub first_chunk: Option<usize>,
    /// Layout of one `entries` entry: tokens rendered once per LED.
    #[serde(default)]
    pub entry: Vec<TokenDef>,
    /// Fill byte of unused entry slots.
    #[serde(default)]
    pub entry_pad: u8,
    #[serde(default)]
    pub init: Vec<PacketDef>,
    /// Templates for the first chunk of each scope instead of `packet`.
    #[serde(default)]
    pub first_packet: Vec<PacketDef>,
    #[serde(default)]
    pub packet: Vec<PacketDef>,
    #[serde(default)]
    pub commit: Vec<PacketDef>,
    #[serde(default)]
    pub release: Vec<PacketDef>,
}

fn default_order() -> String {
    "rgb".to_owned()
}

fn default_true() -> bool {
    true
}

/// `[[mode]]`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ModeDef {
    pub name: String,
    #[serde(default)]
    pub colors: u8,
    #[serde(default)]
    pub speed: Option<[u32; 2]>,
    #[serde(default)]
    pub brightness: Option<[u32; 2]>,
    #[serde(default)]
    pub directions: Vec<Direction>,
    #[serde(default)]
    pub packets: Vec<PacketDef>,
}

/// Property value type.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum PropKind {
    #[default]
    Number,
    Bool,
    Enum,
}

/// Byte order of a two-byte value.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Endian {
    #[default]
    Le,
    Be,
}

/// `reply = { read, len, timeout_ms, match, skip }` of a property.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PropReplyDef {
    pub read: ReadKind,
    pub len: usize,
    #[serde(default = "default_timeout_ms")]
    pub timeout_ms: u64,
    #[serde(default, rename = "match")]
    pub matches: Vec<[i64; 2]>,
    #[serde(default = "default_skip")]
    pub skip: usize,
    /// Pause before each further read after a reply that did not match (a device that is
    /// still busy, or a wireless one that answers later). A number or a parameter name.
    #[serde(default)]
    pub wait_ms: Option<Wait>,
    /// Report id put in byte 0 of a feature read (default: byte 0 of the request, else 0).
    #[serde(default)]
    pub report_id: Option<u8>,
}

fn default_skip() -> usize {
    4
}

/// Milliseconds, or the name of a device parameter that holds them.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum Wait {
    Ms(u64),
    Param(String),
}

/// A number, or the name of a device parameter that holds it.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum Limit {
    Number(f64),
    Param(String),
}

/// `value = { offset, len, endian, mask, shift, mul, add, min, max }`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ValueDef {
    pub offset: usize,
    #[serde(default = "default_value_len")]
    pub len: usize,
    #[serde(default)]
    pub endian: Endian,
    #[serde(default)]
    pub mask: Option<i64>,
    #[serde(default)]
    pub shift: u32,
    #[serde(default = "default_mul")]
    pub mul: f64,
    #[serde(default)]
    pub add: f64,
    #[serde(default)]
    pub min: Option<Limit>,
    #[serde(default)]
    pub max: Option<Limit>,
}

/// Where a pack property's written value lives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum PersistKind {
    /// The device keeps it.
    Device,
    /// The device forgets it; Orlum keeps it and sets it again.
    Daemon,
}

/// `write = { persistence, packets, reply }` of a property (repository packs only).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PropWriteDef {
    pub persistence: PersistKind,
    pub packets: Vec<PacketDef>,
    /// Read after each packet; the write fails when nothing matches.
    #[serde(default)]
    pub reply: Option<PropReplyDef>,
}

fn default_value_len() -> usize {
    1
}

fn default_mul() -> f64 {
    1.0
}

/// `[[property]]`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PropertyDef {
    pub id: String,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub group: Option<PropertyGroup>,
    #[serde(default)]
    pub unit: Option<PropertyUnit>,
    #[serde(default, rename = "type")]
    pub kind: PropKind,
    /// The property exists only on devices where this parameter expression is not 0.
    #[serde(default)]
    pub when: Option<String>,
    #[serde(default)]
    pub step: Option<Limit>,
    #[serde(default)]
    pub request: Option<PacketDef>,
    pub reply: PropReplyDef,
    pub value: ValueDef,
    #[serde(default)]
    pub write: Option<PropWriteDef>,
    #[serde(default)]
    pub true_values: Vec<i64>,
    #[serde(default)]
    pub map: BTreeMap<String, String>,
    /// Enum: display label of an option value (default: the value).
    #[serde(default)]
    pub labels: BTreeMap<String, String>,
}

/// `[[example]] what`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ExampleWhat {
    Frame,
    Mode,
    Property,
}

/// The value a property example writes.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(untagged)]
pub(crate) enum ExampleValue {
    Bool(bool),
    Number(f64),
    Text(String),
}

/// `[[example]]`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ExampleDef {
    #[serde(default)]
    pub device: usize,
    pub what: ExampleWhat,
    #[serde(default)]
    pub colors: Vec<String>,
    #[serde(default)]
    pub fill: Option<String>,
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default)]
    pub speed: Option<u32>,
    #[serde(default)]
    pub brightness: Option<u32>,
    #[serde(default)]
    pub direction: Option<Direction>,
    #[serde(default)]
    pub property: Option<String>,
    #[serde(default)]
    pub value: Option<ExampleValue>,
    pub expect: Vec<String>,
}
