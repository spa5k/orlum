// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Dedicated OS thread hosting effect groups and pushing linear frames into engine workers
//! (mvp-04-effects-profiles designs D1 and D2). The effects themselves live in
//! `orlum-effects`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, RecvTimeoutError, Sender};
use orlum_core::{DeviceId, DeviceInfo, EffectInfo, Error, LedPos, LinearRgb, ParamValue, Result};
use orlum_effects::layout::{self, Layout};
use orlum_effects::{Effect, Registry};
use serde_json::Value;

use crate::{EffectProvider, EffectTarget, FrameSink};

pub mod config;

pub use self::config::host_from_config;

/// Default render tick rate in frames per second.
pub const DEFAULT_FPS: u32 = 60;
/// Minimum allowed render tick rate.
pub const MIN_FPS: u32 = 1;
/// Maximum allowed render tick rate.
pub const MAX_FPS: u32 = 240;

/// Threshold above which the active loop waits on the command channel first so low-fps
/// tick intervals remain immediately responsive to commands.
const LONG_WAIT_THRESHOLD: Duration = Duration::from_millis(40);
/// Lead time reserved before the deadline for high-resolution `thread::sleep`.
const HIGH_RES_LEAD: Duration = Duration::from_millis(25);

/// Runs software effects on a dedicated OS thread (`orlum-effects`) and writes rendered
/// linear frames into each device's [`FrameSink`].
pub struct EffectHost {
    registry: Registry,
    cmd_tx: Sender<Command>,
    render_count: Arc<AtomicU64>,
    shutdown_requested: AtomicBool,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl fmt::Debug for EffectHost {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EffectHost")
            .field("render_count", &self.render_count())
            .field(
                "shutdown_requested",
                &self.shutdown_requested.load(Ordering::Relaxed),
            )
            .finish()
    }
}

impl EffectHost {
    /// Spawn the `orlum-effects` host thread at `fps` (`1..=240`, defaulting to `60` if
    /// out of range) with the given `layout_order`.
    pub fn new(fps: u32, layout_order: Vec<DeviceId>) -> Arc<Self> {
        let fps = normalize_fps(fps);
        let (cmd_tx, cmd_rx) = crossbeam_channel::unbounded();
        let render_count = Arc::new(AtomicU64::new(0));
        let loop_state = HostLoop {
            cmd_rx,
            render_count: Arc::clone(&render_count),
            period: period_for_fps(fps),
            layout_order,
            groups: BTreeMap::new(),
            device_to_group: BTreeMap::new(),
        };

        let thread = match std::thread::Builder::new()
            .name("orlum-effects".to_owned())
            .spawn(move || loop_state.run())
        {
            Ok(handle) => Some(handle),
            Err(err) => {
                tracing::error!(error = %err, "failed to spawn orlum-effects thread");
                None
            }
        };

        Arc::new(Self {
            registry: Registry::builtin(),
            cmd_tx,
            render_count,
            shutdown_requested: AtomicBool::new(false),
            thread: Mutex::new(thread),
        })
    }

    /// Total number of group renders performed since the host started.
    pub fn render_count(&self) -> u64 {
        self.render_count.load(Ordering::Relaxed)
    }

    /// Update the render tick rate (`1..=240`, falling back to `60` if out of range).
    pub fn set_fps(&self, fps: u32) {
        self.cmd_tx.send(Command::SetFps(fps)).unwrap_or_default();
    }

    /// Update the device layout order and rebuild all active group layouts.
    pub fn set_layout_order(&self, layout_order: Vec<DeviceId>) {
        self.cmd_tx
            .send(Command::SetLayoutOrder(layout_order))
            .unwrap_or_default();
    }

    /// Stop the host thread and wait for it to exit. Safe to call more than once.
    pub fn shutdown(&self) {
        if !self.shutdown_requested.swap(true, Ordering::SeqCst) {
            self.cmd_tx.send(Command::Shutdown).unwrap_or_default();
        }
        let handle = self
            .thread
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
        if let Some(handle) = handle
            && handle.thread().id() != std::thread::current().id()
        {
            // A panic on the host thread was already reported by the panic hook.
            handle.join().unwrap_or_default();
        }
    }

    fn unknown_effect_error(&self, effect_id: &str) -> Error {
        let ids: Vec<String> = self.registry.list().into_iter().map(|e| e.id).collect();
        let err = Error::not_found(format!("unknown effect '{effect_id}'"));
        if ids.is_empty() {
            err.with_hint("No effects are registered. Run 'orlum effect list' for details.")
        } else {
            err.with_hint(format!(
                "Available effects: {}. Run 'orlum effect list' for details.",
                ids.join(", ")
            ))
        }
    }
}

impl Drop for EffectHost {
    fn drop(&mut self) {
        self.shutdown();
    }
}

impl EffectProvider for EffectHost {
    fn list(&self) -> Vec<EffectInfo> {
        self.registry.list()
    }

    fn validate(
        &self,
        effect_id: &str,
        params: &BTreeMap<String, Value>,
    ) -> Result<BTreeMap<String, ParamValue>> {
        let Some(info) = self.registry.info(effect_id) else {
            return Err(self.unknown_effect_error(effect_id));
        };
        orlum_effects::validate(info, params)
    }

    fn start(
        &self,
        effect_id: &str,
        params: &BTreeMap<String, ParamValue>,
        targets: Vec<EffectTarget>,
    ) -> Result<()> {
        let Some(info) = self.registry.info(effect_id) else {
            return Err(self.unknown_effect_error(effect_id));
        };

        // Fill defaults for any omitted keys and canonicalize -0.0 so group keys always match
        // identically across callers (IPC, restore, profile load).
        let mut canonical = BTreeMap::new();
        for spec in &info.params {
            let value = match params.get(&spec.key) {
                Some(ParamValue::Number(v)) if *v == 0.0 => ParamValue::Number(0.0),
                Some(v) => v.clone(),
                None => spec.default.clone(),
            };
            canonical.insert(spec.key.clone(), value);
        }
        // Preserve any unexpected keys so `Registry::create` rejects them with invalid_params.
        for (k, v) in params {
            if !canonical.contains_key(k) {
                canonical.insert(k.clone(), v.clone());
            }
        }

        let effect = self.registry.create(effect_id, &canonical)?;
        if targets.is_empty() {
            return Ok(());
        }

        let key = GroupKey::new(effect_id, &canonical);
        self.cmd_tx
            .send(Command::Start {
                key,
                effect,
                targets,
            })
            .map_err(|_| Error::internal("effect host thread is not running"))
    }

    fn preview(
        &self,
        effect_id: &str,
        params: &BTreeMap<String, ParamValue>,
        samples: usize,
    ) -> Option<Vec<LinearRgb>> {
        let info = self.registry.info(effect_id)?;
        let mut raw = BTreeMap::new();
        for (key, value) in params {
            raw.insert(key.clone(), serde_json::to_value(value).ok()?);
        }
        let normalized = orlum_effects::validate(info, &raw).ok()?;
        let mut effect = self.registry.create(effect_id, &normalized).ok()?;
        let samples = samples.max(1);
        let span = (samples - 1).max(1) as f32;
        let layout: Vec<LedPos> = (0..samples)
            .map(|i| LedPos {
                x: i as f32 / span,
                y: 0.5,
            })
            .collect();
        let mut out = vec![LinearRgb::BLACK; samples];
        effect.render(0.0, &layout, &mut out);
        Some(out.into_iter().map(clamp_linear).collect())
    }

    fn stop(&self, devices: &[DeviceId]) {
        if devices.is_empty() {
            return;
        }
        self.cmd_tx
            .send(Command::Stop(devices.to_vec()))
            .unwrap_or_default();
    }
}

enum Command {
    Start {
        key: GroupKey,
        effect: Box<dyn Effect>,
        targets: Vec<EffectTarget>,
    },
    Stop(Vec<DeviceId>),
    SetFps(u32),
    SetLayoutOrder(Vec<DeviceId>),
    Shutdown,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum KeyParam {
    Bool(bool),
    /// Canonical IEEE-754 bits with `-0.0` normalized to `+0.0`.
    Number(u64),
    Color(u8, u8, u8),
    ColorList(Vec<(u8, u8, u8)>),
    Enum(String),
    Other(String),
}

impl KeyParam {
    fn from_param_value(value: &ParamValue) -> Self {
        match value {
            ParamValue::Bool(b) => Self::Bool(*b),
            ParamValue::Number(v) => {
                let canonical = if *v == 0.0 { 0.0 } else { *v };
                Self::Number(canonical.to_bits())
            }
            ParamValue::Color(rgb) => Self::Color(rgb.r, rgb.g, rgb.b),
            ParamValue::ColorList(list) => {
                Self::ColorList(list.iter().map(|c| (c.r, c.g, c.b)).collect())
            }
            ParamValue::Enum(s) => Self::Enum(s.clone()),
            other => Self::Other(serde_json::to_string(other).unwrap_or_default()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct GroupKey {
    effect_id: String,
    params: BTreeMap<String, KeyParam>,
}

impl GroupKey {
    fn new(effect_id: &str, params: &BTreeMap<String, ParamValue>) -> Self {
        Self {
            effect_id: effect_id.to_owned(),
            params: params
                .iter()
                .map(|(k, v)| (k.clone(), KeyParam::from_param_value(v)))
                .collect(),
        }
    }
}

struct Member {
    info: DeviceInfo,
    sink: FrameSink,
}

struct EffectGroup {
    effect: Box<dyn Effect>,
    epoch: Instant,
    members: BTreeMap<DeviceId, Member>,
    layout: Layout,
    buf: Vec<LinearRgb>,
}

impl EffectGroup {
    fn new(effect: Box<dyn Effect>, epoch: Instant) -> Self {
        Self {
            effect,
            epoch,
            members: BTreeMap::new(),
            layout: Layout::default(),
            buf: Vec::new(),
        }
    }

    fn rebuild_layout(&mut self, layout_order: &[DeviceId]) {
        let infos: Vec<&DeviceInfo> = self.members.values().map(|m| &m.info).collect();
        self.layout = layout::build(&infos, layout_order);
        self.buf
            .resize(self.layout.positions.len(), LinearRgb::BLACK);
    }

    fn render_at(&mut self, at: Instant, render_count: &AtomicU64) {
        let t = at.saturating_duration_since(self.epoch).as_secs_f64();
        self.effect.render(t, &self.layout.positions, &mut self.buf);
        for pixel in &mut self.buf {
            *pixel = clamp_linear(*pixel);
        }
        for (device_id, range) in &self.layout.ranges {
            if let Some(member) = self.members.get(device_id)
                && let Some(colors) = self.buf.get(range.clone())
            {
                // The worker hands spent frames back, so this reuses their allocations.
                let mut frame = member.sink.take_buffer();
                frame.extend_from_slice(colors);
                member.sink.submit(frame);
            }
        }
        render_count.fetch_add(1, Ordering::Relaxed);
    }
}

/// Bench support: one effect group over the given devices, rendered a tick at a time by
/// [`TickBench::tick`] exactly as the host thread renders it. Not part of the API.
#[doc(hidden)]
pub struct TickBench {
    group: EffectGroup,
    render_count: AtomicU64,
    at: Instant,
}

impl TickBench {
    /// A group running `effect` over `targets`, laid out in the order given.
    pub fn new(effect: Box<dyn Effect>, targets: Vec<(DeviceInfo, FrameSink)>) -> Self {
        let now = Instant::now();
        let order: Vec<DeviceId> = targets.iter().map(|(info, _)| info.id.clone()).collect();
        let mut group = EffectGroup::new(effect, now);
        for (info, sink) in targets {
            group.members.insert(info.id.clone(), Member { info, sink });
        }
        group.rebuild_layout(&order);
        Self {
            group,
            render_count: AtomicU64::new(0),
            at: now,
        }
    }

    /// Render the next tick (1/60 s after the last) and submit it to every device.
    pub fn tick(&mut self) {
        self.at += period_for_fps(DEFAULT_FPS);
        self.group.render_at(self.at, &self.render_count);
    }
}

struct HostLoop {
    cmd_rx: Receiver<Command>,
    render_count: Arc<AtomicU64>,
    period: Duration,
    layout_order: Vec<DeviceId>,
    groups: BTreeMap<GroupKey, EffectGroup>,
    device_to_group: BTreeMap<DeviceId, GroupKey>,
}

impl HostLoop {
    fn run(mut self) {
        let mut deadline: Option<Instant> = None;

        loop {
            if !self.has_animated_groups() {
                // Idle: block on recv() with zero periodic wakeups and zero CPU.
                deadline = None;
                let Ok(cmd) = self.cmd_rx.recv() else {
                    break;
                };
                if self.handle_command(cmd, &mut deadline) {
                    break;
                }
                if self.drain_commands(&mut deadline) {
                    break;
                }
                if self.has_animated_groups() && deadline.is_none() {
                    // Transitioned from idle to active: render the initial frame right away.
                    deadline = Some(Instant::now());
                } else {
                    continue;
                }
            }

            let target = deadline.unwrap_or_else(Instant::now);
            let now = Instant::now();
            if now < target {
                let remaining = target - now;
                if remaining > LONG_WAIT_THRESHOLD {
                    let coarse_until = target.checked_sub(HIGH_RES_LEAD).unwrap_or(now);
                    match self.cmd_rx.recv_deadline(coarse_until) {
                        Ok(cmd) => {
                            if self.handle_command(cmd, &mut deadline) {
                                break;
                            }
                            if self.drain_commands(&mut deadline) {
                                break;
                            }
                            continue;
                        }
                        Err(RecvTimeoutError::Timeout) => continue,
                        Err(RecvTimeoutError::Disconnected) => break,
                    }
                }
                std::thread::sleep(remaining);
            }

            // 1. Drain any pending commands before rendering this tick.
            if self.drain_commands(&mut deadline) {
                break;
            }
            if !self.has_animated_groups() {
                deadline = None;
                continue;
            }

            // 2. Render every animated group at the nominal tick deadline.
            let tick_deadline = deadline.unwrap_or_else(Instant::now);
            self.render_animated_groups(tick_deadline);

            // If pruning inactive sinks dropped the last animated group, go idle immediately.
            if !self.has_animated_groups() {
                deadline = None;
                continue;
            }

            // 3. Advance to the next future multiple of period, skipping missed ticks.
            let after = Instant::now();
            deadline = Some(advance_deadline(tick_deadline, self.period, after));
        }

        tracing::debug!("orlum-effects thread exiting");
    }

    fn has_animated_groups(&self) -> bool {
        self.groups.values().any(|g| g.effect.is_animated())
    }

    /// Drain all queued commands without blocking. Returns `true` on shutdown.
    fn drain_commands(&mut self, deadline: &mut Option<Instant>) -> bool {
        while let Ok(cmd) = self.cmd_rx.try_recv() {
            if self.handle_command(cmd, deadline) {
                return true;
            }
        }
        false
    }

    /// Apply one command. Returns `true` if the host should shut down.
    fn handle_command(&mut self, cmd: Command, deadline: &mut Option<Instant>) -> bool {
        match cmd {
            Command::Start {
                key,
                effect,
                targets,
            } => {
                self.handle_start(&key, effect, targets);
                false
            }
            Command::Stop(devices) => {
                self.handle_stop(&devices);
                false
            }
            Command::SetFps(fps) => {
                let fps = normalize_fps(fps);
                self.period = period_for_fps(fps);
                if let Some(d) = deadline {
                    let max_next = Instant::now() + self.period;
                    if *d > max_next {
                        *d = max_next;
                    }
                }
                false
            }
            Command::SetLayoutOrder(order) => {
                self.layout_order = order;
                self.rebuild_all_layouts();
                false
            }
            Command::Shutdown => true,
        }
    }

    fn handle_start(
        &mut self,
        key: &GroupKey,
        effect: Box<dyn Effect>,
        targets: Vec<EffectTarget>,
    ) {
        let now = Instant::now();
        let mut departed_groups = BTreeSet::new();
        let mut fresh_members = Vec::with_capacity(targets.len());

        for target in targets {
            let id = target.info.id.clone();
            if let Some(old_key) = self.device_to_group.get(&id)
                && old_key != key
            {
                let old_key = old_key.clone();
                if let Some(old_group) = self.groups.get_mut(&old_key) {
                    old_group.members.remove(&id);
                }
                departed_groups.insert(old_key);
            }
            self.device_to_group.insert(id.clone(), key.clone());
            fresh_members.push((
                id,
                Member {
                    info: target.info,
                    sink: target.sink,
                },
            ));
        }

        // Clean up or re-layout groups that lost members.
        for old_key in departed_groups {
            self.finalize_modified_group(&old_key, now);
        }

        // Insert into an existing group (preserving its clock/instance) or create a new one.
        let group = self
            .groups
            .entry(key.clone())
            .or_insert_with(|| EffectGroup::new(effect, now));
        for (id, member) in fresh_members {
            group.members.insert(id, member);
        }

        self.prune_group_inactive(key);
        let Some(group) = self.groups.get_mut(key) else {
            return;
        };
        if group.members.is_empty() {
            self.groups.remove(key);
            return;
        }

        group.rebuild_layout(&self.layout_order);
        if !group.effect.is_animated() {
            group.render_at(now, &self.render_count);
        }
    }

    fn handle_stop(&mut self, devices: &[DeviceId]) {
        let now = Instant::now();
        let mut touched_groups = BTreeSet::new();

        for id in devices {
            if let Some(key) = self.device_to_group.remove(id) {
                if let Some(group) = self.groups.get_mut(&key) {
                    group.members.remove(id);
                }
                touched_groups.insert(key);
            }
        }

        for key in touched_groups {
            self.finalize_modified_group(&key, now);
        }
    }

    fn finalize_modified_group(&mut self, key: &GroupKey, now: Instant) {
        self.prune_group_inactive(key);
        let Some(group) = self.groups.get_mut(key) else {
            return;
        };
        if group.members.is_empty() {
            self.groups.remove(key);
            return;
        }
        group.rebuild_layout(&self.layout_order);
        if !group.effect.is_animated() {
            group.render_at(now, &self.render_count);
        }
    }

    fn rebuild_all_layouts(&mut self) {
        let now = Instant::now();
        let keys: Vec<GroupKey> = self.groups.keys().cloned().collect();
        for key in keys {
            self.finalize_modified_group(&key, now);
        }
    }

    /// Remove members whose `FrameSink` is no longer active. Returns `true` if any member
    /// was removed.
    fn prune_group_inactive(&mut self, key: &GroupKey) -> bool {
        let Some(group) = self.groups.get_mut(key) else {
            return false;
        };
        let mut stale = Vec::new();
        for (id, member) in &group.members {
            if !member.sink.is_active() {
                stale.push(id.clone());
            }
        }
        if stale.is_empty() {
            return false;
        }
        for id in &stale {
            let Some(member) = group.members.remove(id) else {
                continue;
            };
            if self.device_to_group.get(id) == Some(key) {
                self.device_to_group.remove(id);
            }
            // An effect-group event, not a device event: the host knows no bus or driver.
            // ast-grep-ignore: device-event-fields
            tracing::debug!(
                device_id = %id,
                bus = member.sink.bus(),
                driver = member.sink.driver(),
                effect_id = %key.effect_id,
                "removed inactive device from effect group"
            );
        }
        true
    }

    fn render_animated_groups(&mut self, tick_deadline: Instant) {
        let animated_keys: Vec<GroupKey> = self
            .groups
            .iter()
            .filter(|(_, g)| g.effect.is_animated())
            .map(|(k, _)| k.clone())
            .collect();

        for key in animated_keys {
            let pruned = self.prune_group_inactive(&key);
            let Some(group) = self.groups.get_mut(&key) else {
                continue;
            };
            if group.members.is_empty() {
                self.groups.remove(&key);
                continue;
            }
            if pruned {
                group.rebuild_layout(&self.layout_order);
            }
            group.render_at(tick_deadline, &self.render_count);
        }
    }
}

fn normalize_fps(fps: u32) -> u32 {
    if (MIN_FPS..=MAX_FPS).contains(&fps) {
        fps
    } else {
        tracing::warn!(
            fps,
            default = DEFAULT_FPS,
            "effect host fps outside {MIN_FPS}..={MAX_FPS}; using default"
        );
        DEFAULT_FPS
    }
}

fn period_for_fps(fps: u32) -> Duration {
    let nanos = (1_000_000_000u128 + u128::from(fps) / 2) / u128::from(fps);
    Duration::from_nanos(u64::try_from(nanos).unwrap_or(u64::MAX))
}

fn advance_deadline(deadline: Instant, period: Duration, now: Instant) -> Instant {
    let next = deadline + period;
    if now <= next {
        next
    } else {
        let overdue = now.saturating_duration_since(deadline);
        let period_nanos = period.as_nanos().max(1);
        let steps = (overdue.as_nanos() / period_nanos) + 1;
        let advance = Duration::from_nanos(
            u64::try_from(steps.saturating_mul(period_nanos)).unwrap_or(u64::MAX),
        );
        deadline.checked_add(advance).unwrap_or(now + period)
    }
}

#[inline]
fn clamp_channel(c: f32) -> f32 {
    if c.is_finite() {
        c.clamp(0.0, 1.0)
    } else if c.is_sign_positive() && c.is_infinite() {
        1.0
    } else {
        0.0
    }
}

#[inline]
fn clamp_linear(c: LinearRgb) -> LinearRgb {
    LinearRgb::new(clamp_channel(c.r), clamp_channel(c.g), clamp_channel(c.b))
}
