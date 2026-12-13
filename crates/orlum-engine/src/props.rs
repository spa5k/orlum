// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! `properties.get` / `properties.set`, `daemon`-persistence reapply, the primary-click guard
//! and the "zoneless devices are not lighting targets" rule (openspec change
//! add-device-capabilities, design D4-D8).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Instant;

use crossbeam_channel::Receiver;
use orlum_core::property::{REASON_OUT_OF_RANGE, REASON_UNKNOWN_PROPERTY, ids};
use orlum_core::{
    DeviceId, DeviceInfo, DeviceKind, DeviceStatus, Error, ErrorCode, ParamValue,
    PropertyPersistence, Result,
};
use orlum_proto::types::{
    ClientInfo, DeviceOutcome, DeviceProperties, LastChange, LastReading, MutationResult, Outcome,
    PropertiesGetParams, PropertiesGetResult, PropertiesSetParams,
};
use time::OffsetDateTime;

use crate::engine::{Engine, rfc3339};
use crate::events::lock;
use crate::handler::WAIT_BOUND;
use crate::select::{Target, resolve};
use crate::worker::{ReadReply, WorkerShared};

/// Validated `(id, value)` pairs for one device.
type Values = Vec<(String, ParamValue)>;

const PROP_LIST_HINT: &str = "Run `orlum prop list` to see each device's property ids.";

/// Leave devices without zones out of a lighting request: silently under a broad selector,
/// `unsupported` for an exact id (phase 2 device model). A device that never opened keeps its
/// placeholder description and is not treated as zoneless.
pub(crate) fn lighting_only(
    targets: BTreeMap<DeviceId, Target>,
    devices: &BTreeMap<DeviceId, Arc<WorkerShared>>,
) -> Result<BTreeMap<DeviceId, Target>> {
    let mut out = BTreeMap::new();
    let mut dropped = false;
    for (id, target) in targets {
        let Some(shared) = devices.get(&id) else {
            continue;
        };
        if is_zoneless(shared) {
            if target.explicit {
                return Err(
                    Error::unsupported(format!("device '{id}' has no lights")).with_hint(
                        "It is a sensor or settings device. Use `orlum prop` to read or change its properties.",
                    ),
                );
            }
            dropped = true;
            continue;
        }
        out.insert(id, target);
    }
    if out.is_empty() && dropped {
        return Err(Error::not_found("the selector matched no lighting device")
            .with_hint("Run `orlum devices` to list devices with lights."));
    }
    Ok(out)
}

pub(crate) fn is_zoneless(shared: &WorkerShared) -> bool {
    shared.opened_once.load(std::sync::atomic::Ordering::SeqCst) && shared.info().is_zoneless()
}

fn outcome(id: &DeviceId, outcome: Outcome) -> DeviceOutcome {
    DeviceOutcome {
        id: id.clone(),
        outcome,
        code: None,
        message: None,
    }
}

fn failed(id: &DeviceId, code: ErrorCode, message: impl Into<String>) -> DeviceOutcome {
    DeviceOutcome {
        id: id.clone(),
        outcome: Outcome::Failed,
        code: Some(code),
        message: Some(message.into()),
    }
}

fn unknown_property(device: &DeviceInfo, prop: &str) -> Error {
    let known: Vec<&str> = device.properties.iter().map(|p| p.id.as_str()).collect();
    let hint = if known.is_empty() {
        format!("Device '{}' has no properties. {PROP_LIST_HINT}", device.id)
    } else {
        format!("Its properties: {}.", known.join(", "))
    };
    Error::not_found(format!("device '{}' has no property '{prop}'", device.id))
        .with_reason(REASON_UNKNOWN_PROPERTY)
        .with_hint(hint)
}

/// Wait for a property read, bounded by `deadline`.
fn wait_read(rx: &Receiver<ReadReply>, deadline: Instant) -> Option<BTreeMap<String, ParamValue>> {
    match rx.recv_deadline(deadline) {
        Ok(Ok(values)) => Some(values),
        _ => None,
    }
}

impl Engine {
    /// `properties.get {selector?, ids?}` (design D5). Never changes a device setting.
    pub(crate) fn properties_get(&self, p: PropertiesGetParams) -> Result<PropertiesGetResult> {
        let selector = p.selector.unwrap_or_else(|| "all".to_owned());
        let devices = self.read_devices().clone();
        let targets = resolve(&selector, &devices)?;
        let wanted: Option<BTreeSet<String>> = p.ids.map(|v| v.into_iter().collect());

        if let Some(wanted) = &wanted {
            for prop in wanted {
                let known = targets.keys().any(|id| {
                    devices
                        .get(id)
                        .is_some_and(|d| d.info().property(prop).is_some())
                });
                if !known {
                    return Err(Error::not_found(format!(
                        "no device matching '{selector}' has property '{prop}'"
                    ))
                    .with_reason(REASON_UNKNOWN_PROPERTY)
                    .with_hint(PROP_LIST_HINT));
                }
            }
        }

        // Serve fresh cached values; queue one read per device for the rest.
        let mut pending = Vec::new();
        for id in targets.keys() {
            let Some(shared) = devices.get(id) else {
                continue;
            };
            let info = shared.info();
            let ids: Vec<String> = info
                .properties
                .iter()
                .map(|s| s.id.clone())
                .filter(|pid| wanted.as_ref().is_none_or(|w| w.contains(pid)))
                .collect();
            if ids.is_empty() {
                continue;
            }
            let (fresh, stale) = shared.cached(&ids);
            let rx = if stale.is_empty() {
                None
            } else {
                shared.send_read_properties(stale).ok()
            };
            pending.push((Arc::clone(shared), ids, fresh, rx));
        }

        let deadline = Instant::now() + WAIT_BOUND;
        let mut out = Vec::with_capacity(pending.len());
        for (shared, ids, mut values, rx) in pending {
            if let Some(rx) = rx
                && let Some(read) = wait_read(&rx, deadline)
            {
                values.extend(read);
            }
            let unavailable: Vec<String> = ids
                .iter()
                .filter(|pid| !values.contains_key(*pid))
                .cloned()
                .collect();
            let last = unavailable
                .iter()
                .filter_map(|pid| {
                    let (value, at) = shared.last_reading(pid)?;
                    Some((
                        pid.clone(),
                        LastReading {
                            value,
                            at: rfc3339(at),
                        },
                    ))
                })
                .collect();
            out.push(DeviceProperties {
                id: shared.id.clone(),
                values,
                unavailable,
                last,
            });
        }
        Ok(PropertiesGetResult { devices: out })
    }

    /// `properties.set {selector, values}` (design D6): validated against the descriptors,
    /// all-or-nothing per device, serialized with other device I/O on the worker.
    pub(crate) fn properties_set(
        &self,
        client: &ClientInfo,
        p: PropertiesSetParams,
    ) -> Result<MutationResult> {
        if p.values.is_empty() {
            return Err(
                Error::invalid_params("properties.set needs at least one value")
                    .with_hint("Pass values as {\"<property id>\": <value>}."),
            );
        }
        let guard = lock(&self.mutation);
        let devices = self.read_devices().clone();
        let targets = resolve(&p.selector, &devices)?;

        for prop in p.values.keys() {
            let known = targets.keys().any(|id| {
                devices
                    .get(id)
                    .is_some_and(|d| d.info().property(prop).is_some())
            });
            if !known {
                if let [(only, _)] = targets.iter().collect::<Vec<_>>().as_slice()
                    && let Some(d) = devices.get(*only)
                {
                    return Err(unknown_property(&d.info(), prop));
                }
                return Err(Error::not_found(format!(
                    "no device matching '{}' has property '{prop}'",
                    p.selector
                ))
                .with_reason(REASON_UNKNOWN_PROPERTY)
                .with_hint(PROP_LIST_HINT));
            }
        }

        let mut outcomes = Vec::new();
        let mut rejected: Option<Error> = None;
        let mut planned: Vec<(Arc<WorkerShared>, Values)> = Vec::new();
        for (id, target) in &targets {
            let Some(shared) = devices.get(id) else {
                continue;
            };
            let info = shared.info();
            if let Some(missing) = p.values.keys().find(|k| info.property(k).is_none()) {
                let e = unknown_property(&info, missing);
                if target.explicit {
                    return Err(e);
                }
                outcomes.push(DeviceOutcome {
                    id: id.clone(),
                    outcome: Outcome::Skipped,
                    code: Some(e.code()),
                    message: Some(e.message().to_owned()),
                });
                continue;
            }
            let checked = p
                .values
                .iter()
                .map(|(k, v)| {
                    let spec = info.property(k).expect("checked above");
                    spec.validate(v).map(|n| (k.clone(), n))
                })
                .collect::<Result<Vec<_>>>()
                .and_then(|vals| {
                    self.check_primary_click(shared, &info, &vals)?;
                    Ok(vals)
                });
            match checked {
                Ok(vals) => planned.push((Arc::clone(shared), vals)),
                Err(e) if target.explicit => return Err(e),
                Err(e) => {
                    outcomes.push(failed(id, e.code(), e.message()));
                    rejected.get_or_insert(e);
                }
            }
        }
        // Every device that has the properties rejected the values: report the rejection
        // itself, with its hint, instead of a list of failed outcomes.
        if planned.is_empty()
            && let Some(e) = rejected
        {
            return Err(e);
        }

        // Send, or record `daemon` values for a device that is not available.
        let mut waits = Vec::new();
        let mut recorded: Vec<(DeviceId, Values)> = Vec::new();
        for (shared, vals) in planned {
            let info = shared.info();
            let daemon_vals: Vec<(String, ParamValue)> = vals
                .iter()
                .filter(|(k, _)| {
                    info.property(k)
                        .is_some_and(|s| s.persistence == PropertyPersistence::Daemon)
                })
                .cloned()
                .collect();
            let ready = shared.status().status == DeviceStatus::Ok
                && shared.opened_once.load(std::sync::atomic::Ordering::SeqCst);
            if !ready {
                if daemon_vals.len() == vals.len() {
                    recorded.push((shared.id.clone(), daemon_vals));
                    outcomes.push(outcome(&shared.id, Outcome::Deferred));
                } else {
                    outcomes.push(
                        failed(
                            &shared.id,
                            ErrorCode::DeviceIo,
                            format!(
                                "device '{}' is not available; values stored on the device can only be set while it is connected",
                                shared.id
                            ),
                        ),
                    );
                }
                continue;
            }
            match shared.send_write_properties(vals, true) {
                Ok(Some(rx)) => waits.push((shared, rx, daemon_vals)),
                Ok(None) => {}
                Err(e) => outcomes.push(failed(&shared.id, e.code(), e.message())),
            }
        }

        let deadline = Instant::now() + WAIT_BOUND;
        for (shared, rx, daemon_vals) in waits {
            match rx.recv_deadline(deadline) {
                Ok(Ok(())) => {
                    recorded.push((shared.id.clone(), daemon_vals));
                    outcomes.push(outcome(&shared.id, Outcome::Applied));
                }
                Ok(Err(e)) => outcomes.push(failed(&shared.id, e.code(), e.message())),
                Err(_) => {
                    // Still queued; it is written when the worker gets to it.
                    recorded.push((shared.id.clone(), daemon_vals));
                    outcomes.push(outcome(&shared.id, Outcome::Deferred));
                }
            }
        }

        self.record_property_changes(client, &recorded, &outcomes);
        drop(guard);
        outcomes.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(MutationResult { devices: outcomes })
    }

    /// Store `daemon` values, attribute the change in `last_changes`, notify persistence.
    fn record_property_changes(
        &self,
        client: &ClientInfo,
        recorded: &[(DeviceId, Values)],
        outcomes: &[DeviceOutcome],
    ) {
        let attribution = client.attribution();
        let now = rfc3339(OffsetDateTime::now_utc());
        let mut persist = false;
        let snapshot = {
            let mut store = lock(&self.store);
            for (id, vals) in recorded {
                if !vals.is_empty() {
                    let entry = store.entries.entry(id.clone()).or_default();
                    for (k, v) in vals {
                        entry.properties.insert(k.clone(), v.clone());
                    }
                    persist = true;
                }
            }
            for o in outcomes {
                if matches!(o.outcome, Outcome::Applied | Outcome::Deferred) {
                    store.last_changes.insert(
                        o.id.clone(),
                        LastChange {
                            device_id: o.id.clone(),
                            client: attribution.clone(),
                            method: "properties.set".to_owned(),
                            at: now.clone(),
                        },
                    );
                }
            }
            (persist && self.persistence.is_some()).then(|| store.entries.clone())
        };
        let changed: Vec<String> = outcomes
            .iter()
            .filter(|o| matches!(o.outcome, Outcome::Applied | Outcome::Deferred))
            .map(|o| o.id.to_string())
            .collect();
        if !changed.is_empty() {
            tracing::info!(client = %attribution, method = "properties.set", devices = %changed.join(","), "properties changed");
        }
        if let (Some(p), Some(snapshot)) = (&self.persistence, snapshot) {
            p.changed(&snapshot);
        }
    }

    /// Design D8 rule 1: a write to `buttons.*` on a mouse may not leave no button mapped to
    /// `click`. Uses the cached map plus the write (reading missing values first).
    fn check_primary_click(
        &self,
        shared: &WorkerShared,
        info: &DeviceInfo,
        vals: &[(String, ParamValue)],
    ) -> Result<()> {
        if info.kind != DeviceKind::Mouse || !vals.iter().any(|(k, _)| ids::is_button_action(k)) {
            return Ok(());
        }
        let buttons: Vec<String> = info
            .properties
            .iter()
            .filter(|s| ids::is_button_action(&s.id))
            .map(|s| s.id.clone())
            .collect();
        let mut map: BTreeMap<String, Option<ParamValue>> = buttons
            .iter()
            .map(|b| (b.clone(), shared.cached_value(b)))
            .collect();
        let missing: Vec<String> = map
            .iter()
            .filter(|(_, v)| v.is_none())
            .map(|(k, _)| k.clone())
            .collect();
        if !missing.is_empty()
            && let Ok(rx) = shared.send_read_properties(missing)
            && let Some(read) = wait_read(&rx, Instant::now() + WAIT_BOUND)
        {
            for (k, v) in read {
                map.insert(k, Some(v));
            }
        }
        for (k, v) in vals {
            if map.contains_key(k) {
                map.insert(k.clone(), Some(v.clone()));
            }
        }
        // A button whose mapping is unknown might be `click`: only a proven loss is refused.
        let click = ParamValue::Enum("click".to_owned());
        let keeps_click = map.values().any(|v| v.as_ref().is_none_or(|v| *v == click));
        if keeps_click {
            Ok(())
        } else {
            Err(Error::invalid_params(format!(
                "this change would leave mouse '{}' without any button mapped to click",
                info.id
            ))
            .with_reason(REASON_OUT_OF_RANGE)
            .with_hint("Set another button to `click` first, then change this one."))
        }
    }

    /// Write stored `daemon`-persistence values back after the device opens or the machine
    /// resumes (design D6). Values that no longer match a descriptor are skipped.
    pub(crate) fn reapply_properties(&self, shared: &Arc<WorkerShared>) {
        let stored = lock(&self.store)
            .entries
            .get(&shared.id)
            .map(|e| e.properties.clone())
            .unwrap_or_default();
        if stored.is_empty() {
            return;
        }
        let info = shared.info();
        let vals: Vec<(String, ParamValue)> = stored
            .into_iter()
            .filter_map(|(k, v)| {
                let spec = info.property(&k)?;
                if spec.persistence != PropertyPersistence::Daemon {
                    return None;
                }
                spec.validate(&v).ok().map(|v| (k, v))
            })
            .collect();
        if vals.is_empty() {
            return;
        }
        tracing::info!(
            device_id = %shared.id,
            bus = shared.bus,
            driver = shared.driver,
            count = vals.len(),
            "reapplying stored properties"
        );
        if let Err(e) = shared.send_write_properties(vals, false) {
            tracing::warn!(device_id = %shared.id, bus = shared.bus, driver = shared.driver, error = %e, "could not queue stored properties");
        }
    }
}
