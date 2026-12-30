// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! The engine: device registry, scanning, desired-state store and lifecycle.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, RwLock, Weak};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crossbeam_channel::Sender;
use orlum_core::paths::Paths;
use orlum_core::{
    DeviceId, DeviceInfo, DeviceKind, DeviceStatus, ModeSettings, Rgb, Source, StatusInfo,
};
use orlum_drivers::{
    Bus, Candidate, Claim, Detector, Device, DriversConfig, LiveGate, classify_open_error,
    find_claim, gated_error,
};
use orlum_proto::types::{
    ClientInfo, ConnectedClient, DevicesRescanResult, LastChange, Notification, Warning,
    capabilities,
};
use time::OffsetDateTime;

use crate::config::{EngineConfig, OnExit, ZonesConfig};
use crate::diagnostics::conflicts::ConflictState;
use crate::events::{EventBus, Subscription, lock};
use crate::hooks::{DesiredEntry, DesiredSnapshot, EffectProvider, EffectTarget, StatePersistence};
use crate::hue::{DriverHueBackend, HueBackend};
use crate::identity::{self, Identities};
use crate::worker::{self, ClaimId, WorkerCtx, WorkerShared};
use crate::zones::{self as zone_counts, CountOrigin};

/// Bound for `devices.list {wait_scan: true}`.
pub const WAIT_SCAN_BOUND: Duration = Duration::from_secs(5);
/// How long `devices.rescan` waits for the opens it started.
const RESCAN_WAIT: Duration = Duration::from_secs(1);
/// How long a scan waits for a device to close before it opens it with another driver.
const CLOSE_WAIT: Duration = Duration::from_secs(3);

/// Session-change listener: `(session_id, reason)`.
pub(crate) type SessionListener = Box<dyn Fn(u32, u32) + Send + Sync>;

/// Reports `(spawn index, published id)` when a rescan-started open finishes.
type OpenReport = Sender<(usize, Option<DeviceId>)>;

/// How the engine is hosted; reported as `daemon.status` `mode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HostMode {
    Service,
    Run,
    Standalone,
}

impl HostMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Service => "service",
            Self::Run => "run",
            Self::Standalone => "standalone",
        }
    }
}

/// Everything the host passes to [`Engine::new`].
pub struct EngineOptions {
    pub mode: HostMode,
    /// Data root (`config.toml` lives at `paths.config_file()`).
    pub paths: Paths,
    /// Test instance name; `Some(_)` forces virtual-only buses.
    pub instance: Option<String>,
    /// `--virtual`: enable the virtual bus regardless of configuration.
    pub virtual_override: bool,
    pub daemon_version: String,
    /// Already loaded by the host via [`crate::config::load`].
    pub config: EngineConfig,
    pub config_warnings: Vec<Warning>,
    pub effect_provider: Option<Arc<dyn EffectProvider>>,
    pub persistence: Option<Arc<dyn StatePersistence>>,
    /// Bridge access behind `hue.discover`/`hue.pair`/`hue.list`/`hue.forget`. `None` uses
    /// the Hue driver with the key store under `<data_root>\hue`; tests pass a fake.
    pub hue_backend: Option<Arc<dyn HueBackend>>,
}

pub(crate) struct Store {
    pub entries: DesiredSnapshot,
    pub active_profile: Option<String>,
    pub last_changes: BTreeMap<DeviceId, LastChange>,
    /// Devices an effect provider is currently rendering.
    pub effects: BTreeSet<DeviceId>,
}

#[derive(Default)]
pub(crate) struct ScanState {
    pending: usize,
    pub(crate) opening: BTreeSet<DeviceId>,
    /// The opens in `opening` that an enabled driver makes, with the kind the detector knows
    /// before the open (SDK bridge ownership, add-sdk-bridges D4).
    pub(crate) opening_native: BTreeMap<DeviceId, Option<DeviceKind>>,
    pub(crate) initial_done: bool,
}

/// The device engine. Shared by the daemon and standalone mode through
/// [`orlum_proto::session::RequestHandler`].
pub struct Engine {
    pub(crate) me: Weak<Self>,
    pub(crate) mode: HostMode,
    pub(crate) paths: Paths,
    /// What each device was when it last opened.
    identities: Identities,
    pub(crate) instance: Option<String>,
    pub(crate) daemon_version: String,
    config: EngineConfig,
    pub(crate) effect_provider: Option<Arc<dyn EffectProvider>>,
    pub(crate) persistence: Option<Arc<dyn StatePersistence>>,
    /// Philips Hue bridge access for the `hue.*` methods (see [`crate::hue`]).
    pub(crate) hue: Arc<dyn HueBackend>,
    pub(crate) started_at: OffsetDateTime,
    pub(crate) started: Instant,
    pub(crate) buses: Vec<Box<dyn Bus>>,
    pub(crate) devices: RwLock<BTreeMap<DeviceId, Arc<WorkerShared>>>,
    pub(crate) store: Mutex<Store>,
    pub(crate) events: Arc<EventBus>,
    pub(crate) scan: Mutex<ScanState>,
    scan_cv: Condvar,
    threads: Mutex<Vec<JoinHandle<()>>>,
    pub(crate) clients: Mutex<BTreeMap<u64, ConnectedClient>>,
    next_client: AtomicU64,
    warnings: Mutex<Vec<Warning>>,
    capabilities: Mutex<Vec<String>>,
    session_listeners: Mutex<Vec<SessionListener>>,
    suspended: AtomicBool,
    shutting_down: AtomicBool,
    pub(crate) started_flag: AtomicBool,
    /// Serializes plan-then-commit of mutations.
    pub(crate) mutation: Mutex<()>,
    pub(crate) rescan_lock: Mutex<()>,
    /// Background (hotplug/discovery) rescans: 0 idle, 1 running, 2 running + one queued.
    bg_rescan: AtomicU8,
    pub(crate) conflict_state: ConflictState,
    /// Live `[zones."<device-id>"]` counts: loaded from `config.toml`, updated by
    /// `devices.resize_zone` (zone-resize D2).
    pub(crate) zone_config: RwLock<ZonesConfig>,
    /// `<device-id>/<zone>` keys already warned about (both sections set, clamped value).
    zone_warned: Mutex<BTreeSet<String>>,
    /// SDK bridge hub (add-sdk-bridges).
    pub(crate) bridge: Arc<crate::bridge::Hub>,
    /// The gate every bus reads (add-runtime-device-packs D1).
    pub(crate) gate: LiveGate,
    /// `[drivers]` as it is now, and the protocol pack on trial.
    pub(crate) drivers: Mutex<crate::drivers::DriversState>,
    /// Serializes `drivers.set` and the `packs.*` changes.
    pub(crate) driver_changes: Mutex<()>,
    /// Counts changes of the gate or the detector tables, so an open that started before one
    /// is checked again.
    claims_version: AtomicU64,
}

impl Engine {
    /// Build an engine. Performs no I/O; call [`Engine::start`] to restore and scan.
    pub fn new(opts: EngineOptions) -> Arc<Self> {
        Self::with_buses(opts, |_| Vec::new())
    }

    /// [`Engine::new`] with extra buses that share the engine's driver gate (tests).
    pub(crate) fn with_buses(
        opts: EngineOptions,
        extra: impl FnOnce(&LiveGate) -> Vec<Box<dyn Bus>>,
    ) -> Arc<Self> {
        let mut caps = vec![
            capabilities::DEVICES.to_owned(),
            capabilities::STATE_STATIC.to_owned(),
            capabilities::STATE_MODE.to_owned(),
            capabilities::STATE_OFF.to_owned(),
            capabilities::EVENTS.to_owned(),
            capabilities::ZONE_RESIZE.to_owned(),
            capabilities::PROPERTIES.to_owned(),
            capabilities::HUE.to_owned(),
            capabilities::DRIVERS.to_owned(),
        ];
        if opts.effect_provider.is_some() {
            caps.push(capabilities::STATE_EFFECT.to_owned());
            caps.push(capabilities::EFFECTS.to_owned());
        }

        #[cfg(windows)]
        caps.push(capabilities::DIAGNOSTICS_CONFLICTS.to_owned());

        let mut virt = opts.config.r#virtual.clone();
        virt.enabled = opts.virtual_override || opts.config.virtual_enabled();
        // A named test instance only ever sees the virtual bus.
        let mut drivers_cfg = DriversConfig::new().with_virtual(virt);
        let gate = LiveGate::new(crate::drivers::host_gate(&opts.config.drivers, opts.mode));
        drivers_cfg.gate = gate.clone();
        // `[hue]` plus the key store folder `<data_root>\hue`. Pairing (`hue.*`) works in
        // every mode and also while `enabled` is false.
        let mut hue_cfg = opts.config.hue.clone();
        hue_cfg.store_dir = opts.paths.root().join("hue");
        if opts.instance.is_none() {
            if opts.config.buses.hid {
                let mut hid = opts.config.hid.clone();
                // User protocol packs are read unless `[drivers] user_packs = false`.
                if opts.config.drivers.user_packs {
                    hid.user_packs_dir = Some(opts.paths.root().join("protocols"));
                }
                hid.rongyuan = opts.config.rongyuan.clone();
                drivers_cfg.hid = Some(hid);
            }
            if opts.config.buses.wled {
                drivers_cfg.wled = Some(opts.config.wled.clone());
            }
            if opts.config.openrgb.enabled {
                drivers_cfg.openrgb = Some(opts.config.openrgb.clone());
            }
            drivers_cfg.lights = orlum_drivers::net::lights::LightsConfig {
                govee: opts.config.govee.clone(),
                elgato: opts.config.elgato.clone(),
                nanoleaf: opts.config.nanoleaf.clone(),
                ..opts.config.lan_lights.clone()
            };
            if hue_cfg.enabled {
                drivers_cfg.hue = Some(hue_cfg.clone());
            }
            // `[smbus]` (experimental, off by default). PawnIO module files are also looked
            // for in `<data_root>\pawnio\`.
            if opts.config.smbus.enabled {
                let mut smbus = opts.config.smbus.clone();
                smbus.module_dirs.push(opts.paths.root().join("pawnio"));
                drivers_cfg.smbus = Some(smbus);
            }
            // No SMBus backend exists off Windows; `config::load` turned the setting into a
            // warning (add-macos-app D12), so no bus is built that could only fail its scans.
            #[cfg(not(windows))]
            {
                drivers_cfg.smbus = None;
            }
        }
        // The default backend is the Hue driver; a host (or a test) may supply its own.
        let hue: Arc<dyn HueBackend> = match opts.hue_backend {
            Some(backend) => backend,
            None => Arc::new(DriverHueBackend::new(hue_cfg)),
        };
        // The `os` bus is read-only (host and GPU sensors). A named test instance scans it
        // only when `[sensors] enabled = true` is written explicitly.
        #[cfg(windows)]
        if opts.config.sensors.is_enabled(opts.instance.is_some()) {
            drivers_cfg.sensors = Some(orlum_drivers::os::OsConfig {
                nvml: opts.config.sensors.nvml,
                nvapi: opts.config.sensors.nvapi,
                adlx: opts.config.sensors.adlx,
                interval: Duration::from_millis(opts.config.sensors.interval_ms),
                gigabyte_layouts: opts.config.gigabyte_gpu.layouts.clone(),
            });
        }
        let mut buses = orlum_drivers::buses(&drivers_cfg);
        buses.extend(extra(&gate));
        // A trial lives in the process that started it, so a one-shot `--standalone` command
        // cannot offer one.
        if opts.mode != HostMode::Standalone && buses.iter().any(|b| b.packs().is_some()) {
            caps.push(capabilities::PACKS.to_owned());
        }
        let bridge = crate::bridge::glue::setup(
            opts.mode,
            opts.instance.is_some(),
            &opts.config,
            &gate.get(),
            &mut buses,
            &mut caps,
        );
        let pack_warnings = user_pack_warnings(&drivers_cfg);
        tracing::info!(
            buses = ?buses.iter().map(|b| b.name()).collect::<Vec<_>>(),
            "driver buses enabled"
        );

        let now = OffsetDateTime::now_utc();
        let zone_config = opts.config.zones.clone();
        let drivers = crate::drivers::DriversState::new(opts.config.drivers.clone(), opts.mode);
        Arc::new_cyclic(|me| Self {
            me: me.clone(),
            mode: opts.mode,
            identities: Identities::new(opts.paths.root().join(identity::FILE_NAME)),
            paths: opts.paths,
            instance: opts.instance,
            daemon_version: opts.daemon_version,
            config: opts.config,
            effect_provider: opts.effect_provider,
            persistence: opts.persistence,
            hue,
            started_at: now,
            started: Instant::now(),
            buses,
            devices: RwLock::new(BTreeMap::new()),
            store: Mutex::new(Store {
                entries: BTreeMap::new(),
                active_profile: None,
                last_changes: BTreeMap::new(),
                effects: BTreeSet::new(),
            }),
            events: Arc::new(EventBus::default()),
            scan: Mutex::new(ScanState::default()),
            scan_cv: Condvar::new(),
            threads: Mutex::new(Vec::new()),
            clients: Mutex::new(BTreeMap::new()),
            next_client: AtomicU64::new(1),
            warnings: Mutex::new(
                opts.config_warnings
                    .into_iter()
                    .chain(pack_warnings)
                    .collect(),
            ),
            capabilities: Mutex::new(caps),
            session_listeners: Mutex::new(Vec::new()),
            suspended: AtomicBool::new(false),
            shutting_down: AtomicBool::new(false),
            started_flag: AtomicBool::new(false),
            mutation: Mutex::new(()),
            rescan_lock: Mutex::new(()),
            bg_rescan: AtomicU8::new(0),
            conflict_state: ConflictState::default(),
            zone_config: RwLock::new(zone_config),
            zone_warned: Mutex::new(BTreeSet::new()),
            bridge,
            gate,
            drivers: Mutex::new(drivers),
            driver_changes: Mutex::new(()),
            claims_version: AtomicU64::new(0),
        })
    }

    /// Restore state from the persistence provider and start the initial scan on a
    /// background thread. Returns immediately. Calling it twice has no effect.
    pub fn start(&self) {
        if self.started_flag.swap(true, Ordering::SeqCst) {
            return;
        }
        let Some(me) = self.me.upgrade() else {
            return;
        };
        for bus in &self.buses {
            let weak = self.me.clone();
            let bus_name = bus.name();
            bus.set_change_notifier(Arc::new(move || {
                tracing::debug!(bus = bus_name, "bus change notification");
                if let Some(e) = weak.upgrade() {
                    e.request_background_rescan();
                }
            }));
        }
        self.start_conflict_watch();
        self.start_bridge();
        let handle = std::thread::Builder::new()
            .name("orlum-scan".to_owned())
            .spawn(move || {
                if let Some(p) = me.persistence.clone() {
                    match p.load() {
                        Ok(entries) => {
                            let n = entries.len();
                            lock(&me.store).entries.extend(entries);
                            tracing::info!(entries = n, "restored desired state");
                        }
                        Err(e) => {
                            tracing::warn!(error = %e, "failed to restore desired state");
                            me.add_warning(Warning {
                                code: "state_restore_failed".to_owned(),
                                message: format!("could not restore the saved state: {e}"),
                                hint: e.hint().map(str::to_owned),
                            });
                        }
                    }
                }
                me.scan_buses(None, None);
                let mut scan = lock(&me.scan);
                scan.initial_done = true;
                drop(scan);
                me.scan_cv.notify_all();
            });
        match handle {
            Ok(h) => lock(&self.threads).push(h),
            Err(e) => tracing::error!(error = %e, "failed to spawn scan thread"),
        }
    }

    /// The configuration the engine was built with.
    pub fn config(&self) -> &EngineConfig {
        &self.config
    }

    pub fn mode(&self) -> HostMode {
        self.mode
    }

    pub fn paths(&self) -> &Paths {
        &self.paths
    }

    pub fn instance(&self) -> Option<&str> {
        self.instance.as_deref()
    }

    /// Subscribe to notifications (design D7). An empty `events` list means every event.
    pub fn subscribe(
        &self,
        events: Vec<String>,
        waker: Box<dyn Fn() + Send + Sync>,
    ) -> Arc<Subscription> {
        self.events.subscribe(events, waker)
    }

    /// Publish a notification to every subscriber (used by later changes, e.g.
    /// `profile.changed`).
    pub fn publish(&self, n: Notification) {
        self.events.publish(n);
    }

    pub fn add_warning(&self, w: Warning) {
        let mut ws = lock(&self.warnings);
        if !ws
            .iter()
            .any(|x| x.code == w.code && x.message == w.message)
        {
            ws.push(w);
        }
    }

    /// Keep only the warnings for which `keep` returns `true`.
    pub(crate) fn retain_warnings(&self, keep: impl Fn(&Warning) -> bool) {
        lock(&self.warnings).retain(|w| keep(w));
    }

    pub fn clear_warnings(&self, code: &str) {
        lock(&self.warnings).retain(|w| w.code != code);
    }

    pub fn warnings(&self) -> Vec<Warning> {
        let mut warnings = lock(&self.warnings).clone();
        warnings.extend(self.bridge_warning());
        warnings
    }

    /// Advertise an extra capability in `daemon.hello` (e.g. `profiles`).
    pub fn add_capability(&self, cap: &str) {
        let mut caps = lock(&self.capabilities);
        if !caps.iter().any(|c| c == cap) {
            caps.push(cap.to_owned());
        }
    }

    pub(crate) fn capability_list(&self) -> Vec<String> {
        lock(&self.capabilities).clone()
    }

    /// Register a listener for session-change events (mvp-03 console-user tracking).
    pub fn add_session_listener(&self, listener: SessionListener) {
        lock(&self.session_listeners).push(listener);
    }

    /// Forward a session change to the registered listeners. Never touches devices.
    pub fn session_changed(&self, session_id: u32, reason: u32) {
        let listeners = lock(&self.session_listeners);
        if listeners.is_empty() {
            tracing::debug!(session_id, reason, "session change (no listener)");
            return;
        }
        for l in listeners.iter() {
            l(session_id, reason);
        }
    }

    /// Pause all device writes, including keepalives.
    pub fn suspend(&self) {
        tracing::info!("suspend: pausing device writes");
        self.suspended.store(true, Ordering::SeqCst);
        for d in self.device_list() {
            d.set_suspended(true);
        }
    }

    /// Resume writes, reopen failed devices and force a reapply of every desired state.
    pub fn resume(&self) {
        tracing::info!("resume: reapplying desired state");
        self.suspended.store(false, Ordering::SeqCst);
        for d in self.device_list() {
            d.set_suspended(false);
            self.reapply_properties(&d);
        }
    }

    /// Rescan every bus: publish new devices, remove vanished ones (same as `devices.rescan`).
    pub fn rescan(&self) -> DevicesRescanResult {
        let _guard = lock(&self.rescan_lock);
        self.rescan_locked()
    }

    /// Change which driver claims which device, then rescan: devices whose claim changed are
    /// closed and opened again, and every other device keeps running. `change` replaces the
    /// gate or a detector table.
    pub(crate) fn change_claims<T>(&self, change: impl FnOnce() -> T) -> T {
        let _guard = lock(&self.rescan_lock);
        let out = change();
        self.claims_version.fetch_add(1, Ordering::SeqCst);
        if self.started_flag.load(Ordering::SeqCst) && !self.is_shutting_down() {
            // Opens that are still running used the old claims; let them publish first.
            self.wait_scan(WAIT_SCAN_BOUND);
            let r = self.rescan_locked();
            tracing::info!(
                added = r.added.len(),
                removed = r.removed.len(),
                opening = r.opening.len(),
                "drivers changed"
            );
        }
        out
    }

    fn rescan_locked(&self) -> DevicesRescanResult {
        let (tx, rx) = crossbeam_channel::unbounded();
        let (spawned, removed) = self.scan_buses(Some(tx), None);
        let deadline = Instant::now() + RESCAN_WAIT;
        let mut result = DevicesRescanResult {
            removed,
            ..DevicesRescanResult::default()
        };
        let mut pending: BTreeSet<usize> = (0..spawned.len()).collect();
        while !pending.is_empty() {
            match rx.recv_deadline(deadline) {
                Ok((idx, published)) => {
                    pending.remove(&idx);
                    if let Some(id) = published {
                        result.added.push(id);
                    }
                }
                Err(_) => break,
            }
        }
        for idx in pending {
            if let Some(Some(id)) = spawned.get(idx) {
                result.opening.push(id.clone());
            }
        }
        result.added.sort();
        result.opening.sort();
        result
    }

    /// Queue a rescan on a background thread (bus change notifications: HID hotplug, mDNS).
    /// Coalesces: while one runs, at most one more is queued.
    pub fn request_background_rescan(&self) {
        if self.is_shutting_down() || !self.started_flag.load(Ordering::SeqCst) {
            return;
        }
        // 0 -> 1 starts a thread; 1 -> 2 queues one; 2 stays.
        let prev = self
            .bg_rescan
            .try_update(Ordering::SeqCst, Ordering::SeqCst, |s| Some((s + 1).min(2)))
            .unwrap_or(2);
        if prev != 0 {
            return;
        }
        let Some(me) = self.me.upgrade() else {
            self.bg_rescan.store(0, Ordering::SeqCst);
            return;
        };
        let spawn = std::thread::Builder::new()
            .name("orlum-rescan".to_owned())
            .spawn(move || {
                loop {
                    if !me.is_shutting_down() {
                        // Let the initial scan finish first so it is not duplicated.
                        me.wait_scan(WAIT_SCAN_BOUND);
                        let r = me.rescan();
                        tracing::info!(
                            added = r.added.len(),
                            removed = r.removed.len(),
                            opening = r.opening.len(),
                            "background rescan"
                        );
                    }
                    // 2 -> 1: run the queued one; 1 -> 0: done.
                    let prev = me.bg_rescan.fetch_sub(1, Ordering::SeqCst);
                    if prev <= 1 {
                        break;
                    }
                }
            });
        if let Err(e) = spawn {
            tracing::error!(error = %e, "failed to spawn rescan thread");
            self.bg_rescan.store(0, Ordering::SeqCst);
        }
    }

    /// Whether the initial scan is complete (no open in progress).
    pub fn scan_complete(&self) -> bool {
        let s = lock(&self.scan);
        s.initial_done && s.pending == 0
    }

    /// Block until the initial scan completes or `bound` passes.
    pub fn wait_scan(&self, bound: Duration) {
        let deadline = Instant::now() + bound;
        let mut s = lock(&self.scan);
        while !(s.initial_done && s.pending == 0) {
            let now = Instant::now();
            if now >= deadline {
                return;
            }
            s = self
                .scan_cv
                .wait_timeout(s, deadline - now)
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .0;
        }
    }

    /// Ids of every published device.
    pub fn device_ids(&self) -> Vec<DeviceId> {
        self.read_devices().keys().cloned().collect()
    }

    /// Current info and status of a published device.
    pub fn device(&self, id: &DeviceId) -> Option<(DeviceInfo, StatusInfo)> {
        self.read_devices().get(id).map(|d| (d.info(), d.status()))
    }

    /// Copy of the whole desired-state store (including devices not connected).
    pub fn desired_snapshot(&self) -> DesiredSnapshot {
        lock(&self.store).entries.clone()
    }

    pub fn active_profile(&self) -> Option<String> {
        lock(&self.store).active_profile.clone()
    }

    /// Set (or clear) the active profile reported by `state.get`. Any later `state.*`
    /// mutation clears it.
    pub fn set_active_profile(&self, name: Option<String>) {
        lock(&self.store).active_profile = name;
    }

    /// Apply on-exit behavior, flush the persistence provider and close every device,
    /// bounded by `deadline`.
    pub fn shutdown(&self, deadline: Duration) {
        if self.shutting_down.swap(true, Ordering::SeqCst) {
            return;
        }
        let end = Instant::now() + deadline;
        tracing::info!("engine shutdown");
        self.bridge.shutdown();
        let running: Vec<DeviceId> = {
            let mut store = lock(&self.store);
            std::mem::take(&mut store.effects).into_iter().collect()
        };
        if let Some(p) = &self.effect_provider
            && !running.is_empty()
        {
            p.stop(&running);
        }
        let entries = self.desired_snapshot();
        for d in self.device_list() {
            d.bump_epoch();
            let managed = entries
                .get(&d.id)
                .and_then(|e| e.source.as_ref())
                .is_some_and(|s| !matches!(s, Source::External));
            // The bridge host releases `sdk` devices itself when it loses the daemon (D3).
            let action = if managed && d.bus != orlum_drivers::sdk::BUS {
                self.config.on_exit.for_device(&d.id).clone()
            } else {
                OnExit::Keep
            };
            d.request_stop(action);
        }
        if let Some(p) = &self.persistence {
            p.flush(end);
        }
        let threads = std::mem::take(&mut *lock(&self.threads));
        loop {
            if threads.iter().all(JoinHandle::is_finished) {
                break;
            }
            if Instant::now() >= end {
                for t in threads.iter().filter(|t| !t.is_finished()) {
                    tracing::warn!(
                        thread = t.thread().name().unwrap_or("?"),
                        "device did not finish on-exit handling before the deadline"
                    );
                }
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        for t in threads {
            let _ = t.join();
        }
    }

    pub(crate) fn is_shutting_down(&self) -> bool {
        self.shutting_down.load(Ordering::SeqCst)
    }

    pub(crate) fn read_devices(
        &self,
    ) -> std::sync::RwLockReadGuard<'_, BTreeMap<DeviceId, Arc<WorkerShared>>> {
        self.devices
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn write_devices(
        &self,
    ) -> std::sync::RwLockWriteGuard<'_, BTreeMap<DeviceId, Arc<WorkerShared>>> {
        self.devices
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub(crate) fn device_list(&self) -> Vec<Arc<WorkerShared>> {
        self.read_devices().values().cloned().collect()
    }

    pub(crate) fn new_client_id(&self) -> u64 {
        self.next_client.fetch_add(1, Ordering::SeqCst)
    }

    pub(crate) fn scan_running(&self) -> bool {
        !self.scan_complete()
    }

    /// Enumerate every bus (or only the bus named `only`) and open unknown candidates.
    /// Returns the provisional ids of the spawned opens (by spawn index) and the removed
    /// device ids.
    pub(crate) fn scan_buses(
        &self,
        report: Option<OpenReport>,
        only: Option<&str>,
    ) -> (Vec<Option<DeviceId>>, Vec<DeviceId>) {
        let mut spawned = Vec::new();
        let mut removed = Vec::new();
        for bus in &self.buses {
            let bus_name = bus.name();
            if only.is_some_and(|n| n != bus_name) {
                continue;
            }
            let candidates = match bus.scan() {
                Ok(c) => c,
                Err(e) => {
                    tracing::warn!(bus = bus_name, error = %e, "bus scan failed");
                    continue;
                }
            };
            let mut seen = BTreeSet::new();
            let mut all_identified = true;
            for cand in candidates {
                // A device only a switched-off driver claims is published as `unsupported`
                // with a hint and never opened (add-broad-device-support D1).
                let (detector, allowed) = match find_claim(bus.as_ref(), &cand) {
                    Some(Claim::Open(d)) => (d, true),
                    Some(Claim::Gated(d)) => (d, false),
                    None => continue,
                };
                let known = detector.identify(&cand);
                // R3: a brand handed to its SDK bridge is not opened natively.
                if known
                    .as_ref()
                    .is_some_and(|id| self.bridge.blocks_native(id))
                {
                    continue;
                }
                match &known {
                    Some(id) => {
                        seen.insert(id.clone());
                        let published = self.read_devices().get(id).cloned();
                        if let Some(d) = published {
                            let claim = ClaimId {
                                driver: detector.name(),
                                allowed,
                                key: detector.claim_key(&cand),
                            };
                            if d.is_claimed_as(claim) {
                                // Published but never/no longer opened: retry now.
                                if d.status().status != DeviceStatus::Ok {
                                    d.retry_open();
                                }
                                continue;
                            }
                            tracing::info!(
                                device_id = %id,
                                bus = bus_name,
                                driver = detector.name(),
                                from = d.driver,
                                allowed,
                                "the device changes drivers"
                            );
                            self.remove_device(id);
                            if !d.wait_closed(CLOSE_WAIT) {
                                tracing::warn!(device_id = %id, bus = bus_name, driver = d.driver, "the device did not close in time");
                            }
                        }
                        if lock(&self.scan).opening.contains(id) {
                            continue;
                        }
                    }
                    None => all_identified = false,
                }
                let idx = spawned.len();
                spawned.push(known.clone());
                self.spawn_open(
                    bus_name,
                    detector,
                    allowed,
                    cand,
                    known,
                    report.clone().map(|tx| (idx, tx)),
                );
            }
            if all_identified {
                let gone: Vec<DeviceId> = self
                    .read_devices()
                    .iter()
                    .filter(|(id, d)| d.bus == bus_name && !seen.contains(*id))
                    .map(|(id, _)| id.clone())
                    .collect();
                for id in gone {
                    self.remove_device(&id);
                    removed.push(id);
                }
            }
        }
        (spawned, removed)
    }

    pub(crate) fn remove_device(&self, id: &DeviceId) {
        let Some(shared) = self.write_devices().remove(id) else {
            return;
        };
        let was_effect = lock(&self.store).effects.remove(id);
        if was_effect && let Some(p) = &self.effect_provider {
            p.stop(std::slice::from_ref(id));
        }
        shared.bump_epoch();
        shared.request_stop(OnExit::Keep);
        tracing::info!(device_id = %id, bus = shared.bus, driver = shared.driver, "device removed");
        self.events
            .publish(Notification::DeviceRemoved { id: id.clone() });
        self.bridge_native_changed(id);
    }

    fn spawn_open(
        &self,
        bus: &'static str,
        detector: &'static dyn Detector,
        allowed: bool,
        cand: Candidate,
        known: Option<DeviceId>,
        report: Option<(usize, OpenReport)>,
    ) {
        let Some(me) = self.me.upgrade() else {
            return;
        };
        let kind = detector.known_kind(&cand);
        {
            let mut scan = lock(&self.scan);
            scan.pending += 1;
            if let Some(id) = &known {
                scan.opening.insert(id.clone());
                if allowed {
                    scan.opening_native.insert(id.clone(), kind);
                }
            }
        }
        let label = cand.label();
        let name = format!("orlum-dev:{label}");
        let spawn = std::thread::Builder::new().name(name).spawn(move || {
            let published = me.open_and_run(bus, detector, allowed, cand, known.clone(), report);
            // `open_and_run` returns only after an unpublished open or after the worker stops.
            let _ = published;
        });
        match spawn {
            Ok(h) => {
                let mut threads = lock(&self.threads);
                threads.retain(|t| !t.is_finished());
                threads.push(h);
            }
            Err(e) => {
                tracing::error!(bus, candidate = %label, error = %e, "failed to spawn open thread");
                let mut scan = lock(&self.scan);
                scan.pending -= 1;
            }
        }
    }

    fn finish_open(&self, known: Option<&DeviceId>) {
        let mut scan = lock(&self.scan);
        scan.pending = scan.pending.saturating_sub(1);
        if let Some(id) = known {
            scan.opening.remove(id);
            scan.opening_native.remove(id);
        }
        drop(scan);
        self.scan_cv.notify_all();
    }

    /// Drop the marks a fresh candidate got when its open told its id (`known` has its own).
    fn forget_opening(&self, known: Option<&DeviceId>, id: &DeviceId) {
        if known != Some(id) {
            let mut scan = lock(&self.scan);
            scan.opening.remove(id);
            scan.opening_native.remove(id);
        }
    }

    /// Open one candidate; on success (or a classified failure) publish it and run its
    /// worker on this thread.
    fn open_and_run(
        self: Arc<Self>,
        bus: &'static str,
        detector: &'static dyn Detector,
        allowed: bool,
        cand: Candidate,
        known: Option<DeviceId>,
        report: Option<(usize, OpenReport)>,
    ) -> bool {
        let driver = detector.name();
        let claims_version = self.claims_version.load(Ordering::SeqCst);
        let claim = ClaimId {
            driver,
            allowed,
            key: detector.claim_key(&cand),
        };
        let label = cand.label();
        // Events of the open run inside a `device` span (AGENTS.md, Logging Conventions). A
        // fresh candidate has no id until it is open, so its span is replaced then rather than
        // recorded into: `Span::record` is appended once per fmt layer, which doubles the field.
        // The worker opens its own span.
        let device_span = |id: Option<&DeviceId>| match id {
            Some(id) => tracing::info_span!(parent: None, "device", device_id = %id, bus, driver),
            None => tracing::info_span!(parent: None, "device", bus, driver),
        };
        let mut span = device_span(known.as_ref()).entered();
        let send_report = |id: Option<DeviceId>| {
            if let Some((idx, tx)) = &report {
                let _ = tx.send((*idx, id));
            }
        };

        let open = |cand: &Candidate, known: Option<&DeviceId>| {
            if allowed {
                detector.open(cand)
            } else {
                Err(gated_error(detector, known))
            }
        };
        let (shared, dev) = match open(&cand, known.as_ref()) {
            Ok(mut dev) => {
                if known.as_ref() != Some(&dev.info().id) {
                    drop(span);
                    span = device_span(Some(&dev.info().id)).entered();
                }
                self.fit_zone_counts(dev.as_mut(), driver);
                let info = worker::published_info(dev.as_ref());
                if self.is_shutting_down() || self.read_devices().contains_key(&info.id) {
                    let mut dev = dev;
                    let _ = dev.close();
                    self.finish_open(known.as_ref());
                    send_report(None);
                    return false;
                }
                tracing::info!(name = %info.name, "device opened");
                let (shared, cmd_rx, wake_rx) =
                    WorkerShared::new(info, worker::ok_status(dev.as_ref()), true, bus, driver);
                shared.set_poll_interval(dev.property_poll_interval());
                ((shared, cmd_rx, wake_rx), Some(dev))
            }
            Err(e) => match (classify_open_error(&e), known.clone()) {
                (Some(status), Some(id)) if !self.is_shutting_down() => {
                    let hint = if allowed {
                        self.conflict_hint(&id, status)
                    } else {
                        None
                    }
                    .unwrap_or_else(|| e.hint().map_or_else(|| e.to_string(), str::to_owned));
                    if allowed {
                        tracing::warn!(candidate = %label, status = %status, error = %e, "device open failed; will retry");
                    } else {
                        tracing::info!(candidate = %label, "device has a switched-off driver; published as unsupported");
                    }
                    // A bridge device keeps its real zones while it is offline (D3).
                    let mut info = detector.offline_info(&cand).unwrap_or_else(|| {
                        synthesized_info(id.clone(), cand.product_name(), &label)
                    });
                    self.identities.restore(&id, &mut info);
                    let (shared, cmd_rx, wake_rx) = WorkerShared::new(
                        info,
                        StatusInfo::new(status).with_hint(hint),
                        false,
                        bus,
                        driver,
                    );
                    if let Some(kind) = detector.known_kind(&cand) {
                        shared.set_detected_kind(kind);
                    }
                    ((shared, cmd_rx, wake_rx), None)
                }
                _ => {
                    if allowed {
                        tracing::warn!(candidate = %label, error = %e, "failed to open device; not published");
                    }
                    self.finish_open(known.as_ref());
                    send_report(None);
                    return false;
                }
            },
        };
        let (shared, cmd_rx, wake_rx) = shared;
        shared.set_claim(claim);
        shared.set_driver_of(detector, dev.as_deref());
        let id = shared.id.clone();
        if self.suspended.load(Ordering::SeqCst) {
            shared.set_suspended(true);
        }
        {
            let mut devices = self.write_devices();
            // R3 (add-sdk-bridges D4): the brand may have gone to its SDK bridge while this
            // open ran. Checked under the devices lock (lock order: devices, then hub), so
            // the hand-over's removal pass either sees this device or this check sees the
            // hand-over: never two writers.
            if self.bridge.blocks_native(&id) {
                drop(devices);
                tracing::info!(
                    "native device handed to its SDK bridge while opening; not published"
                );
                if let Some(mut dev) = dev {
                    let _ = dev.close();
                }
                self.finish_open(known.as_ref());
                self.forget_opening(known.as_ref(), &id);
                send_report(None);
                return false;
            }
            devices.insert(id.clone(), Arc::clone(&shared));
        }
        self.forget_opening(known.as_ref(), &id);
        self.events.publish(Notification::DeviceAdded {
            device: shared.summary(),
        });
        self.bridge_native_changed(&id);
        if dev.is_some() {
            self.device_opened(&shared, true);
        }
        self.finish_open(known.as_ref());
        if self.claims_version.load(Ordering::SeqCst) != claims_version {
            // The gate or the table changed while this open ran: check the claim again.
            self.request_background_rescan();
        }
        send_report(Some(id));

        let ctx = WorkerCtx {
            shared,
            cmd_rx,
            wake_rx,
            events: Arc::clone(&self.events),
            engine: Arc::downgrade(&self),
            reopen: {
                let weak = Arc::downgrade(&self);
                Box::new(move || {
                    if !allowed {
                        return Err(gated_error(detector, known.as_ref()));
                    }
                    let mut dev = detector.open(&cand)?;
                    if let Some(engine) = weak.upgrade() {
                        engine.fit_zone_counts(dev.as_mut(), driver);
                    }
                    Ok(dev)
                })
            },
        };
        drop(span);
        drop(self);
        worker::run(ctx, dev);
        true
    }

    /// Resolved LED count of one zone of a device (design D4), or `None` when the zone is
    /// not resizable.
    pub(crate) fn resolve_zone_count(
        &self,
        id: &DeviceId,
        driver: &str,
        zone: &orlum_core::Zone,
    ) -> Option<zone_counts::Resolved> {
        let configured = zone_counts::configured(
            &self
                .zone_config
                .read()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
            id,
            zone.name(),
        );
        let legacy = zone_counts::legacy(&self.config.hid.msi_mysticlight, driver, zone.name());
        let resolved = zone_counts::resolve(zone, configured, legacy)?;
        let key = format!("{id}/{}", zone.name());
        if configured.is_some() && legacy.is_some() && lock(&self.zone_warned).insert(key.clone()) {
            tracing::warn!(
                zone = zone.name(),
                "both [zones] and [hid.msi_mysticlight] set this zone's LED count; using [zones]"
            );
        }
        if let Some(raw) = resolved.clamped_from {
            let w = Warning {
                code: "config_invalid".to_owned(),
                message: format!(
                    "{} is outside {}..={}; using {}",
                    zone_counts::clamp_warning_prefix(raw, id, zone.name()),
                    zone.resizable().map_or(0, |r| *r.start()),
                    zone.resizable().map_or(0, |r| *r.end()),
                    resolved.count
                ),
                hint: Some(format!(
                    "Run `orlum zone resize {id} \"{}\" <count>` with a count in range.",
                    zone.name()
                )),
            };
            if lock(&self.zone_warned).insert(format!("{key}#clamped")) {
                tracing::warn!(zone = zone.name(), "{}", w.message);
            }
            self.add_warning(w);
        }
        Some(resolved)
    }

    /// Apply the resolved LED count of every resizable zone to a freshly opened device.
    /// Sends nothing to the hardware: drivers only record the new length.
    pub(crate) fn fit_zone_counts(&self, dev: &mut dyn Device, driver: &str) {
        let info = dev.info().clone();
        for zone in &info.zones {
            let Some(r) = self.resolve_zone_count(&info.id, driver, zone) else {
                continue;
            };
            if r.count == zone.len() {
                continue;
            }
            match dev.resize_zone(zone.name(), r.count) {
                Ok(()) => tracing::info!(
                    zone = zone.name(),
                    from = zone.len(),
                    to = r.count,
                    origin = match r.origin {
                        CountOrigin::Zones => "zones",
                        CountOrigin::Legacy => "legacy",
                        CountOrigin::Default => "default",
                        CountOrigin::Controller => "controller",
                    },
                    "zone LED count set"
                ),
                Err(e) => tracing::warn!(
                    zone = zone.name(),
                    error = %e,
                    "could not set the zone LED count"
                ),
            }
        }
    }

    /// Called when a device has a live handle. On the first open, apply its desired entry
    /// (restored by a provider or recorded while it was unavailable).
    pub(crate) fn device_opened(&self, shared: &Arc<WorkerShared>, initial: bool) {
        // Values the device forgets on power loss come back after every open (design D6).
        self.reapply_properties(shared);
        // The PC and its graphics cards are always there, under their own names.
        if shared.bus != "os" {
            self.identities.remember(&shared.info());
        }
        if !initial {
            return;
        }
        let entry = {
            let mut store = lock(&self.store);
            let n = shared.info().led_count();
            store.entries.get_mut(&shared.id).map(|e| {
                // A state saved at another zone length is refitted (zone-resize D5).
                crate::resize::refit_entry_colors(&mut e.source, n);
                e.clone()
            })
        };
        if let Some(entry) = entry {
            self.apply_entry_to_worker(shared, &entry);
        }
    }

    /// Push a desired entry to a device's worker without validation through the planner
    /// (restore path). Problems are logged.
    fn apply_entry_to_worker(&self, shared: &Arc<WorkerShared>, entry: &DesiredEntry) {
        let info = shared.info();
        shared.set_brightness(entry.brightness);
        let id = &shared.id;
        let result: orlum_core::Result<()> = match &entry.source {
            None | Some(Source::External) => Ok(()),
            Some(Source::Static { colors }) => {
                if info.caps.direct {
                    shared.submit_static(colors.clone());
                    Ok(())
                } else {
                    Err(orlum_core::Error::unsupported("device has no direct mode"))
                }
            }
            Some(Source::Off) => {
                if info.caps.direct {
                    shared.submit_static(vec![Rgb::BLACK]);
                    Ok(())
                } else {
                    info.mode_by_name_ignore_case("Off")
                        .and_then(|(i, _)| shared.send_mode(i, ModeSettings::default()).map(|_| ()))
                }
            }
            Some(Source::HardwareMode { mode_name, params }) => {
                info.mode_by_name_ignore_case(mode_name).and_then(|(i, m)| {
                    m.params.validate(params)?;
                    shared.send_mode(i, params.clone()).map(|_| ())
                })
            }
            Some(Source::Effect { effect_id, params }) => match &self.effect_provider {
                Some(p) if info.caps.direct => {
                    let epoch = shared.bump_epoch();
                    let target = EffectTarget {
                        info,
                        sink: shared.sink(epoch),
                    };
                    let r = p.start(effect_id, params, vec![target]);
                    if r.is_ok() {
                        lock(&self.store).effects.insert(id.clone());
                    }
                    r
                }
                Some(_) => Err(orlum_core::Error::unsupported("device has no direct mode")),
                None => Err(orlum_core::Error::unsupported(
                    "effects are not available in this build",
                )),
            },
        };
        if let Err(e) = result {
            tracing::warn!(device_id = %id, bus = shared.bus, driver = shared.driver, error = %e, "could not apply restored state");
        }
    }
}

/// Rejected user protocol packs, as `pack_rejected` warnings (the HID bus loaded them).
fn user_pack_warnings(cfg: &DriversConfig) -> Vec<Warning> {
    if cfg.hid.as_ref().is_none_or(|h| h.user_packs_dir.is_none()) {
        return Vec::new();
    }
    orlum_drivers::hid::pack::load_report()
        .into_iter()
        .map(|problem| {
            tracing::warn!(%problem, "user protocol pack rejected");
            Warning {
                code: "pack_rejected".to_owned(),
                message: format!("protocol pack rejected: {problem}"),
                hint: Some(
                    "Fix or remove the file in the protocols folder and restart Orlum; the other packs still load. See docs/protocol-packs.md."
                        .to_owned(),
                ),
            }
        })
        .collect()
}

/// The description of a device no driver can describe without opening it. The name is the
/// product string, never `label`: that carries the id and the bus location.
fn synthesized_info(id: DeviceId, product: Option<&str>, label: &str) -> DeviceInfo {
    DeviceInfo::new(
        id,
        DeviceKind::Other,
        String::new(),
        product.unwrap_or("Unknown device").to_owned(),
        label.to_owned(),
    )
    .with_min_frame_interval(Duration::from_millis(16))
}

/// Format a time as RFC 3339 UTC.
pub(crate) fn rfc3339(t: OffsetDateTime) -> String {
    t.format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_default()
}

/// Guard returned by `register_client`; unregisters the client on drop.
pub(crate) struct ClientGuard {
    pub engine: Weak<Engine>,
    pub id: u64,
    /// Pipe connection id (`ClientInfo::connection`); a bridge host attached on it detaches.
    pub connection: u64,
}

impl Drop for ClientGuard {
    fn drop(&mut self) {
        if let Some(e) = self.engine.upgrade() {
            lock(&e.clients).remove(&self.id);
            e.bridge_connection_closed(self.connection);
        }
    }
}

pub(crate) fn connected(client: &ClientInfo) -> ConnectedClient {
    ConnectedClient {
        name: client.name.clone(),
        kind: client.kind,
        connected_at: rfc3339(OffsetDateTime::now_utc()),
    }
}

pub(crate) fn status_key(s: DeviceStatus) -> String {
    s.as_str().to_owned()
}
