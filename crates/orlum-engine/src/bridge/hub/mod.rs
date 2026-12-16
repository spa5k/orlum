// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! The bridge hub (design D2, D3): the attached host, its offered devices, pending frames,
//! ownership and status. The hub never calls into the engine; every method that changes what
//! the engine must do returns [`Effects`], which the engine applies after the hub lock is
//! released (lock order: `rescan_lock`, then `devices`, then the hub lock).

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::atomic::AtomicU8;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant};

use orlum_core::{DeviceId, DeviceInfo, Error, Result, Rgb};
use orlum_drivers::sdk::device::MAX_DEVICES_PER_BRIDGE;
use orlum_drivers::sdk::spec::{self, NO_HOST_HINT};
use orlum_drivers::sdk::{
    BUS, BridgeSpec, SdkCandidate, SdkDevice, SdkLink, ValidOffer, clean_text,
    proxy::offline_error, validate_attach,
};
use orlum_drivers::{Candidate, DriverGate, Stability};
use orlum_proto::bridge::{
    BRIDGE_PROTOCOL, BridgeAttachDevice, BridgeAttachParams, BridgeAttachResult, BridgeCaller,
    BridgeCommand, BridgeCommandKind, BridgeConfigEntry, BridgeConfigParams, BridgeConfigResult,
    BridgeDeviceState, BridgeHostStatus, BridgePollResult, BridgeResult, BridgeState,
    BridgeStatusDevice, BridgeStatusEntry, BridgeStatusResult, POLL_WAIT_MAX_MS, colors_to_hex,
};
use orlum_proto::types::Warning;

use super::config::{BridgePrefs, BridgesConfig, Prefer};
use super::ownership::{NativeDev, Ownership, evaluate};

/// A host that has not polled for this long is detached.
pub const STALE_AFTER: Duration = Duration::from_secs(10);
/// R3: the bridge must be `ok` with a device this long before native devices are removed.
pub const HANDOVER_AFTER: Duration = Duration::from_secs(10);
/// R3: the brand goes back to native drivers this long after the bridge was lost.
pub const GIVE_BACK_AFTER: Duration = Duration::from_secs(30);
/// Size of one poll answer at most: colour data (6 hex characters per LED) plus
/// [`COMMAND_OVERHEAD`] per command. The first command always goes, so an answer stays well
/// under the 1 MiB frame limit.
pub const ANSWER_BUDGET: usize = 768 * 1024;
/// A poll that found a command waits this much longer to batch other devices' frames.
pub const BATCH: Duration = Duration::from_millis(8);
/// Code of the warning reported while a bridge is enabled and no host is attached.
pub const HOST_MISSING: &str = "bridge_host_missing";
/// Hint of [`HOST_MISSING`] when nobody is signed in at the console.
pub const NOBODY_SIGNED_IN_HINT: &str = "No user is signed in. The bridge host runs in the signed-in user's session and starts when someone signs in (with `orlum bridge autostart enable`).";
/// Hint of the link loss that makes a worker reopen a device whose layout changed.
const RELAYOUT_HINT: &str =
    "The bridge reports a new layout for this device; Orlum reopens it with the new zones.";
/// Every command counts this many bytes toward the answer budget besides its colour data
/// (JSON keys, bridge name, key, seq), so an answer of many small commands stays bounded.
pub const COMMAND_OVERHEAD: usize = 256;
const NOT_RUN_BY_HOST: &str = "the bridge host does not run this bridge";
const MAX_VERSION_LEN: usize = 64;
const ATTACH_MIN_GAP: Duration = Duration::from_secs(1);
const ATTACH_WINDOW: Duration = Duration::from_secs(60);
const ATTACHES_PER_WINDOW: usize = 10;

/// Time source; tests inject a manual clock.
pub trait Clock: Send + Sync {
    fn now(&self) -> Instant;
}

/// [`Instant::now`].
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Instant {
        Instant::now()
    }
}

/// The interactive console, for the service-mode session check (design D2).
pub trait ConsoleOracle: Send + Sync {
    /// The active console session, `None` when there is none. Called often; must be cheap.
    fn session(&self) -> Option<u32>;
    /// Whether a user is signed in at the console.
    fn signed_in(&self) -> bool;
}

/// Lists the devices of the other buses for the ownership rules. Set by the engine.
pub type NativesFn = Box<dyn Fn() -> Vec<NativeDev> + Send + Sync>;

/// Everything the hub is built with.
pub struct HubConfig {
    /// Service mode: only the active console session may attach.
    pub console: Option<Box<dyn ConsoleOracle>>,
    /// `ORLUM_INSTANCE` is set: the loopback bridge exists.
    pub loopback: bool,
    pub gate: DriverGate,
    pub prefs: BridgesConfig,
    pub budget: usize,
    pub clock: Arc<dyn Clock>,
}

/// What the engine must do after a hub call.
#[derive(Debug, Default)]
pub struct Effects {
    /// Devices that can no longer take frames: their workers go `offline` with this error.
    pub link_lost: Vec<(DeviceId, Error)>,
    /// Host results: `Some(message)` puts the device in `error`, `None` clears it.
    pub results: Vec<(DeviceId, Option<String>)>,
    /// R3 started: remove the brand's native devices now.
    pub remove_native: bool,
    /// Scan the `sdk` bus (publish, remove, retry opens).
    pub rescan_sdk: bool,
    /// Scan every bus (R3 gave a brand back to native drivers).
    pub rescan_all: bool,
}

impl Effects {
    pub fn is_empty(&self) -> bool {
        self.link_lost.is_empty()
            && self.results.is_empty()
            && !self.remove_native
            && !self.rescan_sdk
            && !self.rescan_all
    }

    fn merge(&mut self, other: Self) {
        self.link_lost.extend(other.link_lost);
        self.results.extend(other.results);
        self.remove_native |= other.remove_native;
        self.rescan_sdk |= other.rescan_sdk;
        self.rescan_all |= other.rescan_all;
    }
}

struct Host {
    connection: u64,
    caller: BridgeCaller,
    version: String,
    since: String,
    last_poll: Instant,
}

#[derive(Default)]
struct BridgeRec {
    /// Named in the host's last attach.
    offered: bool,
    state: Option<BridgeState>,
    message: Option<String>,
    hint: Option<String>,
    ok_since: Option<Instant>,
    lost_since: Option<Instant>,
    /// R3 is active: the brand belongs to the bridge.
    handover: bool,
}

enum Cmd {
    Frame(Vec<Rgb>),
    Release,
}

struct DevRec {
    dev: SdkDevice,
    own: Ownership,
    last_frame: Option<Vec<Rgb>>,
    pending: Option<(u64, Cmd)>,
    seq: u64,
    sent_seq: u64,
    failed: bool,
}

#[derive(Default)]
struct State {
    host: Option<Host>,
    /// Bumped whenever the host changes, so waiting polls of an old host return.
    generation: u64,
    bridges: BTreeMap<&'static str, BridgeRec>,
    devices: BTreeMap<DeviceId, DevRec>,
    /// Devices with a pending command, oldest first.
    order: VecDeque<DeviceId>,
    attaches: VecDeque<Instant>,
    shutdown: bool,
}

/// The bridge hub. One per engine.
pub struct Hub {
    me: Weak<Self>,
    cfg: HubConfig,
    state: Mutex<State>,
    cv: Condvar,
    natives: Mutex<Option<NativesFn>>,
    /// Background `sdk` rescans: 0 idle, 1 running, 2 running + one queued.
    pub(crate) rescan: AtomicU8,
}

impl Hub {
    pub fn new(cfg: HubConfig) -> Arc<Self> {
        Arc::new_cyclic(|me| Self {
            me: me.clone(),
            cfg,
            state: Mutex::new(State::default()),
            cv: Condvar::new(),
            natives: Mutex::new(None),
            rescan: AtomicU8::new(0),
        })
    }

    /// Give the hub the engine's native device list (ownership rules).
    pub fn set_natives(&self, f: NativesFn) {
        *self
            .natives
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(f);
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn natives(&self) -> Vec<NativeDev> {
        self.natives
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .as_ref()
            .map_or_default(|f| f())
    }

    fn now(&self) -> Instant {
        self.cfg.clock.now()
    }

    fn specs(&self) -> impl Iterator<Item = &'static BridgeSpec> {
        spec::specs(self.cfg.loopback)
    }

    /// Whether the driver of a bridge is allowed by `[drivers]`.
    pub fn enabled(&self, spec: &BridgeSpec) -> bool {
        self.cfg
            .gate
            .allows_named(spec.driver, Stability::Experimental)
    }

    fn prefs(&self, bridge: &str) -> BridgePrefs {
        self.cfg.prefs.get(bridge).cloned().unwrap_or_default()
    }

    /// Wake waiting polls and refuse new ones (engine shutdown).
    pub fn shutdown(&self) {
        self.lock().shutdown = true;
        self.cv.notify_all();
    }

    // ----- methods -------------------------------------------------------------------------

    /// `bridge.config`.
    pub fn config(&self, p: &BridgeConfigParams) -> Result<BridgeConfigResult> {
        check_protocol(p.protocol)?;
        let bridges = self
            .specs()
            .map(|s| BridgeConfigEntry {
                name: s.name.to_owned(),
                driver: s.driver.to_owned(),
                enabled: self.enabled(s),
                library: self
                    .cfg
                    .prefs
                    .get(s.name)
                    .and_then(|p| p.library.as_ref())
                    .map(|l| l.display().to_string()),
            })
            .collect();
        Ok(BridgeConfigResult {
            protocol: BRIDGE_PROTOCOL,
            bridges,
            poll_wait_ms: POLL_WAIT_MAX_MS,
            stale_after_ms: millis(STALE_AFTER),
        })
    }

    /// `bridge.attach` from pipe connection `connection`.
    pub fn attach(
        &self,
        connection: u64,
        p: &BridgeAttachParams,
    ) -> Result<(BridgeAttachResult, Effects)> {
        check_protocol(p.protocol)?;
        if connection == 0 {
            return Err(
                Error::unsupported("bridges need the Orlum service or `orlumd run`")
                    .with_hint("`orlum --standalone` does not support bridges."),
            );
        }
        let caller = p.caller.clone().unwrap_or_default();
        if let Some(console) = &self.cfg.console {
            let active = console.session();
            if active.is_none() || caller.session != active {
                return Err(Error::permission_denied(
                    "only the user signed in at the console may attach a bridge host",
                )
                .with_reason(orlum_core::reason::BRIDGE_NOT_CONSOLE_SESSION)
                .with_hint("Start `orlum bridge run` in the session at the computer's own screen, not in a remote session."));
            }
        }
        let natives = self.natives();
        let now = self.now();
        let mut st = self.lock();
        if let Some(h) = &st.host
            && h.connection != connection
        {
            return Err(Error::already_exists("a bridge host is already attached")
                .with_reason(orlum_core::reason::BRIDGE_HOST_ATTACHED)
                .with_hint("Stop the other `orlum bridge run` first; `orlum bridge status` from an elevated prompt shows its process id."));
        }
        while st
            .attaches
            .front()
            .is_some_and(|t| now.saturating_duration_since(*t) >= ATTACH_WINDOW)
        {
            st.attaches.pop_front();
        }
        if st
            .attaches
            .back()
            .is_some_and(|t| now.saturating_duration_since(*t) < ATTACH_MIN_GAP)
            || st.attaches.len() >= ATTACHES_PER_WINDOW
        {
            return Err(Error::rate_limited("bridge.attach is called too often")
                .with_hint("Attach at most once per second and ten times per minute."));
        }
        st.attaches.push_back(now);
        let offers = validate_attach(p, &|s| self.enabled(s), self.cfg.loopback)?;

        let before = self.reachable(&st);
        let version: String = clean_text(&p.host.version)
            .chars()
            .take(MAX_VERSION_LEN)
            .collect();
        match &mut st.host {
            Some(h) => {
                h.version = version;
                h.last_poll = now;
            }
            None => {
                tracing::info!(
                    pid = caller.pid,
                    session = caller.session,
                    version = %version,
                    "bridge host attached"
                );
                st.host = Some(Host {
                    connection,
                    caller,
                    version,
                    since: crate::engine::rfc3339(time::OffsetDateTime::now_utc()),
                    last_poll: now,
                });
                st.generation += 1;
            }
        }
        let relayout = self.replace(&mut st, offers);
        let mut fx = Effects {
            rescan_sdk: true,
            ..Effects::default()
        };
        self.update_handover(&mut st, now, &mut fx);
        self.evaluate_all(&mut st, &natives);
        self.prune_pending(&mut st);
        self.requeue(&mut st);
        fx.link_lost = self.lost(&st, &before);
        // A known device with a new layout is closed and reopened with its new record (S2).
        for id in relayout {
            if !fx.link_lost.iter().any(|(l, _)| *l == id) {
                fx.link_lost
                    .push((id.clone(), offline_error(&id, RELAYOUT_HINT)));
            }
        }

        let mut devices = Vec::new();
        for offer in &p.bridges {
            let Some(spec) = spec::spec(&offer.name, self.cfg.loopback) else {
                continue;
            };
            for rec in st.devices.values().filter(|r| {
                r.dev.bridge.name == spec.name && offer.devices.iter().any(|d| d.key == r.dev.key)
            }) {
                let (state, reason) = device_state(&rec.own);
                devices.push(BridgeAttachDevice {
                    bridge: spec.name.to_owned(),
                    key: rec.dev.key.clone(),
                    id: rec.dev.id().clone(),
                    state,
                    reason,
                });
            }
        }
        drop(st);
        self.cv.notify_all();
        Ok((BridgeAttachResult { devices }, fx))
    }

    /// Replace everything the host offered before with `offers` (design D2, D3). Returns the
    /// known devices whose layout (zones, LED count) changed: their workers must reopen.
    ///
    /// Growth is bounded (review): only an `ok` offer adds devices; a bridge that is not `ok`
    /// updates the devices it already had and keeps them (offline); the devices of a bridge
    /// the host no longer runs are dropped. No bridge holds more than
    /// [`MAX_DEVICES_PER_BRIDGE`] devices, so the hub never holds more than that many per
    /// bridge of the table.
    fn replace(&self, st: &mut State, offers: Vec<ValidOffer>) -> Vec<DeviceId> {
        let offered: BTreeSet<&str> = offers.iter().map(|o| o.spec.name).collect();
        for spec in self.specs() {
            let rec = st.bridges.entry(spec.name).or_default();
            if !offered.contains(spec.name) {
                rec.offered = false;
                rec.state = Some(BridgeState::Error);
                rec.message = Some(NOT_RUN_BY_HOST.to_owned());
                rec.hint = None;
            }
        }
        // The attached host no longer runs these bridges: their devices are gone.
        st.devices
            .retain(|_, r| offered.contains(r.dev.bridge.name));
        let mut relayout = Vec::new();
        for offer in offers {
            let ok = offer.state == BridgeState::Ok;
            let rec = st.bridges.entry(offer.spec.name).or_default();
            let was_ok = rec.state == Some(BridgeState::Ok) && rec.offered;
            rec.offered = true;
            rec.state = Some(offer.state);
            rec.message = offer.message;
            rec.hint = offer.hint;
            if was_ok && !ok {
                tracing::info!(
                    bridge = offer.spec.name,
                    state = offer.state.as_str(),
                    "bridge is not ok"
                );
            }
            let mut ids = BTreeSet::new();
            for dev in offer.devices {
                let id = dev.id().clone();
                ids.insert(id.clone());
                match st.devices.get_mut(&id) {
                    Some(r) => {
                        if r.dev.info.zones != dev.info.zones
                            || r.dev.info.led_count() != dev.info.led_count()
                        {
                            r.last_frame = None;
                            if matches!(r.pending, Some((_, Cmd::Frame(_)))) {
                                r.pending = None;
                            }
                            relayout.push(id);
                        }
                        r.dev = dev;
                    }
                    // A bridge that is not `ok` cannot add devices: it only updates known ones.
                    None if !ok => {}
                    None => {
                        st.devices.insert(
                            id,
                            DevRec {
                                dev,
                                own: Ownership::Published,
                                last_frame: None,
                                pending: None,
                                seq: 0,
                                sent_seq: 0,
                                failed: false,
                            },
                        );
                    }
                }
            }
            // A bridge that is `ok` lists all its devices: the rest are gone. A bridge that is
            // not `ok` keeps its earlier devices (offline) until it is `ok` again.
            if ok {
                st.devices
                    .retain(|id, r| r.dev.bridge.name != offer.spec.name || ids.contains(id));
            }
            // Hard cap per bridge after the merge (validation already limits one offer).
            let mut n = 0usize;
            st.devices.retain(|_, r| {
                if r.dev.bridge.name != offer.spec.name {
                    return true;
                }
                n += 1;
                n <= MAX_DEVICES_PER_BRIDGE
            });
        }
        // Hard total: never more than the per-bridge cap for every bridge of the table.
        let total = self.specs().count() * MAX_DEVICES_PER_BRIDGE;
        if st.devices.len() > total {
            tracing::warn!(
                devices = st.devices.len(),
                cap = total,
                "bridge device table over its cap"
            );
            let mut n = 0usize;
            st.devices.retain(|_, _| {
                n += 1;
                n <= total
            });
        }
        relayout.retain(|id| st.devices.contains_key(id));
        let State { order, devices, .. } = st;
        order.retain(|id| devices.get(id).is_some_and(|r| r.pending.is_some()));
        relayout
    }

    /// Apply R1-R4 to every device. A device that stops being published loses its pending
    /// frame at once.
    fn evaluate_all(&self, st: &mut State, natives: &[NativeDev]) {
        let State {
            devices, bridges, ..
        } = st;
        for rec in devices.values_mut() {
            let name = rec.dev.bridge.name;
            let handover = bridges.get(name).is_some_and(|b| b.handover);
            let own = evaluate(&rec.dev, &self.prefs(name), handover, natives);
            if own != rec.own {
                tracing::info!(
                    device_id = %rec.dev.id(),
                    bus = BUS,
                    driver = rec.dev.bridge.driver,
                    ownership = ?own,
                    "bridge device ownership changed"
                );
                if own != Ownership::Published && matches!(rec.pending, Some((_, Cmd::Frame(_)))) {
                    rec.pending = None;
                }
                rec.own = own;
            }
        }
        let State { order, devices, .. } = st;
        order.retain(|id| devices.get(id).is_some_and(|r| r.pending.is_some()));
    }

    /// Drop pending frames of devices that cannot take frames now (releases stay).
    fn prune_pending(&self, st: &mut State) {
        let reachable = self.reachable(st);
        let State { devices, order, .. } = st;
        for (id, rec) in devices.iter_mut() {
            if !reachable.contains_key(id) && matches!(rec.pending, Some((_, Cmd::Frame(_)))) {
                rec.pending = None;
            }
        }
        order.retain(|id| devices.get(id).is_some_and(|r| r.pending.is_some()));
    }

    /// Queue the last frame of every reachable device again (attach, bridge back to `ok`).
    fn requeue(&self, st: &mut State) {
        let reachable = self.reachable(st);
        let State { devices, order, .. } = st;
        for id in reachable.into_keys() {
            let Some(rec) = devices.get_mut(&id) else {
                continue;
            };
            let Some(frame) = rec.last_frame.clone() else {
                continue;
            };
            if matches!(rec.pending, Some((_, Cmd::Release))) {
                continue;
            }
            rec.seq += 1;
            if rec.pending.is_none() {
                order.push_back(id.clone());
            }
            rec.pending = Some((rec.seq, Cmd::Frame(frame)));
        }
    }

    fn bridge_ok(st: &State, name: &str) -> bool {
        st.host.is_some()
            && st
                .bridges
                .get(name)
                .is_some_and(|b| b.offered && b.state == Some(BridgeState::Ok))
    }

    /// Devices that can take frames now, with their bridge.
    fn reachable(&self, st: &State) -> BTreeMap<DeviceId, &'static BridgeSpec> {
        st.devices
            .iter()
            .filter(|(_, r)| {
                r.own == Ownership::Published && Self::bridge_ok(st, r.dev.bridge.name)
            })
            .map(|(id, r)| (id.clone(), r.dev.bridge))
            .collect()
    }

    /// Devices reachable in `before` and not now (including devices dropped meanwhile).
    fn lost(
        &self,
        st: &State,
        before: &BTreeMap<DeviceId, &'static BridgeSpec>,
    ) -> Vec<(DeviceId, Error)> {
        let after = self.reachable(st);
        before
            .iter()
            .filter(|(id, _)| !after.contains_key(*id))
            .map(|(id, spec)| (id.clone(), offline_error(id, self.offline_hint(st, spec))))
            .collect()
    }

    /// Why a bridge's devices cannot take frames, as a next step for the user.
    fn offline_hint(&self, st: &State, spec: &BridgeSpec) -> String {
        if st.host.is_none() {
            return NO_HOST_HINT.to_owned();
        }
        let rec = st.bridges.get(spec.name);
        let state = rec.and_then(|b| b.state).unwrap_or(BridgeState::Error);
        rec.and_then(|b| b.hint.clone())
            .or_else(|| spec.hint(state))
            .or_else(|| rec.and_then(|b| b.message.clone()))
            .unwrap_or_else(|| {
                format!(
                    "The {} bridge reports '{}'; see `orlum bridge status`.",
                    spec.name,
                    state.as_str()
                )
            })
    }

    /// R3 timers. Run on attach, detach and every tick.
    fn update_handover(&self, st: &mut State, now: Instant, fx: &mut Effects) {
        let names: Vec<&'static str> = self.specs().map(|s| s.name).collect();
        for name in names {
            let prefer_bridge = self.prefs(name).prefer == Prefer::Bridge;
            let has_devices = st.devices.values().any(|r| r.dev.bridge.name == name);
            let ok = Self::bridge_ok(st, name) && has_devices;
            let b = st.bridges.entry(name).or_default();
            if ok {
                b.lost_since = None;
                let since = *b.ok_since.get_or_insert(now);
                if prefer_bridge
                    && !b.handover
                    && now.saturating_duration_since(since) >= HANDOVER_AFTER
                {
                    tracing::info!(
                        bridge = name,
                        "native devices of the brand go to the bridge"
                    );
                    b.handover = true;
                    fx.remove_native = true;
                    fx.rescan_sdk = true;
                }
            } else {
                b.ok_since = None;
                if b.handover {
                    let since = *b.lost_since.get_or_insert(now);
                    if !prefer_bridge || now.saturating_duration_since(since) >= GIVE_BACK_AFTER {
                        tracing::info!(bridge = name, "the brand goes back to native drivers");
                        b.handover = false;
                        b.lost_since = None;
                        fx.rescan_all = true;
                    }
                }
            }
        }
    }

    /// Detach the host (connection closed, stale, console change).
    fn detach(&self, st: &mut State, why: &str) -> Effects {
        let before = self.reachable(st);
        let Some(host) = st.host.take() else {
            return Effects::default();
        };
        tracing::info!(pid = host.caller.pid, reason = why, "bridge host detached");
        st.generation += 1;
        for rec in st.devices.values_mut() {
            rec.pending = None;
        }
        st.order.clear();
        let mut fx = Effects::default();
        self.update_handover(st, self.now(), &mut fx);
        fx.link_lost = self.lost(st, &before);
        fx
    }

    /// The session guard of connection `connection` dropped.
    pub fn connection_closed(&self, connection: u64) -> Effects {
        let mut st = self.lock();
        if st.host.as_ref().is_none_or(|h| h.connection != connection) {
            return Effects::default();
        }
        let fx = self.detach(&mut st, "connection closed");
        drop(st);
        self.cv.notify_all();
        fx
    }

    /// Periodic work: staleness, console session change, R3 timers.
    pub fn tick(&self) -> Effects {
        let now = self.now();
        let console = self.cfg.console.as_ref().map(|c| c.session());
        let mut st = self.lock();
        let mut fx = Effects::default();
        if let Some(h) = &st.host {
            if now.saturating_duration_since(h.last_poll) >= STALE_AFTER {
                fx.merge(self.detach(&mut st, "no poll for 10 s"));
            } else if let Some(active) = console
                && (active.is_none() || h.caller.session != active)
            {
                fx.merge(self.detach(&mut st, "console session changed"));
            }
        }
        self.update_handover(&mut st, now, &mut fx);
        let changed = !fx.is_empty();
        drop(st);
        if changed {
            self.cv.notify_all();
        }
        fx
    }

    fn check_host<'a>(&self, st: &'a mut State, connection: u64) -> Result<&'a mut Host> {
        match &mut st.host {
            Some(h) if h.connection == connection => Ok(h),
            _ => Err(
                Error::invalid_params("this connection has not attached a bridge host")
                    .with_reason(orlum_core::reason::BRIDGE_NOT_ATTACHED)
                    .with_hint("Call bridge.attach on this connection first."),
            ),
        }
    }

    /// First half of `bridge.poll`: check the connection and take the host's results.
    pub fn poll_results(&self, connection: u64, results: &[BridgeResult]) -> Result<Effects> {
        let now = self.now();
        let mut st = self.lock();
        self.check_host(&mut st, connection)?.last_poll = now;
        let mut fx = Effects::default();
        for r in results {
            let Some(rec) = st
                .devices
                .values_mut()
                .find(|d| d.dev.bridge.name == r.bridge && d.dev.key == r.key)
            else {
                continue;
            };
            if r.seq != rec.sent_seq || r.seq == 0 {
                continue;
            }
            if r.ok {
                if rec.failed {
                    rec.failed = false;
                    fx.results.push((rec.dev.id().clone(), None));
                }
            } else {
                let msg = clean_text(
                    r.message
                        .as_deref()
                        .unwrap_or("the vendor SDK refused the frame"),
                )
                .chars()
                .take(orlum_drivers::sdk::device::MAX_TEXT_LEN)
                .collect::<String>();
                rec.failed = true;
                fx.results.push((rec.dev.id().clone(), Some(msg)));
            }
        }
        Ok(fx)
    }

    /// Second half of `bridge.poll`: wait up to `wait_ms` (at most 2000) for commands.
    pub fn poll_wait(&self, connection: u64, wait_ms: u64) -> Result<BridgePollResult> {
        let deadline = Instant::now() + Duration::from_millis(wait_ms.min(POLL_WAIT_MAX_MS));
        let mut st = self.lock();
        self.check_host(&mut st, connection)?;
        let generation = st.generation;
        let gone = |st: &State| st.shutdown || st.generation != generation;
        loop {
            if gone(&st) {
                return Ok(BridgePollResult::default());
            }
            if !st.order.is_empty() {
                break;
            }
            let now = Instant::now();
            if now >= deadline {
                self.touch(&mut st);
                return Ok(BridgePollResult::default());
            }
            st = self
                .cv
                .wait_timeout(st, deadline - now)
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .0;
        }
        let batch_end = Instant::now() + BATCH;
        loop {
            let now = Instant::now();
            if now >= batch_end {
                break;
            }
            st = self
                .cv
                .wait_timeout(st, batch_end - now)
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .0;
            if gone(&st) {
                return Ok(BridgePollResult::default());
            }
        }
        self.touch(&mut st);
        Ok(BridgePollResult {
            commands: self.drain(&mut st),
        })
    }

    fn touch(&self, st: &mut State) {
        let now = self.now();
        if let Some(h) = &mut st.host {
            h.last_poll = now;
        }
    }

    /// Take pending commands, oldest first, within the answer budget.
    fn drain(&self, st: &mut State) -> Vec<BridgeCommand> {
        let mut out = Vec::new();
        let mut used = 0usize;
        while let Some(id) = st.order.front().cloned() {
            let Some(rec) = st.devices.get_mut(&id) else {
                st.order.pop_front();
                continue;
            };
            let size = match &rec.pending {
                None => {
                    st.order.pop_front();
                    continue;
                }
                Some((_, Cmd::Frame(c))) => COMMAND_OVERHEAD + c.len() * 6,
                Some((_, Cmd::Release)) => COMMAND_OVERHEAD,
            };
            if !out.is_empty() && used + size > self.cfg.budget {
                break;
            }
            st.order.pop_front();
            let Some((seq, cmd)) = rec.pending.take() else {
                continue;
            };
            used += size;
            rec.sent_seq = seq;
            let (kind, colors) = match cmd {
                Cmd::Frame(c) => (BridgeCommandKind::Frame, Some(colors_to_hex(&c))),
                Cmd::Release => (BridgeCommandKind::Release, None),
            };
            out.push(BridgeCommand {
                bridge: rec.dev.bridge.name.to_owned(),
                key: rec.dev.key.clone(),
                seq,
                kind,
                colors,
            });
        }
        out
    }

    /// `bridge.status` for the client on connection `viewer`. The host's process id and
    /// user are shown only to the host's own connection and to `privileged` callers (an
    /// elevated administrator in service mode, the owner of the `run` pipe).
    pub fn status(&self, viewer: u64, privileged: bool) -> BridgeStatusResult {
        let st = self.lock();
        let host = match &st.host {
            Some(h) => {
                let show = privileged || (viewer != 0 && viewer == h.connection);
                BridgeHostStatus {
                    attached: true,
                    pid: h.caller.pid.filter(|_| show),
                    user: h.caller.user.clone().filter(|_| show),
                    version: Some(h.version.clone()),
                    since: Some(h.since.clone()),
                }
            }
            None => BridgeHostStatus::default(),
        };
        let bridges = self
            .specs()
            .map(|s| {
                let enabled = self.enabled(s);
                let rec = st.bridges.get(s.name);
                let (state, message, hint) = if !enabled {
                    (BridgeState::Disabled, None, s.hint(BridgeState::Disabled))
                } else if st.host.is_none() {
                    (BridgeState::NoHost, None, Some(NO_HOST_HINT.to_owned()))
                } else {
                    let state = rec.and_then(|b| b.state).unwrap_or(BridgeState::Error);
                    let message = rec.and_then(|b| b.message.clone());
                    let hint = rec.and_then(|b| b.hint.clone()).or_else(|| s.hint(state));
                    (state, message, hint)
                };
                let devices = st
                    .devices
                    .values()
                    .filter(|r| r.dev.bridge.name == s.name)
                    .map(|r| {
                        let (state, reason) = device_state(&r.own);
                        BridgeStatusDevice {
                            key: r.dev.key.clone(),
                            id: Some(r.dev.id().clone()),
                            name: r.dev.info.name.clone(),
                            kind: r.dev.info.kind.as_str().to_owned(),
                            led_count: r.dev.info.led_count() as u64,
                            state,
                            reason,
                        }
                    })
                    .collect();
                BridgeStatusEntry {
                    name: s.name.to_owned(),
                    driver: s.driver.to_owned(),
                    enabled,
                    prefer: self.prefs(s.name).prefer.as_str().to_owned(),
                    state,
                    message,
                    hint,
                    devices,
                }
            })
            .collect();
        BridgeStatusResult { host, bridges }
    }

    // ----- engine queries -------------------------------------------------------------------

    /// Candidates of the `sdk` bus: every published device, reachable or not. Ownership is
    /// evaluated again first (every rescan).
    pub fn candidates(&self) -> Vec<Candidate> {
        let natives = self.natives();
        let Some(me) = self.me.upgrade() else {
            return Vec::new();
        };
        let link: Arc<dyn SdkLink> = me;
        let mut st = self.lock();
        self.evaluate_all(&mut st, &natives);
        st.devices
            .values()
            .filter(|r| r.own == Ownership::Published)
            .map(|r| {
                Candidate::Sdk(SdkCandidate {
                    device: r.dev.clone(),
                    link: Arc::clone(&link),
                })
            })
            .collect()
    }

    /// R3: this native device belongs to a bridge now and must not be opened.
    pub fn blocks_native(&self, id: &DeviceId) -> bool {
        if id.bus() != "hid" {
            return false;
        }
        let st = self.lock();
        st.bridges.iter().any(|(name, b)| {
            b.handover
                && spec::spec(name, self.cfg.loopback)
                    .is_some_and(|s| s.owns_usb(id.vid(), id.pid()))
        })
    }

    /// A native device of a bridge brand was added or removed and the bridge has devices.
    pub fn concerns(&self, id: &DeviceId) -> bool {
        if id.bus() == BUS {
            return false;
        }
        let st = self.lock();
        st.devices
            .values()
            .any(|r| r.dev.bridge.owns_usb(id.vid(), id.pid()))
    }

    /// The `busy` hint for a native device whose brand has an enabled bridge (design D4).
    pub fn busy_hint(&self, id: &DeviceId) -> Option<String> {
        if id.bus() == BUS {
            return None;
        }
        let spec = self
            .specs()
            .find(|s| s.owns_usb(id.vid(), id.pid()) && self.enabled(s))?;
        Some(format!(
            "The {} application holds this device. To drive it through the vendor SDK instead, set `[bridges.{}] prefer = \"bridge\"` in config.toml and keep `orlum bridge run` running.",
            spec.app, spec.name
        ))
    }

    /// `bridge_host_missing` while a bridge the user enabled by name has no host. They are all
    /// on by default, which alone is no reason to warn somebody who uses none.
    pub fn warning(&self) -> Option<Warning> {
        let chosen = |s: &BridgeSpec| self.enabled(s) && self.cfg.gate.enable.contains(s.driver);
        if !self.specs().any(chosen) || self.lock().host.is_some() {
            return None;
        }
        let signed_in = self
            .cfg
            .console
            .as_ref()
            .is_none_or(|c| c.session().is_some() && c.signed_in());
        Some(Warning {
            code: HOST_MISSING.to_owned(),
            message: "an SDK bridge is enabled but no bridge host is attached".to_owned(),
            hint: Some(
                if signed_in {
                    NO_HOST_HINT
                } else {
                    NOBODY_SIGNED_IN_HINT
                }
                .to_owned(),
            ),
        })
    }

    /// The device id's current record can take frames, or the `offline` error.
    fn check_reachable(&self, st: &State, id: &DeviceId) -> Result<()> {
        let Some(rec) = st.devices.get(id) else {
            return Err(offline_error(
                id,
                "The bridge no longer offers this device; run `orlum devices rescan`.",
            ));
        };
        if rec.own == Ownership::Published && Self::bridge_ok(st, rec.dev.bridge.name) {
            Ok(())
        } else {
            Err(offline_error(id, self.offline_hint(st, rec.dev.bridge)))
        }
    }
}

impl SdkLink for Hub {
    fn open(&self, id: &DeviceId) -> Result<DeviceInfo> {
        let st = self.lock();
        self.check_reachable(&st, id)?;
        st.devices
            .get(id)
            .map(|r| r.dev.info.clone())
            .ok_or_else(|| offline_error(id, NO_HOST_HINT))
    }

    fn submit(&self, id: &DeviceId, colors: &[Rgb]) -> Result<()> {
        let mut st = self.lock();
        self.check_reachable(&st, id)?;
        let State { devices, order, .. } = &mut *st;
        let Some(rec) = devices.get_mut(id) else {
            return Ok(());
        };
        // A frame for an older layout: the worker must reopen with the current record.
        if colors.len() != rec.dev.info.led_count() {
            return Err(offline_error(id, RELAYOUT_HINT));
        }
        rec.seq += 1;
        rec.last_frame = Some(colors.to_vec());
        if rec.pending.is_none() {
            order.push_back(id.clone());
        }
        rec.pending = Some((rec.seq, Cmd::Frame(colors.to_vec())));
        drop(st);
        self.cv.notify_all();
        Ok(())
    }

    fn release(&self, id: &DeviceId) {
        let mut st = self.lock();
        let Some(bridge) = st.devices.get(id).map(|r| r.dev.bridge.name) else {
            return;
        };
        let deliver = Self::bridge_ok(&st, bridge);
        let State { devices, order, .. } = &mut *st;
        let Some(rec) = devices.get_mut(id) else {
            return;
        };
        rec.last_frame = None;
        if !deliver {
            // Nobody to tell: the host releases everything itself when it loses the daemon
            // or its SDK.
            if matches!(rec.pending, Some((_, Cmd::Frame(_)))) {
                rec.pending = None;
            }
            return;
        }
        rec.seq += 1;
        if rec.pending.is_none() {
            order.push_back(id.clone());
        }
        rec.pending = Some((rec.seq, Cmd::Release));
        drop(st);
        self.cv.notify_all();
    }
}

fn check_protocol(protocol: u32) -> Result<()> {
    if protocol == BRIDGE_PROTOCOL {
        Ok(())
    } else {
        Err(Error::unsupported(format!(
            "bridge protocol {protocol} is not supported; this daemon speaks {BRIDGE_PROTOCOL}"
        ))
        .with_reason(orlum_core::reason::BRIDGE_PROTOCOL)
        .with_hint("Use the bridge host from the same Orlum version as the service."))
    }
}

fn device_state(own: &Ownership) -> (BridgeDeviceState, Option<String>) {
    match own {
        Ownership::Published => (BridgeDeviceState::Published, None),
        Ownership::Suppressed(native) => (
            BridgeDeviceState::Suppressed,
            Some(format!("native: {native}")),
        ),
        Ownership::Skipped => (BridgeDeviceState::Skipped, Some("skip".to_owned())),
    }
}

fn millis(d: Duration) -> u64 {
    u64::try_from(d.as_millis()).unwrap_or(u64::MAX)
}

#[cfg(test)]
pub(crate) mod tests;
