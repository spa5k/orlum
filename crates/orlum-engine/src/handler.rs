// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! The shared request handler and the plan-then-commit mutation path (design D15).

use std::any::Any;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use orlum_core::{
    DeviceId, DeviceStatus, Error, ErrorCode, ModeSettings, ParamValue, Result, Rgb, Source,
    parse_color,
};
use orlum_proto::PROTOCOL_VERSION;
use orlum_proto::session::{CallerPrivilege, RequestHandler};
use orlum_proto::types::{
    ClientInfo, DeviceCounts, DeviceDetail, DeviceOutcome, DeviceState, DeviceSummary,
    DevicesGetResult, DevicesListResult, EffectsListResult, LastChange, MutationResult,
    Notification, OffParams, Outcome, Request, Response, SetColorParams, SetEffectParams,
    SetModeParams, StateGetResult, StatusResult,
};
use time::OffsetDateTime;

use crate::engine::{ClientGuard, Engine, WAIT_SCAN_BOUND, connected, rfc3339, status_key};
use crate::events::lock;
use crate::hooks::{DesiredEntry, DesiredSnapshot, EffectTarget};
use crate::select::{Target, resolve};
use crate::worker::{WaitResult, WorkerShared};

/// Bound for mutations with `wait: true`.
pub const WAIT_BOUND: Duration = Duration::from_secs(2);

const NO_EFFECTS_HINT: &str = "Effects are not available in this build.";

/// How a planned change reaches the worker.
enum Apply {
    Frame(Vec<Rgb>),
    Mode(usize, ModeSettings),
    Effect(String, BTreeMap<String, ParamValue>),
    /// Record only: the device has never opened, or the source is not written.
    Record,
}

struct Planned {
    shared: Arc<WorkerShared>,
    source: Option<Source>,
    brightness: Option<f32>,
    apply: Apply,
}

struct Pending {
    outcomes: Vec<DeviceOutcome>,
    waits: Vec<(usize, Arc<WorkerShared>, u64)>,
    queue_full: Option<Error>,
}

#[derive(Default)]
struct Plan {
    planned: Vec<Planned>,
    outcomes: Vec<DeviceOutcome>,
    /// Entries recorded for devices that are not connected (`absent`).
    absent: Vec<(DeviceId, DesiredEntry)>,
}

impl RequestHandler for Engine {
    fn daemon_version(&self) -> String {
        self.daemon_version.clone()
    }

    fn capabilities(&self) -> Vec<String> {
        self.capability_list()
    }

    fn register_client(&self, client: &ClientInfo) -> Box<dyn Any + Send> {
        let id = self.new_client_id();
        lock(&self.clients).insert(id, connected(client));
        Box::new(ClientGuard {
            engine: self.me.clone(),
            id,
            connection: client.connection,
        })
    }

    fn handle(&self, client: &ClientInfo, request: Request) -> Result<Response> {
        match request {
            Request::Status(_) => Ok(Response::Status(self.status())),
            Request::DevicesList(p) => {
                if p.wait_scan == Some(true) {
                    self.wait_scan(WAIT_SCAN_BOUND);
                }
                let devices = self.read_devices().clone();
                let ids: Vec<DeviceId> = match p.selector.as_deref() {
                    Some(sel) => resolve(sel, &devices)?.into_keys().collect(),
                    None => devices.keys().cloned().collect(),
                };
                let list = ids
                    .iter()
                    .filter_map(|id| devices.get(id))
                    .map(|d| d.summary())
                    .collect();
                Ok(Response::DevicesList(DevicesListResult { devices: list }))
            }
            Request::DevicesGet(p) => {
                let (info, status) = self.device(&p.id).ok_or_else(|| {
                    Error::not_found(format!("device '{}' not found", p.id))
                        .with_hint("Run `orlum devices` to list device ids.")
                })?;
                let mut device = DeviceDetail::from_info(&info, &status);
                if let Some(d) = self.read_devices().get(&p.id) {
                    d.describe_driver(&mut device.summary);
                }
                Ok(Response::DevicesGet(DevicesGetResult { device }))
            }
            Request::DevicesRescan(_) => Ok(Response::DevicesRescan(self.rescan())),
            Request::DevicesResizeZone(_)
            | Request::DriversSet(_)
            | Request::PacksTry(_)
            | Request::PacksKeep(_)
            | Request::PacksRemove(_) => {
                self.handle_as(client, CallerPrivilege::UNPRIVILEGED, request)
            }
            Request::StateGet(p) => {
                let devices = self.read_devices().clone();
                let ids: Vec<DeviceId> = match p.selector.as_deref() {
                    Some(sel) => resolve(sel, &devices)?.into_keys().collect(),
                    None => devices.keys().cloned().collect(),
                };
                let store = lock(&self.store);
                let list = ids
                    .iter()
                    .filter_map(|id| devices.get(id))
                    .map(|d| {
                        let entry = store.entries.get(&d.id).cloned().unwrap_or_default();
                        DeviceState {
                            id: d.id.clone(),
                            source: entry.source,
                            brightness: entry.brightness,
                            status: d.status().status,
                        }
                    })
                    .collect();
                Ok(Response::StateGet(StateGetResult {
                    devices: list,
                    active_profile: store.active_profile.clone(),
                }))
            }
            Request::StateSetColor(p) => self.set_color(client, p).map(Response::Mutation),
            Request::StateSetMode(p) => self.set_mode(client, p).map(Response::Mutation),
            Request::StateSetEffect(p) => self.set_effect(client, p).map(Response::Mutation),
            Request::StateOff(p) => self.off(client, p).map(Response::Mutation),
            Request::EffectsList(_) => Ok(Response::EffectsList(EffectsListResult {
                effects: self.effect_provider.as_ref().map_or_default(|p| p.list()),
            })),
            Request::ProfilesList(_)
            | Request::ProfilesLoad(_)
            | Request::ProfilesSave(_)
            | Request::ProfilesDelete(_)
            | Request::ProfilesSetMeta(_)
            | Request::ProfilesReadyMade(_)
            | Request::ProfilesAdd(_) => Err(Error::unsupported(
                "profiles are not available in this build",
            )
            .with_hint("Profiles arrive in a later Orlum version.")),
            Request::DiagnosticsConflicts(_) => Ok(Response::Conflicts(self.conflicts())),
            Request::PropertiesGet(p) => self.properties_get(p).map(Response::PropertiesGet),
            Request::PropertiesSet(p) => self.properties_set(client, p).map(Response::Mutation),
            Request::HueDiscover(p) => self.hue_discover(p).map(Response::HueBridges),
            Request::HuePair(p) => self.hue_pair(client, p).map(Response::HuePair),
            Request::HueList(_) => self.hue_list().map(Response::HueBridges),
            Request::HueForget(p) => self
                .hue_forget(client, &p.bridge_id)
                .map(Response::HueForget),
            Request::BridgeConfig(p) => self.bridge_config(&p).map(Response::BridgeConfig),
            Request::BridgeAttach(p) => self.bridge_attach(client, &p).map(Response::BridgeAttach),
            Request::BridgePoll(p) => self.bridge_poll(client, &p).map(Response::BridgePoll),
            Request::BridgeStatus(_) => self
                .bridge_status(client, CallerPrivilege::UNPRIVILEGED)
                .map(Response::BridgeStatus),
            Request::DriversList(_) => Ok(Response::DriversList(self.drivers_list())),
            Request::PacksList(_) => Ok(Response::PacksList(self.packs_list())),
            Request::Hello(_) | Request::EventsSubscribe(_) => Err(Error::internal(format!(
                "'{}' is handled by the session layer",
                request.method()
            ))),
        }
    }

    fn handle_as(
        &self,
        client: &ClientInfo,
        privilege: CallerPrivilege,
        request: Request,
    ) -> Result<Response> {
        match request {
            Request::DevicesResizeZone(p) => self
                .resize_zone(client, privilege, p)
                .map(Response::DevicesResizeZone),
            Request::BridgeStatus(_) => self
                .bridge_status(client, privilege)
                .map(Response::BridgeStatus),
            Request::DriversSet(p) => self
                .drivers_set(client, privilege, &p)
                .map(Response::DriversSet),
            Request::PacksTry(p) => self
                .packs_try(client, privilege, &p.content)
                .map(Response::Pack),
            Request::PacksKeep(p) => self
                .packs_keep(client, privilege, &p.id)
                .map(Response::Pack),
            Request::PacksRemove(p) => self
                .packs_remove(client, privilege, &p.id)
                .map(Response::PacksRemove),
            other => self.handle(client, other),
        }
    }
}

fn check_brightness(b: Option<f32>) -> Result<()> {
    match b {
        Some(v) if !(0.0..=1.0).contains(&v) || !v.is_finite() => Err(Error::invalid_params(
            format!("brightness {v} is out of range; expected 0.0–1.0"),
        )
        .with_hint("brightness must be between 0.0 and 1.0.")),
        _ => Ok(()),
    }
}

fn mode_names(shared: &WorkerShared) -> String {
    shared
        .info()
        .modes
        .iter()
        .map(|m| m.name.clone())
        .collect::<Vec<_>>()
        .join(", ")
}

fn unsupported_direct(shared: &WorkerShared) -> Error {
    Error::unsupported(format!(
        "device '{}' does not support direct colors",
        shared.id
    ))
    .with_hint("Use `orlum mode` to pick one of its hardware modes.")
}

impl Engine {
    /// `daemon.status` result.
    pub fn status(&self) -> StatusResult {
        let devices = self.device_list();
        let mut by_status = BTreeMap::new();
        for d in &devices {
            *by_status
                .entry(status_key(d.status().status))
                .or_insert(0u32) += 1;
        }
        let store = lock(&self.store);
        StatusResult {
            daemon_version: self.daemon_version.clone(),
            protocol: PROTOCOL_VERSION,
            pid: std::process::id(),
            mode: self.mode.as_str().to_owned(),
            started_at: rfc3339(self.started_at),
            uptime_s: self.started.elapsed().as_secs(),
            instance: self.instance.clone(),
            data_dir: self.paths.root().display().to_string(),
            log_dir: self.paths.logs_dir().display().to_string(),
            scan: if self.scan_running() {
                "running"
            } else {
                "complete"
            }
            .to_owned(),
            devices: DeviceCounts {
                total: u32::try_from(devices.len()).unwrap_or(u32::MAX),
                by_status,
            },
            clients: lock(&self.clients).values().cloned().collect(),
            last_changes: store.last_changes.values().cloned().collect(),
            warnings: self.warnings(),
        }
    }

    fn set_color(&self, client: &ClientInfo, p: SetColorParams) -> Result<MutationResult> {
        check_brightness(p.brightness)?;
        let color = parse_color(&p.color)?;
        let guard = lock(&self.mutation);
        let devices = self.read_devices().clone();
        let targets = crate::props::lighting_only(resolve(&p.selector, &devices)?, &devices)?;
        let current = self.desired_snapshot();
        let plan = plan_targets(&targets, &devices, |shared, target| {
            if !shared.opened_once.load(std::sync::atomic::Ordering::SeqCst) {
                return Ok((
                    Some(Source::Static {
                        colors: vec![color],
                    }),
                    Apply::Record,
                ));
            }
            let info = shared.info();
            if !info.caps.direct {
                return Err(unsupported_direct(shared));
            }
            let n = info.led_count();
            let colors = match &target.zones {
                None => vec![color; n],
                Some(zones) => {
                    let mut base = match current.get(&shared.id).and_then(|e| e.source.as_ref()) {
                        Some(Source::Static { colors }) if colors.len() == 1 => vec![colors[0]; n],
                        Some(Source::Static { colors }) => {
                            let mut c = colors.clone();
                            c.resize(n, Rgb::BLACK);
                            c
                        }
                        _ => vec![Rgb::BLACK; n],
                    };
                    for z in zones {
                        let range = info.zone_range(z)?;
                        base[range].fill(color);
                    }
                    for &i in &target.leds {
                        if let Some(c) = base.get_mut(i) {
                            *c = color;
                        }
                    }
                    base
                }
            };
            Ok((
                Some(Source::Static {
                    colors: colors.clone(),
                }),
                Apply::Frame(colors),
            ))
        })?;
        let pending = self.commit(
            client,
            "state.set_color",
            plan,
            p.brightness,
            p.wait == Some(true),
        )?;
        drop(guard);
        self.finish(pending)
    }

    fn set_mode(&self, client: &ClientInfo, p: SetModeParams) -> Result<MutationResult> {
        check_brightness(p.brightness)?;
        let settings = p.params.clone().unwrap_or_default();
        let guard = lock(&self.mutation);
        let devices = self.read_devices().clone();
        let targets = crate::props::lighting_only(resolve(&p.selector, &devices)?, &devices)?;
        if targets.values().any(Target::has_zones) {
            return Err(Error::invalid_params(
                "hardware modes apply to whole devices; zone and light selectors are not allowed",
            )
            .with_hint("Target the device id instead of a zone."));
        }
        let plan = plan_targets(&targets, &devices, |shared, _| {
            if !shared.opened_once.load(std::sync::atomic::Ordering::SeqCst) {
                let source = Source::HardwareMode {
                    mode_name: p.mode_name.clone(),
                    params: settings.clone(),
                };
                return Ok((Some(source), Apply::Record));
            }
            let info = shared.info();
            let (index, mode) = info
                .mode_by_name_ignore_case(&p.mode_name)
                .map_err(|e| e.with_hint(format!("Available modes: {}.", mode_names(shared))))?;
            mode.params.validate(&settings).map_err(|e| {
                let msg = format!(
                    "device '{}', mode '{}': {}",
                    shared.id,
                    mode.name,
                    e.message()
                );
                let mut err = Error::invalid_params(msg);
                if let Some(h) = e.hint() {
                    err = err.with_hint(h.to_owned());
                }
                err
            })?;
            Ok((
                Some(Source::HardwareMode {
                    mode_name: mode.name.clone(),
                    params: settings.clone(),
                }),
                Apply::Mode(index, settings.clone()),
            ))
        })?;
        let pending = self.commit(
            client,
            "state.set_mode",
            plan,
            p.brightness,
            p.wait == Some(true),
        )?;
        drop(guard);
        self.finish(pending)
    }

    fn off(&self, client: &ClientInfo, p: OffParams) -> Result<MutationResult> {
        let guard = lock(&self.mutation);
        let devices = self.read_devices().clone();
        let targets = crate::props::lighting_only(resolve(&p.selector, &devices)?, &devices)?;
        if targets.values().any(Target::has_zones) {
            return Err(Error::invalid_params(
                "off applies to whole devices; zone and light selectors are not allowed",
            )
            .with_hint("Use `orlum color zone:<id>/<zone> off` to blank one zone."));
        }
        let plan = plan_targets(&targets, &devices, |shared, _| {
            if !shared.opened_once.load(std::sync::atomic::Ordering::SeqCst) {
                return Ok((Some(Source::Off), Apply::Record));
            }
            let info = shared.info();
            if info.caps.direct {
                return Ok((
                    Some(Source::Off),
                    Apply::Frame(vec![Rgb::BLACK; info.led_count()]),
                ));
            }
            match info.mode_by_name_ignore_case("Off") {
                Ok((i, _)) => Ok((Some(Source::Off), Apply::Mode(i, ModeSettings::default()))),
                Err(_) => Err(Error::unsupported(format!(
                    "device '{}' cannot be turned off: no direct mode and no \"Off\" mode",
                    shared.id
                ))),
            }
        })?;
        let pending = self.commit(client, "state.off", plan, None, p.wait == Some(true))?;
        drop(guard);
        self.finish(pending)
    }

    fn set_effect(&self, client: &ClientInfo, p: SetEffectParams) -> Result<MutationResult> {
        let Some(provider) = self.effect_provider.clone() else {
            return Err(
                Error::unsupported("effects are not available in this build")
                    .with_hint(NO_EFFECTS_HINT),
            );
        };
        check_brightness(p.brightness)?;
        let raw = p.params.clone().unwrap_or_default();
        let params = provider.validate(&p.effect_id, &raw)?;
        let guard = lock(&self.mutation);
        let devices = self.read_devices().clone();
        let targets = crate::props::lighting_only(resolve(&p.selector, &devices)?, &devices)?;
        if targets.values().any(Target::has_zones) {
            return Err(Error::unsupported(
                "effects apply to whole devices; zone and light selectors are not supported",
            )
            .with_hint("Target the device id instead of a zone."));
        }
        let plan = plan_targets(&targets, &devices, |shared, _| {
            let source = Source::Effect {
                effect_id: p.effect_id.clone(),
                params: params.clone(),
            };
            if !shared.opened_once.load(std::sync::atomic::Ordering::SeqCst) {
                return Ok((Some(source), Apply::Record));
            }
            if !shared.info().caps.direct {
                return Err(unsupported_direct(shared));
            }
            Ok((
                Some(source),
                Apply::Effect(p.effect_id.clone(), params.clone()),
            ))
        })?;
        let pending = self.commit(
            client,
            "state.set_effect",
            plan,
            p.brightness,
            p.wait == Some(true),
        )?;
        drop(guard);
        self.finish(pending)
    }

    /// Apply a whole set of desired entries (mvp-04 `profiles.load`). Devices that are not
    /// connected get their entry recorded and the outcome `absent`; devices that cannot take
    /// their entry are `skipped`.
    pub fn apply_entries(
        &self,
        client: &ClientInfo,
        method: &str,
        entries: DesiredSnapshot,
        wait: bool,
    ) -> Result<MutationResult> {
        for e in entries.values() {
            check_brightness(Some(e.brightness))?;
        }
        let guard = lock(&self.mutation);
        let devices = self.read_devices().clone();
        let mut plan = Plan::default();
        for (id, mut entry) in entries {
            if let Some(shared) = devices.get(&id)
                && shared.opened_once.load(std::sync::atomic::Ordering::SeqCst)
            {
                crate::resize::refit_entry_colors(&mut entry.source, shared.info().led_count());
            }
            if devices
                .get(&id)
                .is_some_and(|d| crate::props::is_zoneless(d))
            {
                // Devices without zones are not lighting targets (device-model D4).
                continue;
            }
            let Some(shared) = devices.get(&id) else {
                plan.outcomes.push(DeviceOutcome {
                    id: id.clone(),
                    outcome: Outcome::Absent,
                    code: None,
                    message: None,
                });
                plan.absent.push((id, entry));
                continue;
            };
            match self.plan_entry(shared, &entry) {
                Ok(apply) => plan.planned.push(Planned {
                    shared: Arc::clone(shared),
                    source: entry.source.clone(),
                    brightness: Some(entry.brightness),
                    apply,
                }),
                Err(e) => plan.outcomes.push(skipped(&id, &e)),
            }
        }
        let pending = self.commit(client, method, plan, None, wait)?;
        drop(guard);
        self.finish(pending)
    }

    /// `source` for every light Orlum knows that can show it, connected or not, without
    /// applying anything (`profiles.add`).
    pub(crate) fn entries_for_every_light(
        &self,
        source: &Source,
        brightness: f32,
    ) -> DesiredSnapshot {
        let entry = DesiredEntry {
            source: Some(source.clone()),
            brightness,
            ..DesiredEntry::default()
        };
        let devices = self.read_devices();
        let mut out: DesiredSnapshot = self
            .desired_snapshot()
            .into_iter()
            .filter(|(id, e)| {
                !devices.contains_key(id) && !matches!(e.source, None | Some(Source::External))
            })
            .map(|(id, _)| (id, entry.clone()))
            .collect();
        for (id, shared) in devices.iter() {
            if !crate::props::is_zoneless(shared) && self.plan_entry(shared, &entry).is_ok() {
                out.insert(id.clone(), entry.clone());
            }
        }
        out
    }

    fn plan_entry(&self, shared: &Arc<WorkerShared>, entry: &DesiredEntry) -> Result<Apply> {
        if !shared.opened_once.load(std::sync::atomic::Ordering::SeqCst) {
            return Ok(Apply::Record);
        }
        let info = shared.info();
        match &entry.source {
            None | Some(Source::External) => Ok(Apply::Record),
            Some(Source::Static { colors }) => {
                entry
                    .source
                    .as_ref()
                    .map(|s| s.validate(&info))
                    .transpose()?;
                if !info.caps.direct {
                    return Err(unsupported_direct(shared));
                }
                Ok(Apply::Frame(colors.clone()))
            }
            Some(Source::Off) => {
                if info.caps.direct {
                    Ok(Apply::Frame(vec![Rgb::BLACK; info.led_count()]))
                } else {
                    let (i, _) = info.mode_by_name_ignore_case("Off").map_err(|_| {
                        Error::unsupported(format!("device '{}' cannot be turned off", shared.id))
                    })?;
                    Ok(Apply::Mode(i, ModeSettings::default()))
                }
            }
            Some(Source::HardwareMode { mode_name, params }) => {
                let (i, m) = info.mode_by_name_ignore_case(mode_name)?;
                m.params.validate(params)?;
                Ok(Apply::Mode(i, params.clone()))
            }
            Some(Source::Effect { effect_id, params }) => {
                if self.effect_provider.is_none() {
                    return Err(
                        Error::unsupported("effects are not available in this build")
                            .with_hint(NO_EFFECTS_HINT),
                    );
                }
                if !info.caps.direct {
                    return Err(unsupported_direct(shared));
                }
                Ok(Apply::Effect(effect_id.clone(), params.clone()))
            }
        }
    }

    /// Commit a validated plan: update the store, stop effects, push to workers, emit
    /// events, attribute, notify persistence, then optionally wait for the writes.
    fn commit(
        &self,
        client: &ClientInfo,
        method: &str,
        plan: Plan,
        brightness: Option<f32>,
        wait: bool,
    ) -> Result<Pending> {
        let Plan {
            planned,
            mut outcomes,
            absent,
        } = plan;
        let attribution = client.attribution();
        let now = rfc3339(OffsetDateTime::now_utc());

        // 1. Store, attribution, effect bookkeeping.
        let (stop, snapshot, final_entries) = {
            let mut store = lock(&self.store);
            store.active_profile = None;
            let mut stop = Vec::new();
            let mut final_entries = Vec::with_capacity(planned.len());
            for p in &planned {
                let id = p.shared.id.clone();
                let entry = store.entries.entry(id.clone()).or_default();
                entry.source.clone_from(&p.source);
                if let Some(b) = p.brightness.or(brightness) {
                    entry.brightness = b;
                }
                final_entries.push(entry.clone());
                if store.effects.remove(&id) {
                    stop.push(id.clone());
                }
                store.last_changes.insert(
                    id.clone(),
                    LastChange {
                        device_id: id,
                        client: attribution.clone(),
                        method: method.to_owned(),
                        at: now.clone(),
                    },
                );
            }
            for (id, mut entry) in absent {
                // Stored `daemon` property values are not part of a lighting entry.
                if let Some(old) = store.entries.get(&id)
                    && entry.properties.is_empty()
                {
                    entry.properties = old.properties.clone();
                }
                store.entries.insert(id, entry);
            }
            let snapshot = self.persistence.as_ref().map(|_| store.entries.clone());
            (stop, snapshot, final_entries)
        };

        // 2. Leaving an effect stops it before anything else is written.
        if !stop.is_empty()
            && let Some(p) = &self.effect_provider
        {
            p.stop(&stop);
        }

        // 3. Push to workers.
        let mut waits: Vec<(usize, Arc<WorkerShared>, u64)> = Vec::new();
        let mut effects: Vec<(String, BTreeMap<String, ParamValue>, Vec<EffectTarget>)> =
            Vec::new();
        let mut queue_full: Option<Error> = None;
        for (p, entry) in planned.iter().zip(&final_entries) {
            let shared = &p.shared;
            let epoch = shared.bump_epoch();
            shared.set_brightness(entry.brightness);
            let status = shared.status();
            let ready = status.status == DeviceStatus::Ok
                && shared.opened_once.load(std::sync::atomic::Ordering::SeqCst);
            let idx = outcomes.len();
            let mut outcome = outcome(
                &shared.id,
                if ready {
                    Outcome::Applied
                } else {
                    Outcome::Deferred
                },
            );
            match &p.apply {
                Apply::Record => {
                    if ready {
                        outcome.outcome = Outcome::Applied;
                    }
                }
                Apply::Frame(colors) => {
                    let seq = shared.submit_static(colors.clone());
                    if ready {
                        waits.push((idx, Arc::clone(shared), seq));
                    }
                }
                Apply::Mode(index, settings) => match shared.send_mode(*index, settings.clone()) {
                    Ok(seq) => {
                        if ready {
                            waits.push((idx, Arc::clone(shared), seq));
                        }
                    }
                    Err(e) => {
                        outcome = failed(&shared.id, &e);
                        if e.reason() == Some(orlum_core::reason::QUEUE_FULL) {
                            queue_full = Some(e);
                        }
                    }
                },
                Apply::Effect(effect_id, params) => {
                    let target = EffectTarget {
                        info: shared.info(),
                        sink: shared.sink(epoch),
                    };
                    match effects
                        .iter_mut()
                        .find(|(e, pr, _)| e == effect_id && pr == params)
                    {
                        Some((_, _, targets)) => targets.push(target),
                        None => effects.push((effect_id.clone(), params.clone(), vec![target])),
                    }
                }
            }
            if status.status == DeviceStatus::AccessDenied {
                outcome =
                    DeviceOutcome {
                        id: shared.id.clone(),
                        outcome: Outcome::Failed,
                        code: Some(ErrorCode::PermissionDenied),
                        message: Some(status.hint.unwrap_or_else(|| {
                            format!("access to device '{}' was denied", shared.id)
                        })),
                    };
            }
            outcomes.push(outcome);
        }

        // 4. Start effects.
        let mut effect_error = None;
        if let Some(provider) = &self.effect_provider {
            for (effect_id, params, targets) in effects {
                let ids: Vec<DeviceId> =
                    targets.iter().map(|t| t.sink.device_id().clone()).collect();
                match provider.start(&effect_id, &params, targets) {
                    Ok(()) => lock(&self.store).effects.extend(ids),
                    Err(e) => {
                        tracing::warn!(effect_id, error = %e, "effect start failed");
                        effect_error.get_or_insert(e);
                    }
                }
            }
        }

        // 5. Events and attribution log.
        for (p, entry) in planned.iter().zip(&final_entries) {
            self.events.publish(Notification::StateChanged {
                id: p.shared.id.clone(),
                source: entry.source.clone(),
                brightness: entry.brightness,
            });
        }
        if !planned.is_empty() {
            let ids: Vec<String> = planned.iter().map(|p| p.shared.id.to_string()).collect();
            tracing::info!(client = %attribution, method, devices = %ids.join(","), "desired state changed");
        }

        // 6. Persistence.
        if let (Some(p), Some(snapshot)) = (&self.persistence, snapshot) {
            p.changed(&snapshot);
        }

        if let Some(e) = effect_error {
            return Err(e);
        }
        if !wait {
            waits.clear();
        }
        Ok(Pending {
            outcomes,
            waits,
            queue_full,
        })
    }

    /// Wait (bounded) for the writes of a committed plan and build the result.
    fn finish(&self, pending: Pending) -> Result<MutationResult> {
        let Pending {
            mut outcomes,
            waits,
            queue_full,
        } = pending;
        if !waits.is_empty() {
            let deadline = Instant::now() + WAIT_BOUND;
            for (idx, shared, seq) in waits {
                outcomes[idx] = match shared.wait_for(seq, deadline) {
                    WaitResult::Applied => outcome(&shared.id, Outcome::Applied),
                    WaitResult::Timeout => outcome(&shared.id, Outcome::Deferred),
                    WaitResult::Failed(msg) => DeviceOutcome {
                        id: shared.id.clone(),
                        outcome: Outcome::Failed,
                        code: Some(ErrorCode::DeviceIo),
                        message: Some(msg),
                    },
                };
            }
        }

        if let Some(e) = queue_full
            && !outcomes
                .iter()
                .any(|o| matches!(o.outcome, Outcome::Applied | Outcome::Deferred))
        {
            return Err(e);
        }

        outcomes.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(MutationResult { devices: outcomes })
    }
}

fn outcome(id: &DeviceId, outcome: Outcome) -> DeviceOutcome {
    DeviceOutcome {
        id: id.clone(),
        outcome,
        code: None,
        message: None,
    }
}

fn failed(id: &DeviceId, e: &Error) -> DeviceOutcome {
    DeviceOutcome {
        id: id.clone(),
        outcome: Outcome::Failed,
        code: Some(e.code()),
        message: Some(e.message().to_owned()),
    }
}

fn skipped(id: &DeviceId, e: &Error) -> DeviceOutcome {
    DeviceOutcome {
        id: id.clone(),
        outcome: Outcome::Skipped,
        code: Some(e.code()),
        message: Some(e.message().to_owned()),
    }
}

/// Evaluate every target. A rejected explicit target fails the whole request; rejected
/// broad targets are skipped; if nothing is left, the first rejection fails the request.
fn plan_targets(
    targets: &BTreeMap<DeviceId, Target>,
    devices: &BTreeMap<DeviceId, Arc<WorkerShared>>,
    eval: impl Fn(&Arc<WorkerShared>, &Target) -> Result<(Option<Source>, Apply)>,
) -> Result<Plan> {
    let mut plan = Plan::default();
    let mut first_err = None;
    for (id, target) in targets {
        let Some(shared) = devices.get(id) else {
            continue;
        };
        match eval(shared, target) {
            Ok((source, apply)) => plan.planned.push(Planned {
                shared: Arc::clone(shared),
                source,
                brightness: None,
                apply,
            }),
            Err(e) if target.explicit => return Err(e),
            Err(e) => {
                plan.outcomes.push(skipped(id, &e));
                first_err.get_or_insert(e);
            }
        }
    }
    if plan.planned.is_empty()
        && let Some(e) = first_err
    {
        return Err(e);
    }
    Ok(plan)
}

/// Summary of a device for callers outside the request path.
pub fn summary_of(engine: &Engine, id: &DeviceId) -> Option<DeviceSummary> {
    engine.read_devices().get(id).map(|d| d.summary())
}
