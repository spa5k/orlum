// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Protocol packs: data-driven HID lighting drivers (openspec change add-broad-device-support,
//! design D3/D4, format reference in `docs/protocol-packs.md`).
//!
//! A pack is a TOML file that lists devices and describes their packets as byte templates.
//! Repository packs (`assets/protocols/**/*.toml`) are compiled in by `build.rs`; user packs
//! are read from `<data_root>\protocols\*.toml` only when `[drivers] user_packs = true` and
//! are always experimental. Each valid pack becomes one [`PackDetector`] named after its id.
//!
//! Everything here except opening the HID interface is portable.

pub mod device;
pub mod expr;
pub mod render;
pub mod schema;
mod validate;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::Path;
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::Duration;

use orlum_core::{
    Caps, DeviceId, DeviceInfo, DeviceKind, Direction, Error, ModeSettings, PropertySpec, Result,
    Rgb,
};

use self::expr::{Checksum, Expr, Token};
use self::schema::{CommitScope, InterfaceDef, PackStatus, ReadKind, ScopeKind, WriteKind};
use super::{HidCandidate, HidInterface};
use crate::{Candidate, Detector, Device, Stability};

mod embedded_files {
    include!(concat!(env!("OUT_DIR"), "/packs.rs"));
}

/// A problem found in a pack file: the file, the field (when known) and what is wrong.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackProblem {
    pub file: String,
    pub field: Option<String>,
    pub message: String,
}

impl fmt::Display for PackProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.field {
            Some(field) => write!(f, "{}: {field}: {}", self.file, self.message),
            None => write!(f, "{}: {}", self.file, self.message),
        }
    }
}

impl From<PackProblem> for Error {
    fn from(p: PackProblem) -> Self {
        Error::invalid_params(p.to_string())
            .with_hint("See docs/protocol-packs.md for the pack format.")
    }
}

/// A compiled packet template.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Template {
    pub write: WriteKind,
    /// Total report length including the report id byte at index 0.
    pub len: usize,
    pub pad: u8,
    pub tokens: Vec<Token>,
    pub checksum: Option<Checksum>,
    /// Read and drop one report after sending.
    pub drain: Option<Drain>,
    pub delay: Option<Duration>,
    /// Send only when this evaluates non-zero.
    pub when: Option<Expr>,
}

/// One report read after a packet and dropped (devices that must be drained).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drain {
    pub read: ReadKind,
    pub len: usize,
    pub timeout: Duration,
    pub report_id: Option<u8>,
}

/// `[direct]`, compiled.
#[derive(Debug, Clone)]
pub struct Direct {
    /// Source channel (0 = r, 1 = g, 2 = b) of each output byte.
    pub order: [usize; 3],
    pub scope: ScopeKind,
    pub chunk: Option<usize>,
    pub by_row: bool,
    pub skip_unchanged: bool,
    pub commit_scope: CommitScope,
    /// Per-LED limit on `r + g + b` (1..=764); `None` sends colours as given.
    pub max_sum: Option<u16>,
    /// LEDs in the first chunk of each scope; `None`: the same as the others.
    pub first_chunk: Option<usize>,
    /// The per-LED layout of `entries` tokens.
    pub entry: Option<Entry>,
    pub init: Vec<Template>,
    /// Templates for the first chunk of each scope; empty: `packet` for every chunk.
    pub first_packet: Vec<Template>,
    pub packet: Vec<Template>,
    pub commit: Vec<Template>,
    pub release: Vec<Template>,
}

/// `direct.entry`, compiled: the tokens of one entry and the fill byte of unused slots.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub tokens: Vec<Token>,
    /// Bytes per entry.
    pub width: usize,
    pub pad: u8,
}

/// A hardware mode.
#[derive(Debug, Clone)]
pub struct Mode {
    pub name: String,
    pub colors: u8,
    pub speed: Option<(u32, u32)>,
    pub brightness: Option<(u32, u32)>,
    pub directions: Vec<Direction>,
    pub packets: Vec<Template>,
}

/// How a property reply is read and recognised.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PropReply {
    pub read: ReadKind,
    pub len: usize,
    pub timeout: Duration,
    /// `(offset, value)` pairs a reply must match.
    pub matches: Vec<(usize, u8)>,
    /// Non-matching reports read and dropped before giving up.
    pub skip: usize,
    pub report_id: Option<u8>,
}

/// How the raw value is taken from a reply.
#[derive(Debug, Clone)]
pub struct ValueDecode {
    pub offset: usize,
    pub len: usize,
    pub big_endian: bool,
    pub mask: Option<u64>,
    pub shift: u32,
    pub mul: f64,
    pub add: f64,
    pub min: Option<f64>,
    pub max: Option<f64>,
}

/// What the raw value means.
#[derive(Debug, Clone)]
pub enum Decode {
    Number,
    /// `true` when the raw value is in the list (empty list: non-zero).
    Bool(Vec<i64>),
    Enum(BTreeMap<i64, String>),
}

/// A read-only property.
#[derive(Debug, Clone)]
pub struct PropertyRead {
    pub spec: PropertySpec,
    pub request: Option<Template>,
    pub reply: PropReply,
    pub value: ValueDecode,
    pub decode: Decode,
}

/// Zone shape and size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZoneShapeSpec {
    /// Linear (single when `leds == 1` and not resizable).
    Linear {
        leds: usize,
        resizable: Option<(usize, usize)>,
    },
    /// Row-major matrix.
    Matrix { rows: usize, cols: usize },
}

/// A zone of a pack device.
#[derive(Debug, Clone)]
pub struct ZoneSpec {
    pub name: String,
    pub shape: ZoneShapeSpec,
    /// Device parameters merged with the zone's own.
    pub params: BTreeMap<String, i64>,
    /// Wire id of each LED (`wire` table), when the zone has one.
    pub wire: Option<Vec<usize>>,
}

impl ZoneSpec {
    /// LED count when opened.
    pub fn default_len(&self) -> usize {
        match self.shape {
            ZoneShapeSpec::Linear { leds, .. } => leds,
            ZoneShapeSpec::Matrix { rows, cols } => rows * cols,
        }
    }

    /// Largest LED count the zone can have.
    pub fn max_len(&self) -> usize {
        match self.shape {
            ZoneShapeSpec::Linear {
                resizable: Some((_, max)),
                ..
            } => max,
            _ => self.default_len(),
        }
    }

    /// Matrix width, if a matrix.
    pub fn cols(&self) -> Option<usize> {
        match self.shape {
            ZoneShapeSpec::Matrix { cols, .. } => Some(cols),
            ZoneShapeSpec::Linear { .. } => None,
        }
    }
}

/// One `[[device]]` of a pack, with defaults resolved.
#[derive(Debug, Clone)]
pub struct PackDevice {
    pub name: String,
    pub kind: DeviceKind,
    pub vid: u16,
    pub pid: u16,
    pub vendor: String,
    pub model: Option<String>,
    pub interface: InterfaceDef,
    /// Pack parameters merged with the device's own.
    pub params: BTreeMap<String, i64>,
    pub zones: Vec<ZoneSpec>,
}

impl PackDevice {
    /// LEDs at the default zone sizes.
    pub fn default_led_count(&self) -> usize {
        self.zones.iter().map(ZoneSpec::default_len).sum()
    }
}

/// Whether a HID interface passes a pack interface filter.
pub fn interface_matches(filter: &InterfaceDef, i: &HidInterface) -> bool {
    filter.usage_page.is_none_or(|p| p == i.usage_page)
        && filter.usage.is_none_or(|u| u == i.usage)
        && filter.number.is_none_or(|n| n == i.interface_number)
}

/// What an `[[example]]` renders.
#[derive(Debug, Clone)]
pub enum ExampleKind {
    /// One colour per LED at the device's default zone sizes.
    Frame(Vec<Rgb>),
    /// Index into [`Pack::modes`] and the settings.
    Mode {
        index: usize,
        settings: ModeSettings,
    },
}

/// One expected packet: the bytes, and whether the rest of the packet must be padding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Expected {
    pub bytes: Vec<u8>,
    pub rest_is_padding: bool,
}

/// A golden vector.
#[derive(Debug, Clone)]
pub struct Example {
    pub device: usize,
    pub kind: ExampleKind,
    pub expect: Vec<Expected>,
}

/// A loaded and validated pack.
#[derive(Debug, Clone)]
pub struct Pack {
    pub id: String,
    pub name: String,
    pub vendor: String,
    pub status: PackStatus,
    pub notes: String,
    /// Where it came from (repository path or user file path).
    pub source: String,
    /// Loaded from the user pack folder (always experimental).
    pub user: bool,
    pub min_frame_interval: Duration,
    pub keepalive: Option<Duration>,
    pub devices: Vec<PackDevice>,
    pub direct: Option<Direct>,
    pub modes: Vec<Mode>,
    pub properties: Vec<PropertyRead>,
    pub examples: Vec<Example>,
}

impl Pack {
    /// Driver stability: user packs are always experimental.
    pub fn stability(&self) -> Stability {
        if !self.user && self.status == PackStatus::Verified {
            Stability::Verified
        } else {
            Stability::Experimental
        }
    }

    /// The first device entry matching the candidate's VID:PID with an interface that
    /// passes its filter, and that interface.
    pub fn find<'a>(&self, h: &'a HidCandidate) -> Option<(usize, &'a HidInterface)> {
        self.devices.iter().enumerate().find_map(|(i, d)| {
            if d.vid != h.vid || d.pid != h.pid {
                return None;
            }
            h.interfaces
                .iter()
                .find(|iface| interface_matches(&d.interface, iface))
                .map(|iface| (i, iface))
        })
    }
}

/// Parse and validate a repository pack. `path_label` names the file in errors.
pub fn load_str(path_label: &str, text: &str) -> Result<Pack> {
    validate::parse(path_label, text, false).map_err(Into::into)
}

/// Parse and validate a pack, reporting the problem with file and field.
pub fn parse(path_label: &str, text: &str, user: bool) -> std::result::Result<Pack, PackProblem> {
    validate::parse(path_label, text, user)
}

/// The repository pack files compiled into this build: `(path, contents)`, sorted by path.
pub fn embedded_sources() -> &'static [(&'static str, &'static str)] {
    embedded_files::EMBEDDED_SOURCES
}

static EMBEDDED: LazyLock<Vec<Pack>> = LazyLock::new(|| {
    let mut packs: Vec<Pack> = Vec::new();
    for (path, text) in embedded_sources() {
        match validate::parse(path, text, false) {
            Ok(p) if packs.iter().any(|q| q.id == p.id) => {
                tracing::error!(bus = "hid", file = path, id = %p.id, "duplicate embedded pack id; pack skipped");
            }
            Ok(p) => packs.push(p),
            Err(problem) => {
                tracing::error!(bus = "hid", %problem, "embedded protocol pack rejected");
            }
        }
    }
    packs.sort_by(|a, b| a.id.cmp(&b.id));
    packs
});

/// The valid repository packs, in id order.
pub fn embedded() -> &'static [Pack] {
    &EMBEDDED
}

/// Render every `[[example]]` of `pack` and compare it with the expected bytes.
pub fn check_examples(pack: &Pack) -> Vec<PackProblem> {
    let mut out = Vec::new();
    for (i, ex) in pack.examples.iter().enumerate() {
        let field = format!("example[{i}]");
        let problem = |message: String| PackProblem {
            file: pack.source.clone(),
            field: Some(field.clone()),
            message,
        };
        let packets = match render::render_example(pack, ex) {
            Ok(p) => p,
            Err(e) => {
                out.push(problem(format!("rendering failed: {}", e.message())));
                continue;
            }
        };
        if packets.len() != ex.expect.len() {
            out.push(problem(format!(
                "expected {} packet(s), the pack renders {}: {}",
                ex.expect.len(),
                packets.len(),
                packets
                    .iter()
                    .map(|p| hex(&p.bytes))
                    .collect::<Vec<_>>()
                    .join(" | ")
            )));
            continue;
        }
        for (j, (want, got)) in ex.expect.iter().zip(&packets).enumerate() {
            let ok = if want.rest_is_padding {
                got.bytes.len() >= want.bytes.len()
                    && got.bytes[..want.bytes.len()] == want.bytes[..]
                    && got.bytes[want.bytes.len()..].iter().all(|b| *b == got.pad)
            } else {
                got.bytes == want.bytes
            };
            if !ok {
                out.push(problem(format!(
                    "packet {j} differs: expected {}{}, rendered {}",
                    hex(&want.bytes),
                    if want.rest_is_padding { " .." } else { "" },
                    hex(&got.bytes)
                )));
            }
        }
    }
    out
}

/// Bytes as lower-case hex pairs separated by spaces.
pub fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Load `dir/*.toml` as user packs (forced experimental). Files that fail validation, or
/// whose id is already taken by a repository pack or an earlier user file, are reported and
/// skipped. A missing folder gives nothing.
pub fn load_user_dir(dir: &Path) -> (Vec<Pack>, Vec<PackProblem>) {
    let mut packs = Vec::new();
    let mut problems = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        tracing::debug!(bus = "hid", dir = %dir.display(), "no user protocol pack folder");
        return (packs, problems);
    };
    let mut files: Vec<_> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("toml"))
        })
        .collect();
    files.sort();
    let mut taken: BTreeSet<String> = embedded().iter().map(|p| p.id.clone()).collect();
    for path in files {
        let label = path.display().to_string();
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) => {
                problems.push(PackProblem {
                    file: label,
                    field: None,
                    message: format!("cannot read the file: {e}"),
                });
                continue;
            }
        };
        match validate::parse(&label, &text, true) {
            Ok(pack) if taken.contains(&pack.id) => problems.push(PackProblem {
                file: label,
                field: Some("id".to_owned()),
                message: format!(
                    "a pack with id '{}' is already loaded; this file is ignored",
                    pack.id
                ),
            }),
            Ok(pack) => {
                taken.insert(pack.id.clone());
                packs.push(pack);
            }
            Err(p) => problems.push(p),
        }
    }
    (packs, problems)
}

static LAST_REPORT: Mutex<Vec<PackProblem>> = Mutex::new(Vec::new());

/// Problems of the most recent user pack load (done when the HID bus is built with a user
/// pack folder). The engine turns them into daemon warnings.
pub fn load_report() -> Vec<PackProblem> {
    LAST_REPORT
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}

/// The detector for one pack. Its name is the pack id.
pub struct PackDetector {
    pack: &'static Pack,
}

impl PackDetector {
    pub fn new(pack: &'static Pack) -> Self {
        Self { pack }
    }

    pub fn pack(&self) -> &'static Pack {
        self.pack
    }
}

fn hid(c: &Candidate) -> Option<&HidCandidate> {
    #[allow(unreachable_patterns)]
    match c {
        Candidate::Hid(h) => Some(h),
        _ => None,
    }
}

impl Detector for PackDetector {
    fn name(&self) -> &'static str {
        self.pack.id.as_str()
    }

    fn stability(&self) -> Stability {
        self.pack.stability()
    }

    fn matches(&self, c: &Candidate) -> bool {
        hid(c).is_some_and(|h| self.pack.find(h).is_some())
    }

    fn identify(&self, c: &Candidate) -> Option<DeviceId> {
        hid(c).map(|h| h.id.clone())
    }

    fn known_kind(&self, c: &Candidate) -> Option<DeviceKind> {
        let (index, _) = self.pack.find(hid(c)?)?;
        self.pack.devices.get(index).map(|d| d.kind)
    }

    /// The pack names the device even before it opens. No zones or properties: those come
    /// from the open device.
    fn offline_info(&self, c: &Candidate) -> Option<DeviceInfo> {
        let h = hid(c)?;
        let (index, _) = self.pack.find(h)?;
        let d = self.pack.devices.get(index)?;
        Some(DeviceInfo {
            id: h.id.clone(),
            kind: d.kind,
            vendor: d.vendor.clone(),
            name: d.name.clone(),
            location: format!("HID: {}", h.location),
            serial: h.serial.clone(),
            zones: Vec::new(),
            modes: Vec::new(),
            caps: Caps::default(),
            min_frame_interval: self.pack.min_frame_interval,
            keepalive_interval: None,
            model: d.model.clone(),
            firmware_version: None,
            properties: Vec::new(),
        })
    }

    fn open(&self, c: &Candidate) -> Result<Box<dyn Device>> {
        let h = hid(c).ok_or_else(|| Error::internal("pack driver: not a HID candidate"))?;
        open_hid(self.pack, h)
    }
}

#[cfg(windows)]
fn open_hid(pack: &'static Pack, h: &HidCandidate) -> Result<Box<dyn Device>> {
    let (index, iface) = pack.find(h).ok_or_else(|| {
        Error::unsupported(format!(
            "{} has no interface matching pack '{}'",
            h.id, pack.id
        ))
        .with_reason("unsupported")
    })?;
    let what = format!("'{}' interface of {}", pack.id, h.id);
    let transport = crate::hid::transport::open_interface(&iface.path, &what)?;
    let outputs = match transport.report_descriptor() {
        Ok(bytes) => {
            let desc = super::descriptor::ReportDescriptor::parse(&bytes);
            Some(
                desc.reports_of(super::descriptor::ReportKind::Output)
                    .map(|r| (r.id, 1 + r.byte_len()))
                    .collect::<Vec<_>>(),
            )
        }
        Err(error) => {
            tracing::debug!(
                device_id = %h.id,
                bus = "hid",
                driver = %pack.id,
                %error,
                "report descriptor unavailable; output reports not checked"
            );
            None
        }
    };
    let meta = device::DeviceMeta {
        id: h.id.clone(),
        location: format!("HID: {}", h.location),
        serial: h.serial.clone(),
    };
    let mut dev = device::PackHidDevice::new(pack, index, meta, Box::new(transport))?;
    if let Some(outputs) = outputs {
        dev = dev.with_output_reports(outputs);
    }
    tracing::info!(
        device_id = %h.id,
        bus = "hid",
        driver = %pack.id,
        "protocol pack device opened"
    );
    Ok(Box::new(dev))
}

#[cfg(not(windows))]
fn open_hid(pack: &'static Pack, h: &HidCandidate) -> Result<Box<dyn Device>> {
    Err(Error::unsupported(format!(
        "HID devices are not supported on this OS ({})",
        h.id
    ))
    .with_reason("unsupported")
    .with_hint(format!(
        "the '{}' protocol pack is only supported on Windows",
        pack.id
    )))
}

/// Build a detector table: code detectors, then one [`PackDetector`] per pack in id order
/// (repository packs and `user`), then LampArray. Leaked: built once per bus.
pub(crate) fn build_table(user: &'static [Pack]) -> &'static [&'static dyn Detector] {
    build_table_with(user, None)
}

fn build_table_with(
    user: &'static [Pack],
    rongyuan: Option<&super::rongyuan::RongyuanConfig>,
) -> &'static [&'static dyn Detector] {
    let mut packs: Vec<&'static Pack> = embedded().iter().chain(user.iter()).collect();
    packs.sort_by(|a, b| a.id.cmp(&b.id));
    let mut table: Vec<&'static dyn Detector> = super::CODE_DETECTORS.to_vec();
    if let Some(cfg) = rongyuan
        && !cfg.swap_color_flag.is_empty()
        && let Some(slot) = table
            .iter_mut()
            .find(|d| d.name() == super::rongyuan::DRIVER)
    {
        *slot = Box::leak(Box::new(super::rongyuan::RongyuanDetector::with_config(
            cfg.clone(),
        )));
    }
    for pack in packs {
        table.push(Box::leak(Box::new(PackDetector::new(pack))));
    }
    table.extend_from_slice(super::GENERIC_DETECTORS);
    table.push(&super::lamparray::DETECTOR);
    Box::leak(table.into_boxed_slice())
}

/// The table for a HID bus: the shared repository table, or (with a user pack folder) a
/// new one that includes the valid user packs. Records the user pack problems for
/// [`load_report`].
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn table_for(user_dir: Option<&Path>) -> &'static [&'static dyn Detector] {
    table_for_parts(user_dir, None)
}

/// The table for a HID bus built from [`super::HidConfig`].
pub(crate) fn table_for_config(cfg: &super::HidConfig) -> &'static [&'static dyn Detector] {
    let rongyuan = (!cfg.rongyuan.swap_color_flag.is_empty()).then_some(&cfg.rongyuan);
    table_for_parts(cfg.user_packs_dir.as_deref(), rongyuan)
}

fn table_for_parts(
    user_dir: Option<&Path>,
    rongyuan: Option<&super::rongyuan::RongyuanConfig>,
) -> &'static [&'static dyn Detector] {
    let user_packs: &'static [Pack] = match user_dir {
        None => &[],
        Some(dir) => {
            let (packs, problems) = load_user_dir(dir);
            for problem in &problems {
                tracing::warn!(bus = "hid", %problem, "user protocol pack rejected");
            }
            for pack in &packs {
                tracing::info!(bus = "hid", driver = %pack.id, file = %pack.source, "user protocol pack loaded (experimental)");
            }
            *LAST_REPORT.lock().unwrap_or_else(PoisonError::into_inner) = problems;
            if packs.is_empty() {
                &[]
            } else {
                Box::leak(packs.into_boxed_slice())
            }
        }
    };
    if user_packs.is_empty() && rongyuan.is_none() {
        return *super::HID_DETECTORS;
    }
    build_table_with(user_packs, rongyuan)
}

#[cfg(test)]
mod tests;
