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

pub(crate) mod device;
pub(crate) mod expr;
mod guard;
pub(crate) mod render;
pub(crate) mod schema;
mod validate;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex, PoisonError, RwLock};
use std::time::Duration;

use sha2::Digest as _;

use orlum_core::hex;
use orlum_core::{
    ChannelOrder, DeviceId, DeviceInfo, DeviceKind, Direction, Error, ModeSettings, ParamValue,
    PropertySpec, Result, Rgb,
};

pub use self::guard::{Declared, check_candidate, check_declared};

use self::expr::{Checksum, Expr, Token};
use self::schema::{
    CommitScope, InterfaceDef, Limit, PackStatus, ReadKind, ReportDef, ScopeKind, Wait, WriteKind,
};
use super::{HidCandidate, HidInterface};
use crate::transport::Transport;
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
        Self::invalid_params(p.to_string())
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
    /// Wire order of the colour channels.
    pub order: ChannelOrder,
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
    /// Pause before each further read, in milliseconds.
    pub wait_ms: Option<Wait>,
    pub report_id: Option<u8>,
}

impl PropReply {
    /// The pause for a device with these parameters. `None`: the parameter does not exist or
    /// is not a wait between 0 and [`validate::MAX_WAIT_MS`].
    pub(crate) fn wait(&self, params: &BTreeMap<String, i64>) -> Option<Duration> {
        let ms = match &self.wait_ms {
            None => 0,
            Some(Wait::Ms(ms)) => *ms,
            Some(Wait::Param(name)) => u64::try_from(*params.get(name)?).ok()?,
        };
        (ms <= validate::MAX_WAIT_MS).then_some(Duration::from_millis(ms))
    }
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
    pub min: Option<Limit>,
    pub max: Option<Limit>,
}

/// What the raw value means.
#[derive(Debug, Clone)]
pub enum Decode {
    Number,
    /// `true` when the raw value is in the list (empty list: non-zero).
    Bool(Vec<i64>),
    Enum(BTreeMap<i64, String>),
}

/// How a property is written.
#[derive(Debug, Clone)]
pub struct PropertyWrite {
    pub packets: Vec<Template>,
    /// Read after each packet; nothing that matches means the write failed.
    pub reply: Option<PropReply>,
}

/// A property of a pack.
#[derive(Debug, Clone)]
pub struct PropertyRead {
    /// The descriptor before device parameters are applied (see [`PropertyRead::resolve`]).
    pub spec: PropertySpec,
    /// The property exists only on devices where this is not 0.
    pub when: Option<Expr>,
    pub step: Option<Limit>,
    pub write: Option<PropertyWrite>,
    pub request: Option<Template>,
    pub reply: PropReply,
    pub value: ValueDecode,
    pub decode: Decode,
}

/// A property as one device has it: its own range, and only if it has the property at all.
#[derive(Debug, Clone)]
pub(crate) struct DeviceProperty<'a> {
    pub def: &'a PropertyRead,
    pub spec: PropertySpec,
}

impl PropertyRead {
    /// Apply a device's parameters. `None` when the device does not have the property.
    pub(crate) fn resolve(
        &self,
        params: &BTreeMap<String, i64>,
    ) -> Result<Option<DeviceProperty<'_>>> {
        let lookup = |n: &str| params.get(n).copied();
        let request_when = self.request.as_ref().and_then(|r| r.when.as_ref());
        for when in [self.when.as_ref(), request_when].into_iter().flatten() {
            if when.eval(&lookup)? == 0 {
                return Ok(None);
            }
        }
        let limit = |l: &Option<Limit>| match l {
            None => Ok(None),
            Some(Limit::Number(v)) => Ok(Some(*v)),
            Some(Limit::Param(name)) => lookup(name)
                .map(|v| Some(v as f64))
                .ok_or_else(|| Error::invalid_params(format!("unknown parameter '{name}'"))),
        };
        let mut spec = self.spec.clone();
        spec.min = limit(&self.value.min)?.or(spec.min);
        spec.max = limit(&self.value.max)?.or(spec.max);
        spec.step = limit(&self.step)?;
        spec.check()?;
        let replies = [
            Some(&self.reply),
            self.write.as_ref().and_then(|w| w.reply.as_ref()),
        ];
        if replies
            .into_iter()
            .flatten()
            .any(|r| r.wait(params).is_none())
        {
            return Err(Error::invalid_params(format!(
                "wait_ms must be a whole number of at most {}, or a parameter with one",
                validate::MAX_WAIT_MS
            )));
        }
        Ok(Some(DeviceProperty { def: self, spec }))
    }

    /// The raw wire value of `value`, the inverse of decoding.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a whole number, checked to be within 0..=65535 first"
    )]
    pub(crate) fn encode(&self, value: &ParamValue) -> Option<i64> {
        match (&self.decode, value) {
            (Decode::Number, ParamValue::Number(v)) => {
                let raw = ((v - self.value.add) / self.value.mul).round();
                let max = if self.value.len == 1 { 255.0 } else { 65535.0 };
                (0.0..=max).contains(&raw).then_some(raw as i64)
            }
            (Decode::Bool(true_values), ParamValue::Bool(on)) => Some(if *on {
                true_values.first().copied().unwrap_or(1)
            } else {
                0
            }),
            (Decode::Enum(map), ParamValue::Enum(s)) => {
                map.iter().find(|(_, v)| *v == s).map(|(k, _)| *k)
            }
            _ => None,
        }
    }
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
    /// Name of each LED of a matrix zone, when the pack gives them.
    pub led_names: Option<Vec<String>>,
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

/// Whether a HID interface passes a pack interface filter. An interface whose reports are not
/// known does not pass a filter that asks for one.
pub fn interface_matches(filter: &InterfaceDef, i: &HidInterface) -> bool {
    filter.usage_page.is_none_or(|p| p == i.usage_page)
        && filter.usage.is_none_or(|u| u == i.usage)
        && filter.number.is_none_or(|n| n == i.interface_number)
        && filter
            .output_report
            .is_none_or(|r| declares(&i.output_reports, r))
        && filter
            .feature_report
            .is_none_or(|r| declares(&i.feature_reports, r))
}

fn declares(reports: &[(u8, usize)], wanted: ReportDef) -> bool {
    reports
        .iter()
        .any(|&(id, len)| id == wanted.id && wanted.len.is_none_or(|l| l == len))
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
    /// Writing `value` to the property at `index` in [`Pack::properties`].
    Property { index: usize, value: ParamValue },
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
    /// Loaded from the user pack folder or on trial (always experimental).
    pub user: bool,
    /// SHA-256 of a user pack's text, in hex; empty for repository packs.
    pub hash: String,
    pub min_frame_interval: Duration,
    pub keepalive: Option<Duration>,
    pub devices: Vec<PackDevice>,
    pub direct: Option<Direct>,
    pub modes: Vec<Mode>,
    pub properties: Vec<PropertyRead>,
    pub examples: Vec<Example>,
}

impl Pack {
    /// The properties device `dev` has, with its own ranges.
    pub(crate) fn device_properties(&self, dev: &PackDevice) -> Result<Vec<DeviceProperty<'_>>> {
        self.properties
            .iter()
            .filter_map(|p| p.resolve(&dev.params).transpose())
            .collect()
    }

    /// Driver stability: user packs are always experimental.
    pub fn stability(&self) -> Stability {
        if !self.user && self.status == PackStatus::Verified {
            Stability::Verified
        } else {
            Stability::Experimental
        }
    }

    /// The first device entry matching the candidate's VID:PID with an interface that
    /// passes its filter, and that interface. Where several collections pass it, the one that
    /// declares the pack's feature report is taken: a filter that only knows the interface
    /// number would otherwise open whichever collection comes first.
    pub fn find<'a>(&self, h: &'a HidCandidate) -> Option<(usize, &'a HidInterface)> {
        self.devices.iter().enumerate().find_map(|(i, d)| {
            if d.vid != h.vid || d.pid != h.pid {
                return None;
            }
            let passes = |iface: &&HidInterface| interface_matches(&d.interface, iface);
            let len = self.feature_len();
            h.interfaces
                .iter()
                .filter(passes)
                .find(|iface| iface.feature_reports.iter().any(|r| Some(r.1) == len))
                .or_else(|| h.interfaces.iter().find(passes))
                .map(|iface| (i, iface))
        })
    }

    /// Length of the feature reports this pack sends, report id included.
    fn feature_len(&self) -> Option<usize> {
        let frames = self.direct.iter().flat_map(|d| &d.packet);
        let reads = self.properties.iter().filter_map(|p| p.request.as_ref());
        frames
            .chain(reads)
            .find(|t| t.write == WriteKind::Feature)
            .map(|t| t.len)
    }
}

/// Parse and validate a repository pack. `path_label` names the file in errors.
pub fn load_str(path_label: &str, text: &str) -> Result<Pack> {
    validate::parse(path_label, text, false).map_err(Into::into)
}

/// Parse and validate a pack, reporting the problem with file and field.
pub fn parse(path_label: &str, text: &str, user: bool) -> std::result::Result<Pack, PackProblem> {
    let mut pack = validate::parse(path_label, text, user)?;
    if user {
        pack.hash = hex::encode(&sha2::Sha256::digest(text.as_bytes()));
    }
    Ok(pack)
}

/// [`parse`] a user pack and check its own test vectors: the state a pack must be in before
/// it may reach a device. Returns the first problem.
pub fn parse_user(label: &str, text: &str) -> std::result::Result<Pack, PackProblem> {
    let pack = parse(label, text, true)?;
    match check_examples(&pack).into_iter().next() {
        Some(problem) => Err(problem),
        None => Ok(pack),
    }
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

/// Render every `[[example]]` of `pack` and compare it with the expected bytes. A pack that
/// sends lighting must have at least one; a pack of readings only has nothing to render.
pub fn check_examples(pack: &Pack) -> Vec<PackProblem> {
    let mut out = Vec::new();
    if pack.examples.is_empty() && (pack.direct.is_some() || !pack.modes.is_empty()) {
        out.push(PackProblem {
            file: pack.source.clone(),
            field: Some("example".to_owned()),
            message: "a pack with [direct] or [[mode]] needs at least one [[example]] with the \
                      bytes the device expects"
                .to_owned(),
        });
    }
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
                    .map(|p| hex::encode_spaced(&p.bytes))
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
                    hex::encode_spaced(&want.bytes),
                    if want.rest_is_padding { " .." } else { "" },
                    hex::encode_spaced(&got.bytes)
                )));
            }
        }
    }
    out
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
    // A pack's id is its driver name, so it must not be the name of a code driver either.
    let mut taken: BTreeSet<String> = super::HID_DETECTORS
        .iter()
        .map(|d| d.name().to_owned())
        .collect();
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
        match parse(&label, &text, true) {
            Ok(pack) if taken.contains(&pack.id) => problems.push(PackProblem {
                file: label,
                field: Some("id".to_owned()),
                message: format!(
                    "a driver named '{}' is already loaded; this file is ignored",
                    pack.id
                ),
            }),
            Ok(pack) => {
                // The same check as `orlum dev pack check`: a pack whose own test vectors
                // fail does not reach a device.
                let failed = check_examples(&pack);
                if failed.is_empty() {
                    taken.insert(pack.id.clone());
                    packs.push(pack);
                } else {
                    problems.extend(failed);
                }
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

/// An opened interface: the transport, and its raw report descriptor when it can be read.
pub type OpenedInterface = (Box<dyn Transport>, Result<Vec<u8>>);

/// Opens the interface a pack matched. Sends nothing.
pub type PackOpener =
    Arc<dyn Fn(&HidCandidate, &HidInterface) -> Result<OpenedInterface> + Send + Sync>;

/// The detector for one pack. Its name is the pack id.
pub struct PackDetector {
    pack: &'static Pack,
    /// `None` opens the real interface.
    opener: Option<PackOpener>,
}

impl PackDetector {
    pub fn new(pack: &'static Pack) -> Self {
        Self { pack, opener: None }
    }

    pub fn pack(&self) -> &'static Pack {
        self.pack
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
        c.as_hid().is_some_and(|h| self.pack.find(h).is_some())
    }

    fn identify(&self, c: &Candidate) -> Option<DeviceId> {
        c.as_hid().map(|h| h.id.clone())
    }

    fn known_kind(&self, c: &Candidate) -> Option<DeviceKind> {
        let (index, _) = self.pack.find(c.as_hid()?)?;
        self.pack.devices.get(index).map(|d| d.kind)
    }

    /// The pack names the device even before it opens. No zones or properties: those come
    /// from the open device.
    fn offline_info(&self, c: &Candidate) -> Option<DeviceInfo> {
        let h = c.as_hid()?;
        let (index, _) = self.pack.find(h)?;
        let d = self.pack.devices.get(index)?;
        Some(
            DeviceInfo::new(
                h.id.clone(),
                d.kind,
                d.vendor.clone(),
                d.name.clone(),
                format!("HID: {}", h.location),
            )
            .with_serial(h.serial.clone())
            .with_min_frame_interval(self.pack.min_frame_interval)
            .with_model(d.model.clone()),
        )
    }

    fn open(&self, c: &Candidate) -> Result<Box<dyn Device>> {
        let h = c
            .as_hid()
            .ok_or_else(|| Error::internal("pack driver: not a HID candidate"))?;
        open_hid(self.pack, h, self.opener.as_ref())
    }

    /// A user pack may change under the same id; the start of its hash tells them apart.
    fn claim_key(&self, _: &Candidate) -> u64 {
        self.pack
            .hash
            .get(..16)
            .and_then(|h| u64::from_str_radix(h, 16).ok())
            .unwrap_or(0)
    }
}

fn open_hid(
    pack: &'static Pack,
    h: &HidCandidate,
    opener: Option<&PackOpener>,
) -> Result<Box<dyn Device>> {
    let (index, iface) = pack.find(h).ok_or_else(|| {
        Error::unsupported(format!(
            "{} has no interface matching pack '{}'",
            h.id, pack.id
        ))
        .with_reason(orlum_core::reason::UNSUPPORTED)
    })?;
    let (transport, descriptor) = match opener {
        Some(open) => open(h, iface)?,
        None => {
            let t = super::open_device(h, iface, &format!("'{}'", pack.id))?;
            let d = t.report_descriptor();
            (Box::new(t) as Box<dyn Transport>, d)
        }
    };
    let descriptor = match descriptor {
        Ok(bytes) => Some(super::descriptor::ReportDescriptor::parse(&bytes)),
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
    let mut dev = device::PackHidDevice::new(pack, index, meta, transport)?;
    if let Some(d) = &descriptor {
        dev = dev.with_output_reports(
            d.reports_of(super::descriptor::ReportKind::Output)
                .map(|r| (r.id, 1 + r.byte_len()))
                .collect(),
        );
    }
    tracing::info!(
        device_id = %h.id,
        bus = "hid",
        driver = %pack.id,
        "protocol pack device opened"
    );
    Ok(Box::new(dev))
}

/// Build a detector table: code detectors, then one [`PackDetector`] per repository pack in
/// id order, then one per pack in `user`, then the generic detectors and LampArray. Leaked:
/// built once per bus, and once more for every pack a person adds or removes.
pub(crate) fn build_table(
    user: &[&'static Pack],
    rongyuan: Option<&super::rongyuan::RongyuanConfig>,
    opener: Option<&PackOpener>,
) -> &'static [&'static dyn Detector] {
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
    for pack in embedded().iter().chain(user.iter().copied()) {
        table.push(Box::leak(Box::new(PackDetector {
            pack,
            opener: opener.cloned(),
        })));
    }
    table.extend_from_slice(super::GENERIC_DETECTORS);
    table.push(&super::lamparray::DETECTOR);
    Box::leak(table.into_boxed_slice())
}

struct TableState {
    user: Vec<&'static Pack>,
    detectors: &'static [&'static dyn Detector],
}

/// The detector table of a HID bus, whose user packs can change while the bus runs
/// (runtime-device-packs D1).
pub struct PackTable {
    rongyuan: Option<super::rongyuan::RongyuanConfig>,
    opener: Option<PackOpener>,
    state: RwLock<TableState>,
}

impl PackTable {
    /// The table for a HID bus built from [`super::HidConfig`]: the repository drivers, and
    /// (with a user pack folder) the valid user packs. Records the problems of the rejected
    /// ones for [`load_report`].
    pub fn new(cfg: &super::HidConfig) -> Self {
        Self::with_opener(cfg, None)
    }

    /// [`PackTable::new`] whose packs open their interface through `opener`, so that tests
    /// of other crates can run packs without hardware.
    pub fn with_opener(cfg: &super::HidConfig, opener: Option<PackOpener>) -> Self {
        let mut user = Vec::new();
        if let Some(dir) = &cfg.user_packs_dir {
            let (packs, problems) = load_user_dir(dir);
            for problem in &problems {
                tracing::warn!(bus = "hid", %problem, "user protocol pack rejected");
            }
            for pack in packs {
                tracing::info!(bus = "hid", driver = %pack.id, file = %pack.source, hash = %pack.hash, "user protocol pack loaded (experimental)");
                user.push(&*Box::leak(Box::new(pack)));
            }
            *LAST_REPORT.lock().unwrap_or_else(PoisonError::into_inner) = problems;
        }
        let rongyuan = (!cfg.rongyuan.swap_color_flag.is_empty()).then(|| cfg.rongyuan.clone());
        let detectors = if user.is_empty() && rongyuan.is_none() && opener.is_none() {
            *super::HID_DETECTORS
        } else {
            build_table(&user, rongyuan.as_ref(), opener.as_ref())
        };
        Self {
            rongyuan,
            opener,
            state: RwLock::new(TableState { user, detectors }),
        }
    }

    fn read(&self) -> std::sync::RwLockReadGuard<'_, TableState> {
        self.state.read().unwrap_or_else(PoisonError::into_inner)
    }

    /// The table as it is now.
    pub fn detectors(&self) -> &'static [&'static dyn Detector] {
        self.read().detectors
    }

    /// The user packs in the table, trials included.
    pub fn user_packs(&self) -> Vec<&'static Pack> {
        self.read().user.clone()
    }

    /// Add a user pack. Its id must not be the name of a driver in the table. Devices are
    /// opened by the next scan, and only when the gate allows the pack.
    pub fn add(&self, pack: Pack) -> Result<&'static Pack> {
        let mut state = self.state.write().unwrap_or_else(PoisonError::into_inner);
        if state.detectors.iter().any(|d| d.name() == pack.id) {
            return Err(Error::already_exists(format!(
                "a driver named '{}' already exists",
                pack.id
            ))
            .with_hint("Give the pack another id."));
        }
        let pack: &'static Pack = Box::leak(Box::new(pack));
        state.user.push(pack);
        state.detectors = build_table(&state.user, self.rongyuan.as_ref(), self.opener.as_ref());
        Ok(pack)
    }

    /// Take the user pack `id` out of the table. `None` when there is none.
    pub fn remove(&self, id: &str) -> Option<&'static Pack> {
        let mut state = self.state.write().unwrap_or_else(PoisonError::into_inner);
        let at = state.user.iter().position(|p| p.id == id)?;
        let pack = state.user.remove(at);
        state.detectors = build_table(&state.user, self.rongyuan.as_ref(), self.opener.as_ref());
        Some(pack)
    }
}

#[cfg(test)]
mod tests;
