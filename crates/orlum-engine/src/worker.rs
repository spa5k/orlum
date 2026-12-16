// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Per-device worker: latest-frame slot, bounded command queue and deadline loop (design D2).

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock, RwLock, Weak};
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, Select, Sender, TrySendError};
use orlum_core::{
    DeviceId, DeviceInfo, DeviceKind, DeviceStatus, Error, LinearRgb, ModeSettings, OutputFormat,
    ParamValue, Result, Rgb, Rgbw, StatusInfo,
};
use orlum_drivers::{Detector, Device, Frame, Stability, classify_open_error};
use orlum_proto::types::{DeviceSummary, Notification};
use time::OffsetDateTime;

use crate::Engine;
use crate::config::OnExit;
use crate::events::{EventBus, lock};

/// Capacity of each worker's ordered command queue.
pub const COMMAND_QUEUE_CAPACITY: usize = 32;

const BACKOFF_START: Duration = Duration::from_millis(500);
const BACKOFF_MAX: Duration = Duration::from_secs(30);
/// Reopen schedule for a device whose last open failed with status `offline` (a wireless
/// peripheral asleep behind a receiver that stays plugged in, so no hotplug event will
/// announce its return): 5 s doubling to 60 s.
const OFFLINE_BACKOFF_START: Duration = Duration::from_secs(5);
const OFFLINE_BACKOFF_MAX: Duration = Duration::from_secs(60);

/// Floor for property polling and for volatile `property.changed` per device (design D5).
pub(crate) const PROPERTY_MIN_INTERVAL: Duration = Duration::from_secs(1);
/// Consecutive failed property reads before the device reports `error` (system-sensors spec).
const READ_STRIKES: u32 = 3;

/// Reply to a [`Command::ReadProperties`]: the values read (ids the device could not read are
/// missing).
pub(crate) type ReadReply = Result<BTreeMap<String, ParamValue>>;

/// The device description the engine publishes: the driver's info with its property
/// descriptors (add-device-capabilities design D4).
/// The `ok` status of an open device, with the driver's hint if it has one.
pub(crate) fn ok_status(dev: &dyn Device) -> StatusInfo {
    match dev.status_hint() {
        Some(hint) => StatusInfo::ok().with_hint(hint),
        None => StatusInfo::ok(),
    }
}

pub(crate) fn published_info(dev: &dyn Device) -> DeviceInfo {
    let mut info = dev.info().clone();
    info.properties = dev.properties();
    info
}

/// Per-device property cache and read-failure tracking.
#[derive(Default)]
struct PropState {
    /// Last value read of each property, and when (for the age rules and for clients).
    values: BTreeMap<String, (ParamValue, Instant, OffsetDateTime)>,
    poll_interval: Option<Duration>,
}

/// What the worker renders into a frame.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Render {
    /// sRGB colors: one color for every LED, or one per LED.
    Static(Vec<Rgb>),
    /// Linear-light effect frame, one color per LED.
    Linear(Vec<LinearRgb>),
}

/// Reply to a [`Command::Resize`]: the new device info, or `None` when the device has no
/// open handle (the count applies at the next open).
pub(crate) type ResizeReply = Result<Option<DeviceInfo>>;

pub(crate) enum Command {
    SetMode {
        index: usize,
        settings: ModeSettings,
        seq: u64,
    },
    /// Change a resizable zone's LED count (zone-resize design D5). Ordered with frames and
    /// mode changes through this queue.
    Resize {
        zone: String,
        len: usize,
        reply: Sender<ResizeReply>,
    },
    /// Read property values (add-device-capabilities design D4), ordered with frames.
    ReadProperties {
        ids: Vec<String>,
        reply: Sender<ReadReply>,
    },
    /// Write validated property values. `reply` is `None` for reapply-after-open writes.
    WriteProperties {
        values: Vec<(String, ParamValue)>,
        reply: Option<Sender<Result<()>>>,
    },
}

#[derive(Default)]
struct Progress {
    applied: u64,
    failed: u64,
    fail_msg: String,
}

/// Result of waiting for a submission to be written.
pub(crate) enum WaitResult {
    Applied,
    Failed(String),
    Timeout,
}

struct Slot {
    frame: Option<(Render, u64)>,
    /// A spent effect frame handed back for reuse ([`FrameSink::take_buffer`]), so a steady
    /// effect does not allocate a frame per tick.
    spare: Option<Vec<LinearRgb>>,
}

impl Slot {
    /// Keep `render`'s buffer for reuse if it is an effect frame and no spare is held yet.
    fn recycle(&mut self, render: Render) {
        if let Render::Linear(v) = render
            && self.spare.is_none()
        {
            self.spare = Some(v);
        }
    }
}

/// State shared between a worker thread, the engine and frame sinks.
pub(crate) struct WorkerShared {
    pub id: DeviceId,
    pub bus: &'static str,
    pub driver: &'static str,
    info: RwLock<DeviceInfo>,
    status: Mutex<StatusInfo>,
    /// Set once a real device handle has existed (the info is no longer synthesized).
    pub opened_once: AtomicBool,
    brightness: AtomicU32,
    slot: Mutex<Slot>,
    effect_epoch: AtomicU64,
    next_seq: AtomicU64,
    progress: Mutex<Progress>,
    progress_cv: Condvar,
    wake_tx: Sender<()>,
    cmd_tx: Sender<Command>,
    stop: AtomicBool,
    suspended: AtomicBool,
    reapply: AtomicBool,
    /// Retry the reopen immediately (rescan of a device without a handle).
    retry: AtomicBool,
    exit_action: Mutex<Option<OnExit>>,
    props: Mutex<PropState>,
    /// Set when the device's link went down outside a write (an SDK bridge host left); the
    /// worker fails the open device with it (add-sdk-bridges D3).
    link_error: Mutex<Option<Error>>,
    /// The kind the detector knew before any open (published without a handle), for the SDK
    /// bridge ownership rules.
    detected_kind: OnceLock<DeviceKind>,
    /// How the device was claimed when it was published (add-runtime-device-packs D1).
    claim: OnceLock<ClaimId>,
    /// The driver, or a part of the device, is untested.
    experimental: AtomicBool,
    /// [`orlum_drivers::Device::lighting_driver`] of the open device.
    lighting_driver: OnceLock<(&'static str, bool)>,
    /// Set when the worker has closed the device and returned.
    closed: Mutex<bool>,
    closed_cv: Condvar,
}

/// Which driver claimed a device, and how. A later scan that finds another claim closes the
/// device and opens it again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ClaimId {
    pub driver: &'static str,
    /// The gate let the driver open the device.
    pub allowed: bool,
    /// [`orlum_drivers::Detector::claim_key`].
    pub key: u64,
}

impl WorkerShared {
    pub(crate) fn new(
        info: DeviceInfo,
        status: StatusInfo,
        opened: bool,
        bus: &'static str,
        driver: &'static str,
    ) -> (Arc<Self>, Receiver<Command>, Receiver<()>) {
        let (cmd_tx, cmd_rx) = crossbeam_channel::bounded(COMMAND_QUEUE_CAPACITY);
        let (wake_tx, wake_rx) = crossbeam_channel::bounded(1);
        let shared = Arc::new(Self {
            id: info.id.clone(),
            bus,
            driver,
            info: RwLock::new(info),
            status: Mutex::new(status),
            opened_once: AtomicBool::new(opened),
            brightness: AtomicU32::new(1.0f32.to_bits()),
            slot: Mutex::new(Slot {
                frame: None,
                spare: None,
            }),
            effect_epoch: AtomicU64::new(0),
            next_seq: AtomicU64::new(1),
            progress: Mutex::new(Progress::default()),
            progress_cv: Condvar::new(),
            wake_tx,
            cmd_tx,
            stop: AtomicBool::new(false),
            suspended: AtomicBool::new(false),
            reapply: AtomicBool::new(false),
            retry: AtomicBool::new(false),
            exit_action: Mutex::new(None),
            props: Mutex::new(PropState::default()),
            link_error: Mutex::new(None),
            detected_kind: OnceLock::new(),
            claim: OnceLock::new(),
            experimental: AtomicBool::new(false),
            lighting_driver: OnceLock::new(),
            closed: Mutex::new(false),
            closed_cv: Condvar::new(),
        });
        (shared, cmd_rx, wake_rx)
    }

    /// Record the kind the detector knows without opening the device.
    pub(crate) fn set_detected_kind(&self, kind: DeviceKind) {
        let _ = self.detected_kind.set(kind);
    }

    /// Record whether the device is driven by untested code, and which part of it drives its
    /// lights. `dev` is the open device.
    pub(crate) fn set_driver_of(&self, detector: &dyn Detector, dev: Option<&dyn Device>) {
        self.experimental.store(
            detector.stability() == Stability::Experimental
                || dev.is_some_and(Device::experimental),
            Ordering::SeqCst,
        );
        if let Some(part) = dev.and_then(Device::lighting_driver) {
            self.lighting_driver.set(part).ok();
        }
    }

    /// The driver a person switches for this device, and whether it is on.
    pub(crate) fn driver_switch(&self) -> (&'static str, bool) {
        self.lighting_driver
            .get()
            .copied()
            .unwrap_or_else(|| (self.driver, self.claim.get().is_none_or(|c| c.allowed)))
    }

    /// Add what only the engine knows about the device's driver.
    pub(crate) fn describe_driver(&self, summary: &mut DeviceSummary) {
        let (driver, on) = self.driver_switch();
        summary.experimental = self.experimental.load(Ordering::SeqCst);
        summary.driver = Some(driver.to_owned());
        summary.switched_off = !on;
    }

    pub(crate) fn set_claim(&self, claim: ClaimId) {
        self.claim.set(claim).ok();
    }

    /// Whether `claim` is the one the device was published with.
    pub(crate) fn is_claimed_as(&self, claim: ClaimId) -> bool {
        self.claim.get().is_none_or(|c| *c == claim)
    }

    fn mark_closed(&self) {
        *lock(&self.closed) = true;
        self.closed_cv.notify_all();
    }

    /// Wait until the stopped worker has closed its device, at most `bound`.
    pub(crate) fn wait_closed(&self, bound: Duration) -> bool {
        let (closed, _) = self
            .closed_cv
            .wait_timeout_while(lock(&self.closed), bound, |closed| !*closed)
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *closed
    }

    /// The device's kind for the SDK bridge ownership rules: the real kind once a handle has
    /// existed, otherwise the detector's, otherwise unknown (`None`).
    pub(crate) fn ownership_kind(&self) -> Option<DeviceKind> {
        if self.opened_once.load(Ordering::SeqCst) {
            Some(self.info().kind)
        } else {
            self.detected_kind.get().copied()
        }
    }

    /// Record the open device's property poll interval (1 s floor).
    pub(crate) fn set_poll_interval(&self, interval: Option<Duration>) {
        lock(&self.props).poll_interval = interval.map(|d| d.max(PROPERTY_MIN_INTERVAL));
    }

    /// The device's property poll interval, if it has volatile properties.
    pub(crate) fn poll_interval(&self) -> Option<Duration> {
        lock(&self.props).poll_interval
    }

    /// Split `ids` into cached values still fresh and ids that need a device read. A volatile
    /// value is fresh while younger than the poll interval (or always, without one); any
    /// cached non-volatile value is fresh.
    pub(crate) fn cached(&self, ids: &[String]) -> (BTreeMap<String, ParamValue>, Vec<String>) {
        let info = self.info();
        let props = lock(&self.props);
        let mut fresh = BTreeMap::new();
        let mut stale = Vec::new();
        for id in ids {
            let volatile = info.property(id).is_some_and(|p| p.volatile);
            match props.values.get(id) {
                Some((v, at, _))
                    if !volatile || props.poll_interval.is_none_or(|i| at.elapsed() < i) =>
                {
                    fresh.insert(id.clone(), v.clone());
                }
                _ => stale.push(id.clone()),
            }
        }
        (fresh, stale)
    }

    /// Cached value of one property, whatever its age.
    pub(crate) fn cached_value(&self, id: &str) -> Option<ParamValue> {
        lock(&self.props).values.get(id).map(|(v, ..)| v.clone())
    }

    /// The last value read of one property and when, for a property that cannot be read now.
    pub(crate) fn last_reading(&self, id: &str) -> Option<(ParamValue, OffsetDateTime)> {
        lock(&self.props)
            .values
            .get(id)
            .map(|(v, _, at)| (v.clone(), *at))
    }

    /// Queue a property read. The returned receiver gets the worker's reply.
    pub(crate) fn send_read_properties(&self, ids: Vec<String>) -> Result<Receiver<ReadReply>> {
        let (reply, rx) = crossbeam_channel::bounded(1);
        self.send_command(Command::ReadProperties { ids, reply })?;
        Ok(rx)
    }

    /// Queue a property write; with `want_reply`, the receiver gets the worker's result.
    pub(crate) fn send_write_properties(
        &self,
        values: Vec<(String, ParamValue)>,
        want_reply: bool,
    ) -> Result<Option<Receiver<Result<()>>>> {
        let (reply, rx) = if want_reply {
            let (tx, rx) = crossbeam_channel::bounded(1);
            (Some(tx), Some(rx))
        } else {
            (None, None)
        };
        self.send_command(Command::WriteProperties { values, reply })?;
        Ok(rx)
    }

    fn send_command(&self, cmd: Command) -> Result<()> {
        match self.cmd_tx.try_send(cmd) {
            Ok(()) => {
                self.wake();
                Ok(())
            }
            Err(TrySendError::Full(_)) => Err(Error::device_io(format!(
                "command queue of device '{}' is full",
                self.id
            ))
            .with_reason(orlum_core::reason::QUEUE_FULL)
            .with_hint("The device is not keeping up; retry later.")),
            Err(TrySendError::Disconnected(_)) => Err(Error::device_io(format!(
                "worker of device '{}' has stopped",
                self.id
            ))),
        }
    }

    pub(crate) fn info(&self) -> DeviceInfo {
        self.info
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    pub(crate) fn status(&self) -> StatusInfo {
        lock(&self.status).clone()
    }

    pub(crate) fn summary(&self) -> DeviceSummary {
        let mut summary = DeviceSummary::from_info(&self.info(), &self.status());
        self.describe_driver(&mut summary);
        summary
    }

    fn set_info(&self, info: DeviceInfo) {
        *self
            .info
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = info;
    }

    /// Returns `true` if the status changed.
    pub(crate) fn set_status(&self, status: StatusInfo) -> bool {
        let mut cur = lock(&self.status);
        if *cur == status {
            false
        } else {
            *cur = status;
            true
        }
    }

    pub(crate) fn set_brightness(&self, b: f32) {
        self.brightness.store(b.to_bits(), Ordering::SeqCst);
    }

    fn brightness(&self) -> f32 {
        f32::from_bits(self.brightness.load(Ordering::SeqCst))
    }

    fn wake(&self) {
        let _ = self.wake_tx.try_send(());
    }

    fn seq(&self) -> u64 {
        self.next_seq.fetch_add(1, Ordering::SeqCst)
    }

    /// Replace the latest-frame slot with a static frame.
    pub(crate) fn submit_static(&self, colors: Vec<Rgb>) -> u64 {
        let seq = self.seq();
        lock(&self.slot).frame = Some((Render::Static(colors), seq));
        self.wake();
        seq
    }

    fn submit_effect(&self, epoch: u64, frame: Vec<LinearRgb>) {
        let mut slot = lock(&self.slot);
        if self.effect_epoch.load(Ordering::SeqCst) != epoch {
            slot.recycle(Render::Linear(frame));
            return;
        }
        let seq = self.seq();
        if let Some((old, _)) = slot.frame.replace((Render::Linear(frame), seq)) {
            slot.recycle(old);
        }
        drop(slot);
        self.wake();
    }

    /// An empty frame buffer, reusing a spent one when the worker has handed one back.
    fn take_buffer(&self) -> Vec<LinearRgb> {
        let mut v = lock(&self.slot).spare.take().unwrap_or_default();
        v.clear();
        v
    }

    /// Invalidate every outstanding [`FrameSink`] and return the new epoch.
    pub(crate) fn bump_epoch(&self) -> u64 {
        let _slot = lock(&self.slot);
        self.effect_epoch.fetch_add(1, Ordering::SeqCst) + 1
    }

    pub(crate) fn sink(self: &Arc<Self>, epoch: u64) -> FrameSink {
        FrameSink {
            shared: Arc::clone(self),
            epoch,
        }
    }

    /// Queue a mode change, dropping any not-yet-written frame (it is older than the mode).
    pub(crate) fn send_mode(&self, index: usize, settings: ModeSettings) -> Result<u64> {
        let seq = self.seq();
        let mut slot = lock(&self.slot);
        match self.cmd_tx.try_send(Command::SetMode {
            index,
            settings,
            seq,
        }) {
            Ok(()) => {
                slot.frame = None;
                drop(slot);
                self.wake();
                Ok(seq)
            }
            Err(TrySendError::Full(_)) => Err(Error::device_io(format!(
                "command queue of device '{}' is full",
                self.id
            ))
            .with_reason(orlum_core::reason::QUEUE_FULL)
            .with_hint("The device is not keeping up; retry later.")),
            Err(TrySendError::Disconnected(_)) => Err(Error::device_io(format!(
                "worker of device '{}' has stopped",
                self.id
            ))),
        }
    }

    /// Queue a zone resize. The returned receiver gets the worker's reply.
    pub(crate) fn send_resize(&self, zone: String, len: usize) -> Result<Receiver<ResizeReply>> {
        let (reply, rx) = crossbeam_channel::bounded(1);
        match self.cmd_tx.try_send(Command::Resize { zone, len, reply }) {
            Ok(()) => {
                self.wake();
                Ok(rx)
            }
            Err(TrySendError::Full(_)) => Err(Error::device_io(format!(
                "command queue of device '{}' is full",
                self.id
            ))
            .with_reason(orlum_core::reason::QUEUE_FULL)
            .with_hint("The device is not keeping up; retry later.")),
            Err(TrySendError::Disconnected(_)) => Err(Error::device_io(format!(
                "worker of device '{}' has stopped",
                self.id
            ))),
        }
    }

    pub(crate) fn wait_for(&self, seq: u64, deadline: Instant) -> WaitResult {
        let mut p = lock(&self.progress);
        loop {
            if p.applied >= seq {
                return WaitResult::Applied;
            }
            if p.failed >= seq {
                return WaitResult::Failed(p.fail_msg.clone());
            }
            let now = Instant::now();
            if now >= deadline {
                return WaitResult::Timeout;
            }
            p = self
                .progress_cv
                .wait_timeout(p, deadline - now)
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .0;
        }
    }

    fn mark_applied(&self, seq: u64) {
        let mut p = lock(&self.progress);
        p.applied = p.applied.max(seq);
        drop(p);
        self.progress_cv.notify_all();
    }

    fn mark_failed(&self, seq: u64, msg: &str) {
        let mut p = lock(&self.progress);
        if seq > p.applied {
            p.failed = p.failed.max(seq);
            msg.clone_into(&mut p.fail_msg);
        }
        drop(p);
        self.progress_cv.notify_all();
    }

    pub(crate) fn set_suspended(&self, suspended: bool) {
        self.suspended.store(suspended, Ordering::SeqCst);
        if !suspended {
            self.reapply.store(true, Ordering::SeqCst);
        }
        self.wake();
    }

    /// Ask the worker to retry its reopen now (no effect while the device is open).
    pub(crate) fn retry_open(&self) {
        self.retry.store(true, Ordering::SeqCst);
        self.wake();
    }

    /// The device's link went down: the worker closes the device and reports `e` (classified,
    /// so an `offline` error gives status `offline` without a `device.error` event).
    pub(crate) fn link_lost(&self, e: Error) {
        *lock(&self.link_error) = Some(e);
        self.wake();
    }

    pub(crate) fn request_stop(&self, action: OnExit) {
        *lock(&self.exit_action) = Some(action);
        self.stop.store(true, Ordering::SeqCst);
        self.wake();
    }
}

/// Handle into one device's latest-frame slot, given to effect providers. A sink stops
/// working as soon as the device's source changes.
#[derive(Clone)]
pub struct FrameSink {
    shared: Arc<WorkerShared>,
    epoch: u64,
}

impl FrameSink {
    /// Replace the device's latest-frame slot with a linear frame (one color per LED). The
    /// worker applies brightness and quantizes to the device format.
    pub fn submit(&self, frame: Vec<LinearRgb>) {
        self.shared.submit_effect(self.epoch, frame);
    }

    /// An empty buffer for the next frame. The worker hands spent frames back, so filling
    /// this and passing it to [`FrameSink::submit`] reuses their allocations.
    pub fn take_buffer(&self) -> Vec<LinearRgb> {
        self.shared.take_buffer()
    }

    /// Device this sink writes to.
    pub fn device_id(&self) -> &DeviceId {
        &self.shared.id
    }

    /// Bus of the device this sink writes to, for its log events.
    pub fn bus(&self) -> &'static str {
        self.shared.bus
    }

    /// Driver of the device this sink writes to, for its log events.
    pub fn driver(&self) -> &'static str {
        self.shared.driver
    }

    /// Whether frames submitted through this sink still reach the device.
    pub fn is_active(&self) -> bool {
        self.shared.effect_epoch.load(Ordering::SeqCst) == self.epoch
    }
}

/// Quantized frame as written to the device.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Encoded {
    Rgb(Vec<Rgb>),
    Rgbw(Vec<Rgbw>),
}

impl Default for Encoded {
    fn default() -> Self {
        Self::Rgb(Vec::new())
    }
}

impl Encoded {
    /// The RGB buffer, switching an RGBW buffer over (dropping its allocation).
    fn rgb_mut(&mut self) -> &mut Vec<Rgb> {
        if let Self::Rgbw(_) = self {
            *self = Self::Rgb(Vec::new());
        }
        match self {
            Self::Rgb(v) => v,
            Self::Rgbw(_) => unreachable!("switched to RGB above"),
        }
    }

    /// The RGBW buffer, switching an RGB buffer over (dropping its allocation).
    fn rgbw_mut(&mut self) -> &mut Vec<Rgbw> {
        if let Self::Rgb(_) = self {
            *self = Self::Rgbw(Vec::new());
        }
        match self {
            Self::Rgbw(v) => v,
            Self::Rgb(_) => unreachable!("switched to RGBW above"),
        }
    }

    fn as_frame(&self) -> Frame<'_> {
        match self {
            Self::Rgb(v) => Frame::Rgb(v),
            Self::Rgbw(v) => Frame::Rgbw(v),
        }
    }
}

/// Convert to linear light, scale by brightness, re-encode to sRGB and quantize into `out`,
/// reusing its allocation.
fn encode_into(render: &Render, info: &DeviceInfo, brightness: f32, out: &mut Encoded) {
    let n = info.led_count();
    let format = info.caps.output_format;
    let b = brightness.clamp(0.0, 1.0);
    let scale = |c: LinearRgb| LinearRgb::new(c.r * b, c.g * b, c.b * b);
    match (render, format) {
        (Render::Static(colors), OutputFormat::Rgb) if b >= 1.0 => {
            fill(out.rgb_mut(), colors, n, true, Rgb::BLACK, |c| c);
        }
        (Render::Static(colors), OutputFormat::Rgb) => {
            fill(out.rgb_mut(), colors, n, true, Rgb::BLACK, |c| {
                scale(c.to_linear()).to_rgb()
            });
        }
        (Render::Static(colors), OutputFormat::Rgbw) => {
            fill(out.rgbw_mut(), colors, n, true, Rgb::BLACK, |c| {
                scale(c.to_linear()).to_rgbw()
            });
        }
        (Render::Linear(frame), OutputFormat::Rgb) => {
            fill(out.rgb_mut(), frame, n, false, LinearRgb::BLACK, |c| {
                scale(c).to_rgb()
            });
        }
        (Render::Linear(frame), OutputFormat::Rgbw) => {
            fill(out.rgbw_mut(), frame, n, false, LinearRgb::BLACK, |c| {
                scale(c).to_rgbw()
            });
        }
    }
}

/// Fill `out` with `n` converted colours: `src` cut or padded with `pad` to `n`, or, when
/// `broadcast` is set and `src` has one colour, that colour on every LED.
fn fill<S: Copy, T: Copy>(
    out: &mut Vec<T>,
    src: &[S],
    n: usize,
    broadcast: bool,
    pad: S,
    convert: impl Fn(S) -> T,
) {
    out.clear();
    match src {
        [one] if broadcast => out.resize(n, convert(*one)),
        _ => {
            out.extend(src.iter().take(n).map(|&c| convert(c)));
            out.resize(n, convert(pad));
        }
    }
}

struct Backoff {
    attempt: u32,
}

impl Backoff {
    fn next(&mut self) -> Duration {
        self.next_in(BACKOFF_START, BACKOFF_MAX)
    }

    /// Next delay, on the slower `offline` schedule when `offline` is set.
    fn next_for(&mut self, offline: bool) -> Duration {
        if offline {
            self.next_in(OFFLINE_BACKOFF_START, OFFLINE_BACKOFF_MAX)
        } else {
            self.next()
        }
    }

    fn next_in(&mut self, start: Duration, max: Duration) -> Duration {
        let base = start.saturating_mul(1u32 << self.attempt.min(16)).min(max);
        self.attempt = self.attempt.saturating_add(1);
        let jitter = 1.0 + (fastrand::f64() * 0.4 - 0.2);
        base.mul_f64(jitter)
    }

    fn reset(&mut self) {
        self.attempt = 0;
    }
}

#[derive(Clone)]
enum Current {
    Frame(Render),
    Mode(usize, ModeSettings),
}

/// Everything a worker thread owns.
pub(crate) struct WorkerCtx {
    pub shared: Arc<WorkerShared>,
    pub cmd_rx: Receiver<Command>,
    pub wake_rx: Receiver<()>,
    pub events: Arc<EventBus>,
    pub engine: Weak<Engine>,
    pub reopen: Box<dyn Fn() -> Result<Box<dyn Device>> + Send>,
}

pub(crate) struct Worker {
    ctx: WorkerCtx,
    dev: Option<Box<dyn Device>>,
    current: Option<Current>,
    dirty: bool,
    dirty_seq: u64,
    force: bool,
    needs_direct: bool,
    frame_mode: bool,
    last_write: Option<Instant>,
    last_encoded: Option<Encoded>,
    /// The buffer the next frame is encoded into; swapped with `last_encoded` after a write
    /// so the pair is reused frame after frame.
    spare_encoded: Option<Encoded>,
    backoff: Backoff,
    next_reopen: Option<Instant>,
    error_episode: bool,
    /// Reopened, but the forced reapply has not been written yet.
    recovering: bool,
    /// When volatile properties were last considered for polling.
    last_poll: Option<Instant>,
    /// Volatile changes not yet announced (at most one notification per second).
    volatile_pending: BTreeMap<String, ParamValue>,
    last_volatile_emit: Option<Instant>,
    /// Consecutive failed property reads.
    read_failures: u32,
    /// The current `error` status was set by failed reads (cleared by the next good read).
    read_error: bool,
}

/// Run the worker loop on the current thread until it is stopped.
///
/// Every event the worker emits runs inside a `device` span that carries `device_id`, `bus`
/// and `driver` (AGENTS.md, Logging Conventions), so the events themselves do not repeat them.
pub(crate) fn run(ctx: WorkerCtx, dev: Option<Box<dyn Device>>) {
    let _span = tracing::info_span!(
        "device",
        device_id = %ctx.shared.id,
        bus = ctx.shared.bus,
        driver = ctx.shared.driver
    )
    .entered();
    let mut w = Worker::new(ctx, dev);
    if w.dev.is_none() {
        let offline = w.shared().status().status == DeviceStatus::Offline;
        w.next_reopen = Some(Instant::now() + w.backoff.next_for(offline));
    }
    w.run();
    w.shared().mark_closed();
}

impl Worker {
    fn new(ctx: WorkerCtx, dev: Option<Box<dyn Device>>) -> Self {
        Self {
            ctx,
            current: None,
            dirty: false,
            dirty_seq: 0,
            force: false,
            needs_direct: true,
            frame_mode: false,
            last_write: None,
            last_encoded: None,
            spare_encoded: None,
            backoff: Backoff { attempt: 0 },
            next_reopen: None,
            error_episode: false,
            recovering: false,
            last_poll: None,
            volatile_pending: BTreeMap::new(),
            last_volatile_emit: None,
            read_failures: 0,
            read_error: false,
            dev,
        }
    }

    /// A worker for an open device that the caller drives by hand with
    /// [`Worker::take_frame`] and [`Worker::apply_current`] instead of [`run`] (tests and
    /// benches). It has no engine, and a reopen fails.
    pub(crate) fn detached(dev: Box<dyn Device>) -> (Self, Arc<WorkerShared>) {
        let (shared, cmd_rx, wake_rx) = WorkerShared::new(
            dev.info().clone(),
            StatusInfo::new(DeviceStatus::Ok),
            true,
            "virtual",
            "detached",
        );
        let ctx = WorkerCtx {
            shared: Arc::clone(&shared),
            cmd_rx,
            wake_rx,
            events: Arc::new(EventBus::default()),
            engine: Weak::new(),
            reopen: Box::new(|| Err(Error::internal("a detached worker cannot reopen"))),
        };
        (Self::new(ctx, Some(dev)), shared)
    }

    fn shared(&self) -> &WorkerShared {
        &self.ctx.shared
    }

    fn run(&mut self) {
        loop {
            while self.ctx.wake_rx.try_recv().is_ok() {}
            if self.shared().stop.load(Ordering::SeqCst) {
                self.finish();
                return;
            }
            let suspended = self.shared().suspended.load(Ordering::SeqCst);
            if self.shared().reapply.swap(false, Ordering::SeqCst) {
                self.force = true;
                self.dirty = self.current.is_some();
                if self.dev.is_none() {
                    self.next_reopen = Some(Instant::now());
                }
            }

            if self.shared().retry.swap(false, Ordering::SeqCst) && self.dev.is_none() {
                self.next_reopen = Some(Instant::now());
            }

            let link_error = lock(&self.ctx.shared.link_error).take();
            if let Some(e) = link_error
                && self.dev.is_some()
            {
                self.fail(&e);
            }

            // Commands first, in order, so a mode change and a frame after it stay ordered.
            while let Ok(cmd) = self.ctx.cmd_rx.try_recv() {
                match cmd {
                    Command::SetMode {
                        index,
                        settings,
                        seq,
                    } => {
                        self.current = Some(Current::Mode(index, settings));
                        self.dirty = true;
                        self.dirty_seq = seq;
                        if self.dev.is_some() && !suspended {
                            self.apply_current();
                        }
                    }
                    Command::Resize { zone, len, reply } => {
                        let r = self.resize(&zone, len);
                        let _ = reply.send(r);
                    }
                    Command::ReadProperties { ids, reply } => {
                        let r = self.read_props(&ids);
                        let _ = reply.send(r);
                    }
                    Command::WriteProperties { values, reply } => {
                        let r = self.write_props(values);
                        if let Err(e) = &r {
                            tracing::warn!(
                                error = %e,
                                "property write failed"
                            );
                        }
                        if let Some(reply) = reply {
                            let _ = reply.send(r);
                        }
                    }
                }
            }

            self.take_frame();

            let now = Instant::now();
            if self.dev.is_none() && !suspended && self.next_reopen.is_some_and(|t| now >= t) {
                self.try_reopen();
            }

            if self.dev.is_some() && !suspended {
                if self.dirty {
                    let due = match self.current {
                        Some(Current::Frame(_)) => self.next_frame_at().is_none_or(|t| now >= t),
                        _ => true,
                    };
                    if due {
                        self.apply_current();
                    }
                } else if let Some(t) = self.keepalive_at()
                    && now >= t
                {
                    self.keepalive();
                }
            }

            if self.dev.is_some() && !suspended {
                self.poll_properties(now);
            }
            self.flush_volatile(now);

            // Sleep until the next deadline or until woken by a command/frame/control.
            let deadline = if suspended {
                None
            } else if self.dev.is_none() {
                self.next_reopen
            } else if self.dirty {
                match self.current {
                    Some(Current::Frame(_)) => {
                        Some(self.next_frame_at().unwrap_or_else(Instant::now))
                    }
                    _ => Some(Instant::now()),
                }
            } else {
                self.keepalive_at()
            };
            let deadline = match (deadline, self.property_deadline(suspended)) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            };
            if let Some(d) = deadline
                && d <= Instant::now()
            {
                continue;
            }
            let mut sel = Select::new();
            sel.recv(&self.ctx.cmd_rx);
            sel.recv(&self.ctx.wake_rx);
            match deadline {
                Some(d) => {
                    let _ = sel.ready_deadline(d);
                }
                None => {
                    sel.ready();
                }
            }
        }
    }

    /// Resize a zone on the open device. Records only (no hardware write); the current
    /// frame is re-encoded at the new length on the next pass.
    fn resize(&mut self, zone: &str, len: usize) -> ResizeReply {
        let Some(dev) = self.dev.as_mut() else {
            return Ok(None);
        };
        let old_range = dev.info().zone_range(zone).ok();
        dev.resize_zone(zone, len)?;
        let info = published_info(dev.as_ref());
        // Refit a per-LED static frame now so the next write is not padded with black.
        if let (Some(range), Some(Current::Frame(Render::Static(colors)))) =
            (old_range, self.current.as_mut())
        {
            *colors = crate::zones::refit_zone_colors(colors, range, len);
        }
        tracing::info!(zone, len, "zone resized");
        self.ctx.shared.set_info(info.clone());
        self.forget_encoded();
        if matches!(self.current, Some(Current::Frame(_))) {
            self.force = true;
            self.dirty = true;
        }
        Ok(Some(info))
    }

    /// Read properties from the open device, update the cache and announce changes.
    fn read_props(&mut self, ids: &[String]) -> ReadReply {
        let Some(dev) = self.dev.as_mut() else {
            return Err(Error::device_io(format!(
                "device '{}' is not available",
                self.ctx.shared.id
            ))
            .with_reason(orlum_core::reason::OFFLINE));
        };
        let refs: Vec<&str> = ids.iter().map(String::as_str).collect();
        match dev.read_properties(&refs) {
            Ok(values) => {
                let got: BTreeMap<String, ParamValue> = values
                    .into_iter()
                    .filter(|(id, _)| ids.contains(id))
                    .collect();
                // No reading is not a failure: an idle wireless mouse or a headset that is
                // switched off has none to give.
                self.read_succeeded();
                self.record_values(&got, false);
                Ok(got)
            }
            Err(e) => {
                self.read_failed(&e.to_string());
                Err(e)
            }
        }
    }

    /// Write validated values; on success the cache is updated and the write announced.
    fn write_props(&mut self, values: Vec<(String, ParamValue)>) -> Result<()> {
        let Some(dev) = self.dev.as_mut() else {
            return Err(Error::device_io(format!(
                "device '{}' is not available",
                self.ctx.shared.id
            ))
            .with_reason(orlum_core::reason::OFFLINE));
        };
        dev.write_properties(&values)?;
        tracing::info!(
            properties = %values.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>().join(","),
            "properties written"
        );
        let map: BTreeMap<String, ParamValue> = values.into_iter().collect();
        self.record_values(&map, true);
        Ok(())
    }

    /// Update the cache. Changed non-volatile values (and every written value) are announced
    /// at once; changed volatile readings are coalesced to one notification per second.
    fn record_values(&mut self, values: &BTreeMap<String, ParamValue>, written: bool) {
        if values.is_empty() {
            return;
        }
        let info = self.ctx.shared.info();
        let now = Instant::now();
        let mut immediate = BTreeMap::new();
        {
            let mut props = lock(&self.ctx.shared.props);
            for (id, v) in values {
                let read_at = OffsetDateTime::now_utc();
                let prev = props.values.insert(id.clone(), (v.clone(), now, read_at));
                let changed = prev.is_some_and(|(p, ..)| &p != v);
                let volatile = info.property(id).is_some_and(|p| p.volatile);
                if written || (changed && !volatile) {
                    immediate.insert(id.clone(), v.clone());
                } else if changed {
                    self.volatile_pending.insert(id.clone(), v.clone());
                }
            }
        }
        if !immediate.is_empty() {
            self.ctx.events.publish(Notification::PropertyChanged {
                id: self.ctx.shared.id.clone(),
                values: immediate,
            });
        }
        self.flush_volatile(now);
    }

    fn flush_volatile(&mut self, now: Instant) {
        if self.volatile_pending.is_empty()
            || self
                .last_volatile_emit
                .is_some_and(|t| now < t + PROPERTY_MIN_INTERVAL)
        {
            return;
        }
        self.last_volatile_emit = Some(now);
        let values = std::mem::take(&mut self.volatile_pending);
        self.ctx
            .events
            .publish_volatile(Notification::PropertyChanged {
                id: self.ctx.shared.id.clone(),
                values,
            });
    }

    /// Poll volatile properties at the device's interval, but only while a subscriber named
    /// `property.changed` (design D5): otherwise nothing is sent to the device.
    fn poll_properties(&mut self, now: Instant) {
        let Some(interval) = self.ctx.shared.poll_interval() else {
            return;
        };
        if self.last_poll.is_some_and(|t| now < t + interval) {
            return;
        }
        self.last_poll = Some(now);
        if !self.ctx.events.has_volatile_subscriber() {
            return;
        }
        let ids: Vec<String> = self
            .ctx
            .shared
            .info()
            .properties
            .iter()
            .filter(|p| p.volatile)
            .map(|p| p.id.clone())
            .collect();
        if !ids.is_empty() {
            let _ = self.read_props(&ids);
        }
    }

    /// Next wake-up needed for property polling or a coalesced volatile notification.
    fn property_deadline(&self, suspended: bool) -> Option<Instant> {
        let poll = if suspended || self.dev.is_none() {
            None
        } else {
            self.ctx
                .shared
                .poll_interval()
                .map(|i| self.last_poll.map_or_else(Instant::now, |t| t + i))
        };
        let flush = (!self.volatile_pending.is_empty()).then(|| {
            self.last_volatile_emit
                .map_or_else(Instant::now, |t| t + PROPERTY_MIN_INTERVAL)
        });
        match (poll, flush) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    /// Three failed reads in a row put the device in `error` (system-sensors spec).
    fn read_failed(&mut self, msg: &str) {
        self.read_failures = self.read_failures.saturating_add(1);
        tracing::debug!(
            failures = self.read_failures,
            error = msg,
            "property read failed"
        );
        if self.read_failures >= READ_STRIKES
            && !self.read_error
            && self.shared().status().status == DeviceStatus::Ok
        {
            self.read_error = true;
            tracing::warn!(error = msg, "property reads keep failing");
            let status = StatusInfo::new(DeviceStatus::Error).with_hint(format!(
                "Readings failed {READ_STRIKES} times in a row ({msg}). They recover on the next successful read; if not, check the device or its driver."
            ));
            if self.shared().set_status(status) {
                self.ctx.events.publish(Notification::DeviceChanged {
                    device: self.shared().summary(),
                });
            }
        }
    }

    fn read_succeeded(&mut self) {
        self.read_failures = 0;
        if self.read_error {
            self.read_error = false;
            if self.shared().set_status(self.ok_status()) {
                self.ctx.events.publish(Notification::DeviceChanged {
                    device: self.shared().summary(),
                });
            }
        }
    }

    /// `ok`, with the open device's hint.
    fn ok_status(&self) -> StatusInfo {
        self.dev.as_deref().map_or_else(StatusInfo::ok, ok_status)
    }

    fn next_frame_at(&self) -> Option<Instant> {
        let interval = self.dev.as_ref()?.info().min_frame_interval;
        self.last_write.map(|t| t + interval)
    }

    fn keepalive_at(&self) -> Option<Instant> {
        if !self.frame_mode || self.last_encoded.is_none() {
            return None;
        }
        let ka = self.dev.as_ref()?.info().keepalive_interval?;
        self.last_write.map(|t| t + ka)
    }

    /// Make the latest submitted frame current, handing the frame it replaces back to the
    /// slot for reuse.
    pub(crate) fn take_frame(&mut self) {
        let mut slot = lock(&self.ctx.shared.slot);
        if let Some((render, seq)) = slot.frame.take() {
            if let Some(Current::Frame(old)) = self.current.replace(Current::Frame(render)) {
                slot.recycle(old);
            }
            self.dirty = true;
            self.dirty_seq = seq;
        }
    }

    /// Forget the last written frame (the next write is not compared with it), keeping its
    /// buffer for reuse.
    fn forget_encoded(&mut self) {
        if let Some(enc) = self.last_encoded.take() {
            self.spare_encoded.get_or_insert(enc);
        }
    }

    pub(crate) fn apply_current(&mut self) {
        // Taken out and put back rather than cloned: a frame is written every tick.
        let Some(current) = self.current.take() else {
            self.dirty = false;
            return;
        };
        let result = match &current {
            Current::Mode(index, settings) => self.write_mode(*index, settings),
            Current::Frame(render) => self.write_frame(render),
        };
        self.current = Some(current);
        match result {
            Ok(()) => {
                self.dirty = false;
                self.force = false;
                self.shared().mark_applied(self.dirty_seq);
                if self.recovering {
                    self.recovered();
                }
            }
            Err(e) => self.fail(&e),
        }
    }

    /// The device works again: status `ok`, hint cleared, `device.changed`, episode over.
    fn recovered(&mut self) {
        self.recovering = false;
        self.error_episode = false;
        self.backoff.reset();
        if self.shared().set_status(self.ok_status()) {
            self.ctx.events.publish(Notification::DeviceChanged {
                device: self.shared().summary(),
            });
        }
    }

    fn write_mode(&mut self, index: usize, settings: &ModeSettings) -> Result<()> {
        let Some(dev) = self.dev.as_mut() else {
            return Ok(());
        };
        dev.set_mode(index, settings)?;
        let is_direct = dev
            .info()
            .modes
            .get(index)
            .is_some_and(|m| m.name.eq_ignore_ascii_case("Direct"));
        self.needs_direct = !is_direct;
        self.frame_mode = false;
        self.forget_encoded();
        Ok(())
    }

    fn write_frame(&mut self, render: &Render) -> Result<()> {
        let brightness = self.shared().brightness();
        let Some(dev) = self.dev.as_mut() else {
            return Ok(());
        };
        if self.needs_direct {
            if dev.info().caps.direct
                && let Ok((idx, _)) = dev.info().mode_by_name_ignore_case("Direct")
            {
                dev.set_mode(idx, &ModeSettings::default())?;
            }
            self.needs_direct = false;
        }
        let mut encoded = self.spare_encoded.take().unwrap_or_default();
        encode_into(render, dev.info(), brightness, &mut encoded);
        self.frame_mode = true;
        if !self.force && self.last_encoded.as_ref() == Some(&encoded) {
            self.spare_encoded = Some(encoded);
            return Ok(());
        }
        if let Err(e) = dev.write_frame(encoded.as_frame()) {
            self.spare_encoded = Some(encoded);
            return Err(e);
        }
        self.last_write = Some(Instant::now());
        self.spare_encoded = self.last_encoded.replace(encoded);
        Ok(())
    }

    fn keepalive(&mut self) {
        let (Some(dev), Some(enc)) = (self.dev.as_mut(), self.last_encoded.as_ref()) else {
            return;
        };
        match dev.write_frame(enc.as_frame()) {
            Ok(()) => {
                self.last_write = Some(Instant::now());
                if self.recovering {
                    self.recovered();
                }
            }
            Err(e) => self.fail(&e),
        }
    }

    fn fail(&mut self, e: &Error) {
        let id = self.shared().id.clone();
        tracing::warn!(
            error = %e,
            "device write failed; reopening"
        );
        self.shared().mark_failed(self.dirty_seq, &e.to_string());
        // A bridge device that is unreachable for now (host gone, vendor app stopped) is
        // `offline` with the hint and no `device.error` event (add-sdk-bridges D3). Other
        // buses keep reporting `error`.
        let offline = self.shared().bus == orlum_drivers::sdk::BUS
            && classify_open_error(e) == Some(DeviceStatus::Offline);
        if offline {
            let hint = e.hint().map_or_else(|| e.to_string(), str::to_owned);
            if self
                .shared()
                .set_status(StatusInfo::new(DeviceStatus::Offline).with_hint(hint))
            {
                self.ctx.events.publish(Notification::DeviceChanged {
                    device: self.shared().summary(),
                });
            }
        } else {
            self.shared()
                .set_status(StatusInfo::new(DeviceStatus::Error).with_hint(e.to_string()));
        }
        if !self.error_episode && !offline {
            self.error_episode = true;
            self.ctx.events.publish(Notification::DeviceError {
                id,
                code: orlum_core::ErrorCode::DeviceIo,
                message: e.to_string(),
            });
        }
        if let Some(mut dev) = self.dev.take() {
            let _ = dev.close();
        }
        self.dirty = self.current.is_some();
        self.next_reopen = Some(Instant::now() + self.backoff.next());
    }

    fn try_reopen(&mut self) {
        match (self.ctx.reopen)() {
            Ok(dev) => {
                let info = published_info(dev.as_ref());
                tracing::info!("device reopened");
                self.shared().set_info(info);
                self.shared()
                    .set_poll_interval(dev.property_poll_interval());
                self.dev = Some(dev);
                self.next_reopen = None;
                self.needs_direct = true;
                self.force = true;
                self.forget_encoded();
                self.dirty = self.current.is_some();
                if self.dirty {
                    // Declared `ok` once the forced reapply is written.
                    self.recovering = true;
                } else {
                    self.recovered();
                }
                let initial = !self.shared().opened_once.swap(true, Ordering::SeqCst);
                if let Some(engine) = self.ctx.engine.upgrade() {
                    engine.device_opened(&self.ctx.shared, initial);
                }
            }
            Err(e) => {
                tracing::debug!(
                    error = %e,
                    "reopen failed"
                );
                let status = match classify_open_error(&e) {
                    Some(s) => {
                        let hint = self
                            .ctx
                            .engine
                            .upgrade()
                            .and_then(|eng| eng.conflict_hint(&self.ctx.shared.id, s))
                            .unwrap_or_else(|| {
                                e.hint().map_or_else(|| e.to_string(), str::to_owned)
                            });
                        StatusInfo::new(s).with_hint(hint)
                    }
                    None if self.shared().status().status != DeviceStatus::Ok => {
                        let mut s = self.shared().status();
                        if s.status != DeviceStatus::Error && s.hint.is_none() {
                            s.hint = Some(e.to_string());
                        }
                        s
                    }
                    None => StatusInfo::new(DeviceStatus::Error).with_hint(e.to_string()),
                };
                let offline = status.status == DeviceStatus::Offline;
                if self.shared().set_status(status) {
                    self.ctx.events.publish(Notification::DeviceChanged {
                        device: self.shared().summary(),
                    });
                }
                let delay = self.backoff.next_for(offline);
                tracing::debug!(
                    retry_in_ms = delay.as_millis() as u64,
                    "next reopen scheduled"
                );
                self.next_reopen = Some(Instant::now() + delay);
            }
        }
    }

    /// Apply the on-exit action and close the device.
    fn finish(&mut self) {
        let action = lock(&self.shared().exit_action).take();
        let next_frame = self.next_frame_at();
        let brightness = self.shared().brightness();
        let Some(dev) = self.dev.as_mut() else {
            return;
        };
        let result = match action {
            Some(OnExit::Off) => {
                if dev.info().caps.direct {
                    if let Some(t) = next_frame {
                        let now = Instant::now();
                        if t > now {
                            std::thread::sleep(t - now);
                        }
                    }
                    let mut enc = Encoded::default();
                    encode_into(
                        &Render::Static(vec![Rgb::BLACK]),
                        dev.info(),
                        brightness,
                        &mut enc,
                    );
                    let direct = if self.needs_direct {
                        dev.info()
                            .mode_by_name_ignore_case("Direct")
                            .map(|(i, _)| i)
                            .ok()
                    } else {
                        None
                    };
                    match direct {
                        Some(i) => dev.set_mode(i, &ModeSettings::default()),
                        None => Ok(()),
                    }
                    .and_then(|()| dev.write_frame(enc.as_frame()))
                } else {
                    match dev.info().mode_by_name_ignore_case("Off").map(|(i, _)| i) {
                        Ok(i) => dev.set_mode(i, &ModeSettings::default()),
                        Err(_) => Ok(()),
                    }
                }
            }
            Some(OnExit::Mode(name)) => {
                match dev.info().mode_by_name_ignore_case(&name).map(|(i, _)| i) {
                    Ok(i) => dev.set_mode(i, &ModeSettings::default()),
                    Err(e) => Err(e),
                }
            }
            _ => Ok(()),
        };
        if let Err(e) = result {
            tracing::warn!(error = %e, "on-exit action failed");
        }
        if let Err(e) = dev.close() {
            tracing::debug!(error = %e, "close failed");
        }
        self.dev = None;
    }
}

#[cfg(test)]
mod backoff_tests {
    use super::*;

    #[test]
    fn offline_backoff_starts_at_5s_and_caps_at_60s() {
        let mut b = Backoff { attempt: 0 };
        let first = b.next_for(true);
        assert!(first >= Duration::from_secs(4) && first <= Duration::from_secs(6));
        for _ in 0..10 {
            b.next_for(true);
        }
        let capped = b.next_for(true);
        assert!(capped >= Duration::from_secs(48) && capped <= Duration::from_secs(72));
    }

    #[test]
    fn default_backoff_is_unchanged() {
        let mut b = Backoff { attempt: 0 };
        let first = b.next_for(false);
        assert!(first >= Duration::from_millis(400) && first <= Duration::from_millis(600));
        for _ in 0..20 {
            b.next();
        }
        assert!(b.next() <= Duration::from_secs(36));
    }
}

#[cfg(test)]
mod frame_path_tests {
    use std::sync::atomic::AtomicUsize;

    use super::*;
    use crate::bench::{NullDevice, strip};
    use crate::test_alloc::allocations_in;

    const LEDS: usize = 500;

    fn worker(info: DeviceInfo) -> (Worker, Arc<WorkerShared>, Arc<AtomicUsize>) {
        let dev = NullDevice::new(info);
        let writes = dev.writes();
        let (w, shared) = Worker::detached(Box::new(dev));
        (w, shared, writes)
    }

    /// One effect tick as the host and the worker loop run it: fill a recycled buffer,
    /// submit it, take it on the worker and write it.
    fn tick(w: &mut Worker, sink: &FrameSink, t: usize) {
        let mut frame = sink.take_buffer();
        frame.extend((0..LEDS).map(|i| {
            #[expect(clippy::cast_precision_loss, reason = "small test values")]
            let v = ((i + t) % 7) as f32 / 7.0;
            LinearRgb::new(v, 0.5, 1.0 - v)
        }));
        sink.submit(frame);
        w.take_frame();
        w.apply_current();
    }

    #[test]
    fn steady_effect_allocates_nothing_per_frame() {
        for format in [OutputFormat::Rgb, OutputFormat::Rgbw] {
            let (mut w, shared, writes) = worker(strip("alloc", LEDS, format).unwrap());
            shared.set_brightness(0.8);
            let sink = shared.sink(shared.bump_epoch());
            // Warm-up: the frame, spare and encode buffers come into being.
            for t in 0..3 {
                tick(&mut w, &sink, t);
            }
            let n = allocations_in(|| {
                for t in 3..203 {
                    tick(&mut w, &sink, t);
                }
            });
            assert_eq!(n, 0, "{format:?}: allocations in 200 steady frames");
            assert_eq!(
                writes.load(Ordering::SeqCst),
                203,
                "{format:?}: every frame written"
            );
        }
    }

    #[test]
    fn unchanged_frame_is_skipped_without_allocating() {
        let (mut w, shared, writes) = worker(strip("alloc", LEDS, OutputFormat::Rgb).unwrap());
        let sink = shared.sink(shared.bump_epoch());
        for _ in 0..3 {
            tick(&mut w, &sink, 0);
        }
        let n = allocations_in(|| {
            for _ in 0..50 {
                tick(&mut w, &sink, 0);
            }
        });
        assert_eq!(n, 0);
        assert_eq!(
            writes.load(Ordering::SeqCst),
            1,
            "repeats of the same frame are skipped"
        );
    }

    /// The encoder before it reused buffers, kept as the reference for `encode_into`.
    fn reference_encode(render: &Render, info: &DeviceInfo, brightness: f32) -> Encoded {
        let n = info.led_count();
        let format = info.caps.output_format;
        let b = brightness.clamp(0.0, 1.0);
        let scale = |c: LinearRgb| LinearRgb::new(c.r * b, c.g * b, c.b * b);
        match render {
            Render::Static(colors) => {
                let expanded: Vec<Rgb> = if colors.len() == 1 {
                    vec![colors[0]; n]
                } else {
                    let mut v = colors.clone();
                    v.resize(n, Rgb::BLACK);
                    v
                };
                match format {
                    OutputFormat::Rgb if b >= 1.0 => Encoded::Rgb(expanded),
                    OutputFormat::Rgb => Encoded::Rgb(
                        expanded
                            .iter()
                            .map(|c| scale(c.to_linear()).to_rgb())
                            .collect(),
                    ),
                    OutputFormat::Rgbw => Encoded::Rgbw(
                        expanded
                            .iter()
                            .map(|c| scale(c.to_linear()).to_rgbw())
                            .collect(),
                    ),
                }
            }
            Render::Linear(frame) => {
                let mut v = frame.clone();
                v.resize(n, LinearRgb::BLACK);
                match format {
                    OutputFormat::Rgb => {
                        Encoded::Rgb(v.into_iter().map(|c| scale(c).to_rgb()).collect())
                    }
                    OutputFormat::Rgbw => {
                        Encoded::Rgbw(v.into_iter().map(|c| scale(c).to_rgbw()).collect())
                    }
                }
            }
        }
    }

    #[test]
    fn encode_into_matches_the_reference_encoder() {
        let rgb = |r, g, b| Rgb { r, g, b };
        let statics = [
            vec![],
            vec![rgb(200, 10, 30)],
            vec![rgb(1, 2, 3), rgb(250, 128, 7)],
            vec![rgb(9, 99, 199); 12],
        ];
        let linears = [
            vec![],
            vec![LinearRgb::new(0.3, 0.6, 0.9)],
            vec![LinearRgb::new(0.1, 0.0, 1.0); 3],
            vec![LinearRgb::new(1.5, -0.2, 0.5); 12],
        ];
        let renders = statics
            .into_iter()
            .map(Render::Static)
            .chain(linears.into_iter().map(Render::Linear));
        // One buffer reused across every case, so format switches are covered too.
        let mut out = Encoded::default();
        for render in renders {
            for format in [OutputFormat::Rgb, OutputFormat::Rgbw, OutputFormat::Rgb] {
                let info = strip("encode", 8, format).unwrap();
                for brightness in [1.0, 2.0, 0.5, 0.0] {
                    encode_into(&render, &info, brightness, &mut out);
                    assert_eq!(
                        out,
                        reference_encode(&render, &info, brightness),
                        "{render:?} {format:?} at {brightness}"
                    );
                }
            }
        }
    }
}
