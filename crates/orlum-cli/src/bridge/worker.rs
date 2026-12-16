// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! `orlum bridge run --worker`: the process that holds the daemon connection and runs every
//! enabled bridge on its own thread (design D1).
//!
//! Each bridge thread owns its [`SdkBackend`] and is the only thread that calls it. Frames
//! reach it through an inbox that keeps one pending command per device (newest wins), so a
//! slow SDK cannot grow memory. Before and after every vendor call the thread writes an
//! `enter <bridge>` / `leave <bridge>` breadcrumb to stdout (the supervisor's pipe), and a
//! heartbeat thread writes `hb` every second.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime};

use orlum_client::{Client, ConnectOptions};
use orlum_core::{Error, ErrorCode, Result, Rgb};
use orlum_drivers::sdk::backends::{BackendEntry, backend};
use orlum_drivers::sdk::{BackendOptions, SdkBackend};
use orlum_proto::bridge::{
    BridgeAttachParams, BridgeCommand, BridgeCommandKind, BridgeConfigParams, BridgeDevice,
    BridgeHostInfo, BridgeOffer, BridgePollParams, BridgeResult, BridgeState, colors_from_hex,
};
use orlum_proto::types::{ClientKind, capabilities};
use tokio::sync::watch;

use super::RunArgs;

/// First retry of a failed `connect`; doubles up to [`RETRY_MAX`].
const RETRY_START: Duration = Duration::from_secs(2);
/// A failed `connect` is retried at least this often.
const RETRY_MAX: Duration = Duration::from_secs(30);
/// While connected, the device list is read again this often.
const REFRESH: Duration = Duration::from_secs(30);
/// How long `bridge.poll` waits for commands.
const POLL_WAIT_MS: u64 = 1000;
/// Attach at most this often (the daemon allows one per second).
const ATTACH_GAP: Duration = Duration::from_millis(1100);
/// The first attach waits this long for every bridge to report its first state.
const FIRST_ATTACH_WAIT: Duration = Duration::from_secs(3);
/// After losing the daemon this long, every bridge releases its devices and disconnects.
const DAEMON_LOSS_RELEASE: Duration = Duration::from_secs(5);
/// A wall-clock jump this large between two loop turns means the machine slept.
const RESUME_GAP: Duration = Duration::from_secs(15);
const CRASHED: &str = "the vendor SDK crashed or stopped answering";

/// Where breadcrumbs go: stdout in the worker, a recorder in tests.
pub(super) type Crumbs = Arc<dyn Fn(&str) + Send + Sync>;

fn stdout_crumbs() -> Crumbs {
    Arc::new(|line: &str| {
        let mut out = std::io::stdout().lock();
        let _ = writeln!(out, "{line}");
        let _ = out.flush();
    })
}

// ----- bridge threads ---------------------------------------------------------------------------

/// One command for a device, as the bridge thread receives it.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Item {
    Frame(u64, Vec<Rgb>),
    Release(u64),
}

#[derive(Default)]
struct InboxState {
    items: BTreeMap<String, Item>,
    reconnect: bool,
    stop: bool,
}

/// One pending command per device, newest wins.
#[derive(Default)]
pub(super) struct Inbox {
    st: Mutex<InboxState>,
    cv: Condvar,
}

impl Inbox {
    fn lock(&self) -> std::sync::MutexGuard<'_, InboxState> {
        self.st
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub(super) fn push(&self, key: String, item: Item) {
        self.lock().items.insert(key, item);
        self.cv.notify_all();
    }

    pub(super) fn reconnect(&self) {
        self.lock().reconnect = true;
        self.cv.notify_all();
    }

    pub(super) fn stop(&self) {
        self.lock().stop = true;
        self.cv.notify_all();
    }

    /// Wait until something arrives or `deadline` passes; take everything.
    fn wait(&self, deadline: Option<Instant>) -> (BTreeMap<String, Item>, bool, bool) {
        let mut st = self.lock();
        loop {
            if st.stop || st.reconnect || !st.items.is_empty() {
                break;
            }
            match deadline {
                Some(d) => {
                    let now = Instant::now();
                    if now >= d {
                        break;
                    }
                    st = self
                        .cv
                        .wait_timeout(st, d - now)
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .0;
                }
                None => {
                    st = self
                        .cv
                        .wait(st)
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                }
            }
        }
        let reconnect = std::mem::take(&mut st.reconnect);
        (std::mem::take(&mut st.items), reconnect, st.stop)
    }
}

/// What a bridge thread tells the worker's main loop.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Report {
    State {
        bridge: &'static str,
        state: BridgeState,
        message: Option<String>,
        hint: Option<String>,
        devices: Vec<BridgeDevice>,
    },
    Result(BridgeResult),
}

/// Make one vendor call between `enter` and `leave` breadcrumbs.
fn guarded<T>(crumbs: &Crumbs, bridge: &str, f: impl FnOnce() -> T) -> T {
    crumbs(&format!("enter {bridge}"));
    let r = f();
    crumbs(&format!("leave {bridge}"));
    r
}

fn state_report(bridge: &'static str, e: &Error) -> Report {
    Report::State {
        bridge,
        state: BridgeState::from_reason(e.reason()),
        message: Some(e.message().to_owned()),
        hint: e.hint().map(str::to_owned),
        devices: Vec::new(),
    }
}

/// The loop of one bridge thread. `make` creates the backend on this thread.
pub(super) fn bridge_loop(
    bridge: &'static str,
    make: impl FnOnce() -> Box<dyn SdkBackend>,
    inbox: Arc<Inbox>,
    tx: Sender<Report>,
    crumbs: Crumbs,
) {
    let mut backend = make();
    let mut connected = false;
    let mut retry = RETRY_START;
    let mut next_connect = Instant::now();
    let mut next_tick: Option<Instant> = None;
    let mut next_refresh = Instant::now() + REFRESH;
    let mut devices: Vec<BridgeDevice> = Vec::new();
    let mut held: BTreeSet<String> = BTreeSet::new();
    let send = |r: Report| {
        let _ = tx.send(r);
    };
    loop {
        let deadline = if connected {
            Some(next_tick.map_or(next_refresh, |t| t.min(next_refresh)))
        } else {
            Some(next_connect)
        };
        let (items, reconnect, stop) = inbox.wait(deadline);
        if stop {
            if connected {
                for key in std::mem::take(&mut held) {
                    let _ = guarded(&crumbs, bridge, || backend.release(&key));
                }
                guarded(&crumbs, bridge, || backend.disconnect());
            }
            return;
        }
        let now = Instant::now();
        if reconnect && connected {
            guarded(&crumbs, bridge, || backend.disconnect());
            held.clear();
            connected = false;
            next_connect = now;
        }
        if !connected {
            // Frames for a bridge that is not connected go nowhere: the daemon stops
            // sending them once it knows the state.
            if now < next_connect {
                continue;
            }
            let r = guarded(&crumbs, bridge, || backend.connect())
                .and_then(|()| guarded(&crumbs, bridge, || backend.devices()));
            match r {
                Ok(list) => {
                    connected = true;
                    retry = RETRY_START;
                    next_tick = backend.tick_interval().map(|i| now + i);
                    next_refresh = now + REFRESH;
                    devices = list;
                    send(Report::State {
                        bridge,
                        state: BridgeState::Ok,
                        message: None,
                        hint: None,
                        devices: devices.clone(),
                    });
                }
                Err(e) => {
                    guarded(&crumbs, bridge, || backend.disconnect());
                    send(state_report(bridge, &e));
                    next_connect = now + retry;
                    retry = (retry * 2).min(RETRY_MAX);
                }
            }
            continue;
        }

        let mut failed: Option<Error> = None;
        let mut wrote = false;
        for (key, item) in items {
            match item {
                Item::Frame(seq, colors) => {
                    let r = guarded(&crumbs, bridge, || backend.write(&key, &colors));
                    send(Report::Result(BridgeResult {
                        bridge: bridge.to_owned(),
                        key: key.clone(),
                        seq,
                        ok: r.is_ok(),
                        message: r.as_ref().err().map(|e| e.message().to_owned()),
                    }));
                    match r {
                        Ok(()) => {
                            wrote = true;
                            held.insert(key);
                        }
                        Err(e) => failed = failed.or(Some(e)),
                    }
                }
                Item::Release(seq) => {
                    let r = guarded(&crumbs, bridge, || backend.release(&key));
                    held.remove(&key);
                    send(Report::Result(BridgeResult {
                        bridge: bridge.to_owned(),
                        key,
                        seq,
                        ok: r.is_ok(),
                        message: r.as_ref().err().map(|e| e.message().to_owned()),
                    }));
                    if let Err(e) = r {
                        failed = failed.or(Some(e));
                    }
                }
            }
        }
        if wrote && failed.is_none() {
            match guarded(&crumbs, bridge, || backend.flush()) {
                Ok(()) => retry = RETRY_START,
                Err(e) => failed = Some(e),
            }
        }
        let now = Instant::now();
        if failed.is_none()
            && let Some(t) = next_tick
            && now >= t
        {
            next_tick = backend.tick_interval().map(|i| now + i);
            if let Err(e) = guarded(&crumbs, bridge, || backend.tick()) {
                failed = Some(e);
            }
        }
        if failed.is_none() && now >= next_refresh {
            next_refresh = now + REFRESH;
            match guarded(&crumbs, bridge, || backend.devices()) {
                Ok(list) if list != devices => {
                    devices = list;
                    send(Report::State {
                        bridge,
                        state: BridgeState::Ok,
                        message: None,
                        hint: None,
                        devices: devices.clone(),
                    });
                }
                Ok(_) => {}
                Err(e) => failed = Some(e),
            }
        }
        // Any SDK error: disconnect, connect again and list the devices again.
        if let Some(e) = failed {
            tracing::warn!(bridge, error = %e, "vendor SDK call failed; reconnecting");
            guarded(&crumbs, bridge, || backend.disconnect());
            held.clear();
            connected = false;
            next_connect = now + retry;
            retry = (retry * 2).min(RETRY_MAX);
            send(state_report(bridge, &e));
        }
    }
}

struct BridgeHandle {
    name: &'static str,
    inbox: Arc<Inbox>,
    thread: Option<JoinHandle<()>>,
}

/// The latest state a bridge reported.
#[derive(Debug, Clone, PartialEq)]
struct Offered {
    state: BridgeState,
    message: Option<String>,
    hint: Option<String>,
    devices: Vec<BridgeDevice>,
}

/// The worker's bridges and what they offer.
pub(super) struct Host {
    bridges: Vec<BridgeHandle>,
    /// Bridges left out after repeated crashes or hangs, and the reason.
    left_out: Vec<(String, String)>,
    reports: Receiver<Report>,
    offered: BTreeMap<&'static str, Offered>,
    /// Something changed since the last attach.
    pub dirty: bool,
    started: Instant,
}

impl Host {
    /// Start one thread per enabled bridge. `make` creates a bridge's backend (on its thread).
    pub(super) fn start(
        enabled: &[(&'static BackendEntry, BackendOptions)],
        without: &[String],
        crumbs: &Crumbs,
    ) -> Self {
        let (tx, reports) = mpsc::channel();
        let mut bridges = Vec::new();
        let mut left_out = Vec::new();
        for (entry, opts) in enabled {
            if without.iter().any(|w| w == entry.name) {
                left_out.push((entry.name.to_owned(), CRASHED.to_owned()));
                continue;
            }
            let inbox = Arc::new(Inbox::default());
            let (entry, opts) = (*entry, opts.clone());
            let (i, t, c) = (Arc::clone(&inbox), tx.clone(), Arc::clone(crumbs));
            let thread = std::thread::Builder::new()
                .name(format!("bridge-{}", entry.name))
                .spawn(move || bridge_loop(entry.name, move || entry.make(&opts), i, t, c));
            match thread {
                Ok(h) => bridges.push(BridgeHandle {
                    name: entry.name,
                    inbox,
                    thread: Some(h),
                }),
                Err(e) => left_out.push((entry.name.to_owned(), format!("cannot start: {e}"))),
            }
        }
        Self {
            bridges,
            left_out,
            reports,
            offered: BTreeMap::new(),
            dirty: true,
            started: Instant::now(),
        }
    }

    /// Every bridge has reported once, or the first-attach wait is over.
    fn ready(&self) -> bool {
        self.bridges
            .iter()
            .all(|b| self.offered.contains_key(b.name))
            || self.started.elapsed() >= FIRST_ATTACH_WAIT
    }

    /// Take the bridge threads' reports; results go to `results` (one per device).
    fn drain(&mut self, results: &mut BTreeMap<(String, String), BridgeResult>) {
        while let Ok(r) = self.reports.try_recv() {
            match r {
                Report::Result(res) => {
                    results.insert((res.bridge.clone(), res.key.clone()), res);
                }
                Report::State {
                    bridge,
                    state,
                    message,
                    hint,
                    devices,
                } => {
                    let new = Offered {
                        state,
                        message,
                        hint,
                        devices,
                    };
                    if self.offered.get(bridge) != Some(&new) {
                        let note = new.message.as_deref().unwrap_or("");
                        eprintln!(
                            "{bridge}: {} ({} devices) {note}",
                            new.state.as_str(),
                            new.devices.len()
                        );
                        self.offered.insert(bridge, new);
                        self.dirty = true;
                    }
                }
            }
        }
    }

    /// The `bridge.attach` request for what the bridges offer now.
    fn attach_params(&self) -> BridgeAttachParams {
        let mut bridges: Vec<BridgeOffer> = self
            .bridges
            .iter()
            .map(|b| match self.offered.get(b.name) {
                Some(o) => BridgeOffer {
                    name: b.name.to_owned(),
                    state: o.state,
                    message: o.message.clone(),
                    hint: o.hint.clone(),
                    devices: o.devices.clone(),
                },
                None => BridgeOffer {
                    name: b.name.to_owned(),
                    state: BridgeState::Error,
                    message: Some("connecting to the vendor SDK".to_owned()),
                    hint: None,
                    devices: Vec::new(),
                },
            })
            .collect();
        bridges.extend(self.left_out.iter().map(|(name, why)| BridgeOffer {
            name: name.clone(),
            state: BridgeState::Error,
            message: Some(why.clone()),
            hint: Some(
                "Restart `orlum bridge run` to try this bridge again; update the vendor application if it keeps failing."
                    .to_owned(),
            ),
            devices: Vec::new(),
        }));
        BridgeAttachParams {
            protocol: orlum_proto::bridge::BRIDGE_PROTOCOL,
            host: BridgeHostInfo {
                version: orlum_core::version::VERSION_STRING.to_string(),
            },
            bridges,
            caller: None,
        }
    }

    /// The daemon refused the attach (limits): offer the bridges' states without devices.
    fn refused(&mut self, e: &Error) {
        for o in self.offered.values_mut() {
            if !o.devices.is_empty() {
                o.devices.clear();
                o.state = BridgeState::Error;
                o.message = Some(format!(
                    "the daemon refused the device list: {}",
                    e.message()
                ));
            }
        }
    }

    /// Hand the daemon's commands to the bridge threads.
    fn dispatch(
        &self,
        commands: Vec<BridgeCommand>,
        results: &mut BTreeMap<(String, String), BridgeResult>,
    ) {
        for c in commands {
            let Some(b) = self.bridges.iter().find(|b| b.name == c.bridge) else {
                continue;
            };
            let item = match c.kind {
                BridgeCommandKind::Release => Item::Release(c.seq),
                BridgeCommandKind::Frame => {
                    match colors_from_hex(c.colors.as_deref().unwrap_or_default()) {
                        Ok(colors) => Item::Frame(c.seq, colors),
                        Err(e) => {
                            results.insert(
                                (c.bridge.clone(), c.key.clone()),
                                BridgeResult {
                                    bridge: c.bridge,
                                    key: c.key,
                                    seq: c.seq,
                                    ok: false,
                                    message: Some(e.message().to_owned()),
                                },
                            );
                            continue;
                        }
                    }
                }
            };
            b.inbox.push(c.key, item);
        }
    }

    /// After resume from sleep: every bridge reconnects its SDK.
    fn reconnect_all(&self) {
        for b in &self.bridges {
            b.inbox.reconnect();
        }
    }

    /// [`Host::stop`] on the blocking pool, so the runtime keeps serving signals meanwhile.
    pub(super) async fn stop_async(self) {
        if let Err(e) = tokio::task::spawn_blocking(move || self.stop()).await {
            tracing::warn!(error = %e, "stopping the bridges failed");
        }
    }

    /// Release every device, disconnect every SDK and end the threads (bounded wait). Blocks
    /// up to 5 s: call [`Host::stop_async`] from async code.
    pub(super) fn stop(mut self) {
        for b in &self.bridges {
            b.inbox.stop();
        }
        let end = Instant::now() + Duration::from_secs(5);
        for b in &mut self.bridges {
            let Some(t) = b.thread.take() else {
                continue;
            };
            while !t.is_finished() && Instant::now() < end {
                std::thread::sleep(Duration::from_millis(20));
            }
            if t.is_finished() {
                let _ = t.join();
            } else {
                tracing::warn!(bridge = b.name, "bridge did not stop in time");
            }
        }
    }

    fn names(&self) -> BTreeSet<String> {
        self.bridges
            .iter()
            .map(|b| b.name.to_owned())
            .chain(self.left_out.iter().map(|(n, _)| n.clone()))
            .collect()
    }
}

// ----- daemon session ---------------------------------------------------------------------------

enum Outcome {
    Stop,
    Lost,
}

async fn connect(instance: &Option<String>) -> Result<Client> {
    let client = Client::connect(ConnectOptions {
        instance: instance.clone(),
        client_name: "orlum-bridge".to_owned(),
        client_kind: ClientKind::Bridge,
        connect_timeout: Duration::from_secs(2),
        request_timeout: Duration::from_secs(5),
    })
    .await
    .map_err(|e| {
        // An older daemon rejects the client kind `bridge` at hello.
        if e.code() == ErrorCode::InvalidParams {
            super::too_old()
        } else {
            e
        }
    })?;
    if !client.has_capability(capabilities::BRIDGES) {
        return Err(super::too_old());
    }
    Ok(client)
}

fn lost(e: &Error) -> bool {
    matches!(e.code(), ErrorCode::DaemonUnavailable | ErrorCode::Internal)
}

/// The backends to run for the daemon's enabled bridges.
fn enabled_backends(
    config: &orlum_proto::bridge::BridgeConfigResult,
    loopback: bool,
) -> Vec<(&'static BackendEntry, BackendOptions)> {
    let elevated = super::is_elevated();
    let loopback_file = std::env::var_os("ORLUM_BRIDGE_LOOPBACK").map(PathBuf::from);
    config
        .bridges
        .iter()
        .filter(|b| b.enabled)
        .filter_map(|b| {
            let entry = backend(&b.name)?;
            if entry.name == "loopback" && !loopback {
                return None;
            }
            Some((
                entry,
                BackendOptions {
                    library: b.library.as_ref().map(PathBuf::from),
                    elevated,
                    loopback_file: loopback_file.clone(),
                },
            ))
        })
        .collect()
}

/// Wait for `d` or a stop request; `true` when stopped.
async fn pause(d: Duration, stop: &mut watch::Receiver<bool>) -> bool {
    let stopped = tokio::select! {
        () = tokio::time::sleep(d) => false,
        _ = stop.wait_for(|s| *s) => true,
    };
    stopped || *stop.borrow()
}

pub(super) async fn run(args: RunArgs, instance: Option<String>) -> Result<()> {
    let crumbs = stdout_crumbs();
    {
        let c = Arc::clone(&crumbs);
        #[expect(
            clippy::infinite_loop,
            reason = "the heartbeat thread is meant to run until the process exits"
        )]
        let _ = std::thread::Builder::new()
            .name("bridge-heartbeat".to_owned())
            .spawn(move || {
                loop {
                    c("hb");
                    std::thread::sleep(Duration::from_secs(1));
                }
            });
    }
    let (stop_tx, mut stop) = watch::channel(false);
    tokio::spawn(stop_signals(stop_tx));
    let mut host: Option<Host> = None;
    let r = run_session(&args, &instance, &crumbs, &mut host, &mut stop).await;
    // Every way out releases the devices held through an SDK and disconnects the SDKs.
    if let Some(h) = host.take() {
        h.stop_async().await;
    }
    r
}

/// The worker's daemon loop. The caller stops `host` on every return.
async fn run_session(
    args: &RunArgs,
    instance: &Option<String>,
    crumbs: &Crumbs,
    host: &mut Option<Host>,
    stop: &mut watch::Receiver<bool>,
) -> Result<()> {
    let loopback = instance.is_some();
    let mut wait = Duration::from_secs(1);
    loop {
        if *stop.borrow() {
            break;
        }
        // Connect and read the configuration; until then no SDK is loaded.
        let client = match connect(instance).await {
            Ok(c) => c,
            Err(e) if e.code() == ErrorCode::Unsupported => return Err(e),
            Err(e) => {
                tracing::debug!(error = %e, "daemon not reachable; retrying");
                if pause(wait, stop).await {
                    break;
                }
                wait = (wait * 2).min(Duration::from_secs(30));
                continue;
            }
        };
        let config = match client
            .bridge_config(BridgeConfigParams {
                protocol: orlum_proto::bridge::BRIDGE_PROTOCOL,
            })
            .await
        {
            Ok(c) => c,
            Err(e) if e.code() == ErrorCode::Unsupported => return Err(super::too_old()),
            Err(e) => {
                tracing::warn!(error = %e, "bridge.config failed; retrying");
                if pause(wait, stop).await {
                    break;
                }
                continue;
            }
        };
        wait = Duration::from_secs(1);
        let enabled = enabled_backends(&config, loopback);
        if enabled.is_empty() {
            eprintln!(
                "Every SDK bridge is switched off. Run `orlum driver enable sdk_icue` (or another bridge driver) as administrator and restart Orlum."
            );
            return Ok(());
        }
        // Keep running bridges across a short daemon outage if the set is the same.
        let names: BTreeSet<String> = enabled.iter().map(|(e, _)| e.name.to_owned()).collect();
        if host.as_ref().is_some_and(|h| h.names() != names)
            && let Some(h) = host.take()
        {
            h.stop_async().await;
        }
        let h = host.get_or_insert_with(|| Host::start(&enabled, &args.without, crumbs));
        h.dirty = true;
        match serve(&client, h, stop).await? {
            Outcome::Stop => break,
            Outcome::Lost => {
                eprintln!("Lost the connection to the Orlum service; reconnecting.");
                let lost_at = Instant::now();
                let mut back = None;
                while lost_at.elapsed() < DAEMON_LOSS_RELEASE {
                    if pause(Duration::from_millis(500), stop).await {
                        break;
                    }
                    if let Ok(c) = connect(instance).await {
                        back = Some(c);
                        break;
                    }
                }
                drop(back);
                if lost_at.elapsed() >= DAEMON_LOSS_RELEASE || *stop.borrow() {
                    // Give control back to the vendor applications.
                    if let Some(h) = host.take() {
                        h.stop_async().await;
                    }
                }
            }
        }
    }
    Ok(())
}

/// Attach and poll until stopped or the daemon is lost.
async fn serve(
    client: &Client,
    host: &mut Host,
    stop: &mut watch::Receiver<bool>,
) -> Result<Outcome> {
    let mut results: BTreeMap<(String, String), BridgeResult> = BTreeMap::new();
    let mut last_attach: Option<Instant> = None;
    let mut attached = false;
    let mut wall = SystemTime::now();
    loop {
        if *stop.borrow() {
            return Ok(Outcome::Stop);
        }
        let now_wall = SystemTime::now();
        if now_wall
            .duration_since(wall)
            .is_ok_and(|gap| gap >= RESUME_GAP)
        {
            tracing::info!("resumed from sleep; reconnecting the SDKs");
            host.reconnect_all();
        }
        wall = now_wall;
        host.drain(&mut results);
        if host.dirty && host.ready() && last_attach.is_none_or(|t| t.elapsed() >= ATTACH_GAP) {
            last_attach = Some(Instant::now());
            match client.bridge_attach(host.attach_params()).await {
                Ok(r) => {
                    attached = true;
                    host.dirty = false;
                    for d in &r.devices {
                        tracing::info!(bridge = %d.bridge, key = %d.key, id = %d.id, state = ?d.state, "bridge device");
                    }
                }
                Err(e) if e.code() == ErrorCode::RateLimited => {}
                Err(e) if e.code() == ErrorCode::InvalidParams => {
                    tracing::warn!(error = %e, "the daemon refused the attach");
                    host.refused(&e);
                }
                Err(e) if lost(&e) => return Ok(Outcome::Lost),
                // Another user is at the console (fast user switching): wait for our turn.
                Err(e) if e.reason() == Some(orlum_core::reason::BRIDGE_NOT_CONSOLE_SESSION) => {
                    tracing::info!("this session is not the console session; waiting");
                    if pause(Duration::from_secs(5), stop).await {
                        return Ok(Outcome::Stop);
                    }
                }
                // Another host is attached, or a daemon too old.
                Err(e) => return Err(e),
            }
        }
        if !attached {
            if pause(Duration::from_millis(200), stop).await {
                return Ok(Outcome::Stop);
            }
            continue;
        }
        let done: Vec<BridgeResult> = std::mem::take(&mut results).into_values().collect();
        let poll = tokio::select! {
            r = client.bridge_poll(BridgePollParams {
                wait_ms: POLL_WAIT_MS,
                results: (!done.is_empty()).then_some(done),
            }) => r,
            _ = stop.wait_for(|s| *s) => return Ok(Outcome::Stop),
        };
        match poll {
            Ok(p) => host.dispatch(p.commands, &mut results),
            Err(e) if e.reason() == Some(orlum_core::reason::BRIDGE_NOT_ATTACHED) => {
                // Detached by the daemon (stale, console change): attach again.
                attached = false;
                host.dirty = true;
            }
            Err(e) if lost(&e) => return Ok(Outcome::Lost),
            Err(e) => {
                tracing::warn!(error = %e, "bridge.poll failed");
                if pause(Duration::from_secs(1), stop).await {
                    return Ok(Outcome::Stop);
                }
            }
        }
    }
}

#[cfg(windows)]
async fn stop_signals(tx: watch::Sender<bool>) {
    use tokio::signal::windows;
    let (Ok(mut c), Ok(mut close), Ok(mut logoff), Ok(mut shutdown)) = (
        windows::ctrl_c(),
        windows::ctrl_close(),
        windows::ctrl_logoff(),
        windows::ctrl_shutdown(),
    ) else {
        return;
    };
    tokio::select! {
        _ = c.recv() => {}
        _ = close.recv() => {}
        _ = logoff.recv() => {}
        _ = shutdown.recv() => {}
    }
    let _ = tx.send(true);
}

#[cfg(not(windows))]
async fn stop_signals(tx: watch::Sender<bool>) {
    if tokio::signal::ctrl_c().await.is_ok() {
        let _ = tx.send(true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Log {
        calls: Vec<String>,
        fail_connect: Option<&'static str>,
        fail_write: bool,
    }

    struct Fake(Arc<Mutex<Log>>);

    impl SdkBackend for Fake {
        fn name(&self) -> &'static str {
            "fake"
        }
        fn connect(&mut self) -> Result<()> {
            let mut l = self.0.lock().expect("lock");
            l.calls.push("connect".into());
            match l.fail_connect.take() {
                Some(reason) => Err(Error::device_io("not running")
                    .with_reason(reason)
                    .with_hint("Start the app.")),
                None => Ok(()),
            }
        }
        fn devices(&mut self) -> Result<Vec<BridgeDevice>> {
            self.0.lock().expect("lock").calls.push("devices".into());
            Ok(vec![BridgeDevice {
                key: "kb".into(),
                name: "Keyboard".into(),
                vendor: String::new(),
                kind: "keyboard".into(),
                model: None,
                usb: None,
                serial: None,
                min_frame_interval_ms: None,
                zones: Vec::new(),
            }])
        }
        fn write(&mut self, key: &str, colors: &[Rgb]) -> Result<()> {
            let mut l = self.0.lock().expect("lock");
            l.calls.push(format!("write {key} {}", colors.len()));
            if l.fail_write {
                Err(Error::device_io("SDK refused"))
            } else {
                Ok(())
            }
        }
        fn flush(&mut self) -> Result<()> {
            self.0.lock().expect("lock").calls.push("flush".into());
            Ok(())
        }
        fn release(&mut self, key: &str) -> Result<()> {
            self.0
                .lock()
                .expect("lock")
                .calls
                .push(format!("release {key}"));
            Ok(())
        }
        fn disconnect(&mut self) {
            self.0.lock().expect("lock").calls.push("disconnect".into());
        }
    }

    fn recv_until(rx: &Receiver<Report>, f: impl Fn(&Report) -> bool) -> Report {
        loop {
            let r = rx.recv_timeout(Duration::from_secs(5)).expect("report");
            if f(&r) {
                return r;
            }
        }
    }

    #[test]
    fn bridge_thread_with_a_fake_backend() {
        let log = Arc::new(Mutex::new(Log {
            fail_connect: Some(orlum_core::reason::APP_NOT_RUNNING),
            ..Log::default()
        }));
        let inbox = Arc::new(Inbox::default());
        let (tx, rx) = mpsc::channel();
        let crumbs_seen = Arc::new(Mutex::new(Vec::<String>::new()));
        let cs = Arc::clone(&crumbs_seen);
        let crumbs: Crumbs = Arc::new(move |l: &str| cs.lock().expect("lock").push(l.to_owned()));
        let l = Arc::clone(&log);
        let i = Arc::clone(&inbox);
        let t = std::thread::spawn(move || {
            bridge_loop("fake", move || Box::new(Fake(l)), i, tx, crumbs);
        });

        // A failed connect reports its reason as the state, with the hint.
        let r = recv_until(&rx, |r| matches!(r, Report::State { .. }));
        match r {
            Report::State { state, hint, .. } => {
                assert_eq!(state, BridgeState::AppNotRunning);
                assert_eq!(hint.as_deref(), Some("Start the app."));
            }
            Report::Result(_) => unreachable!(),
        }
        // The retry connects and offers the device.
        let r = recv_until(&rx, |r| {
            matches!(
                r,
                Report::State {
                    state: BridgeState::Ok,
                    ..
                }
            )
        });
        assert!(matches!(r, Report::State { ref devices, .. } if devices.len() == 1));

        // Newest wins: two frames before the thread wakes up give one write.
        {
            let mut st = inbox.lock();
            st.items
                .insert("kb".into(), Item::Frame(1, vec![Rgb::BLACK; 2]));
            st.items
                .insert("kb".into(), Item::Frame(2, vec![Rgb::BLACK; 3]));
        }
        inbox.cv.notify_all();
        let r = recv_until(&rx, |r| matches!(r, Report::Result(_)));
        assert!(matches!(r, Report::Result(ref res) if res.seq == 2 && res.ok));

        // An SDK error: failed result, then reconnect.
        log.lock().expect("lock").fail_write = true;
        inbox.push("kb".into(), Item::Frame(3, vec![Rgb::BLACK; 3]));
        let r = recv_until(&rx, |r| matches!(r, Report::Result(_)));
        assert!(matches!(r, Report::Result(ref res) if res.seq == 3 && !res.ok));
        let r = recv_until(&rx, |r| matches!(r, Report::State { .. }));
        assert!(matches!(
            r,
            Report::State {
                state: BridgeState::Error,
                ..
            }
        ));
        log.lock().expect("lock").fail_write = false;
        recv_until(&rx, |r| {
            matches!(
                r,
                Report::State {
                    state: BridgeState::Ok,
                    ..
                }
            )
        });
        inbox.push("kb".into(), Item::Frame(4, vec![Rgb::BLACK; 3]));
        recv_until(
            &rx,
            |r| matches!(r, Report::Result(res) if res.seq == 4 && res.ok),
        );

        // Stop releases the device and disconnects.
        inbox.stop();
        t.join().expect("join");
        let calls = log.lock().expect("lock").calls.clone();
        let tail: Vec<&str> = calls.iter().rev().take(2).map(String::as_str).collect();
        assert_eq!(tail, ["disconnect", "release kb"], "{calls:?}");
        assert!(calls.iter().any(|c| c == "write kb 3"));
        assert!(
            !calls.iter().any(|c| c == "write kb 2"),
            "the older frame was replaced"
        );
        assert!(calls.iter().any(|c| c == "flush"));
        // Every vendor call is wrapped in breadcrumbs.
        let crumbs = crumbs_seen.lock().expect("lock").clone();
        let enters = crumbs.iter().filter(|c| *c == "enter fake").count();
        let leaves = crumbs.iter().filter(|c| *c == "leave fake").count();
        assert_eq!(enters, leaves);
        assert_eq!(enters, calls.len());
    }

    #[test]
    fn host_attach_params_and_dispatch() {
        let entry = backend("loopback").expect("loopback");
        let crumbs: Crumbs = Arc::new(|_: &str| {});
        let dir = std::env::temp_dir().join(format!("orlum-worker-test-{}", fastrand_like()));
        std::fs::create_dir_all(&dir).expect("dir");
        let file = dir.join("frames.txt");
        let opts = BackendOptions {
            loopback_file: Some(file.clone()),
            ..BackendOptions::default()
        };
        let mut host = Host::start(&[(entry, opts)], &["icue".into()], &crumbs);
        let mut results = BTreeMap::new();
        let end = Instant::now() + Duration::from_secs(5);
        while !host.offered.contains_key("loopback") && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(10));
            host.drain(&mut results);
        }
        assert!(host.ready() && host.dirty);
        let p = host.attach_params();
        assert_eq!(p.bridges[0].name, "loopback");
        assert_eq!(p.bridges[0].state, BridgeState::Ok);
        assert_eq!(p.bridges[0].devices.len(), 2);
        // `--without icue` is not offered as a running bridge (it is only in `left_out` when
        // enabled); a frame for the strip reaches the loopback file.
        host.dispatch(
            vec![BridgeCommand {
                bridge: "loopback".into(),
                key: "strip".into(),
                seq: 1,
                kind: BridgeCommandKind::Frame,
                colors: Some("ff0000".repeat(8)),
            }],
            &mut results,
        );
        let end = Instant::now() + Duration::from_secs(5);
        while results.is_empty() && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(10));
            host.drain(&mut results);
        }
        assert!(results.values().all(|r| r.ok && r.seq == 1));
        host.stop();
        let text = std::fs::read_to_string(&file).expect("frames");
        assert!(
            text.contains(&format!("strip {}", "ff0000".repeat(8))),
            "{text}"
        );
        assert!(text.contains("strip release"), "released on stop: {text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn fastrand_like() -> u128 {
        SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos())
    }
}
