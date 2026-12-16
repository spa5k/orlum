// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! `RequestHandler` decorator adding `profiles.*` on top of [`Engine`].

use std::any::Any;
use std::collections::BTreeSet;
use std::sync::Arc;

use orlum_core::{DeviceId, EffectInfo, Error, Result, Source};
use orlum_proto::session::{CallerPrivilege, RequestHandler};
use orlum_proto::types::{
    ClientInfo, DevicesListParams, EffectsListParams, Notification, ProfileAction,
    ProfilesAddParams, ProfilesAddResult, ProfilesDeleteParams, ProfilesDeleteResult,
    ProfilesListResult, ProfilesLoadParams, ProfilesReadyMadeResult, ProfilesSaveParams,
    ProfilesSetMetaParams, ReadyMadeProfile, Request, Response, capabilities,
};

use crate::Engine;
use crate::hooks::DesiredSnapshot;
use crate::persist::profiles::{MetaPatch, ProfileStore, normalize_name};
use crate::persist::ready_made;
use crate::persist::schema::validate_effect_against_infos;

/// Gap between the `order` values of added profiles.
const ORDER_STEP: i32 = 10;

/// Wraps [`Engine`] and handles `profiles.*`; every other method is delegated unchanged.
pub struct ProfilesHandler {
    engine: Arc<Engine>,
    store: ProfileStore,
}

impl ProfilesHandler {
    /// Wrap `engine` with `store` and advertise the `profiles` capability.
    pub fn new(engine: Arc<Engine>, store: ProfileStore) -> Arc<Self> {
        engine.add_capability(capabilities::PROFILES);
        engine.add_capability(capabilities::SCENE_META);
        engine.add_capability(capabilities::READY_MADE_PROFILES);
        Arc::new(Self { engine, store })
    }

    /// Underlying device engine.
    pub fn engine(&self) -> &Arc<Engine> {
        &self.engine
    }

    /// Underlying profile store.
    pub fn store(&self) -> &ProfileStore {
        &self.store
    }

    fn handle_list(&self) -> Result<Response> {
        let profiles = self
            .store
            .list_with_previews(self.engine.effect_provider.as_deref())?;
        Ok(Response::ProfilesList(ProfilesListResult { profiles }))
    }

    fn handle_save(&self, client: &ClientInfo, p: ProfilesSaveParams) -> Result<Response> {
        let normalized = normalize_name(&p.name)?;
        let patch = MetaPatch {
            display_name: p.display_name.map(Some),
            icon: p.icon.map(Some),
            order: p.order.map(Some),
        }
        .validated()?;
        let selected_ids = match p.selector {
            Some(selector) => Some(self.resolve_selector(client, selector)?),
            None => None,
        };

        let all = self.engine.desired_snapshot();
        let mut snapshot = DesiredSnapshot::new();
        for (id, entry) in all {
            let Some(source) = &entry.source else {
                continue;
            };
            if matches!(source, Source::External) {
                continue;
            }
            if let Some(allowed) = &selected_ids
                && !allowed.contains(&id)
            {
                continue;
            }
            snapshot.insert(id, entry);
        }

        let result = self
            .store
            .save_with_meta(&normalized, &snapshot, p.overwrite, &patch)?;
        self.engine.publish(Notification::ProfileChanged {
            name: result.name.clone(),
            action: ProfileAction::Saved,
        });
        Ok(Response::ProfilesSave(result))
    }

    fn handle_load(&self, client: &ClientInfo, p: ProfilesLoadParams) -> Result<Response> {
        let normalized = self.store.resolve(&p.name)?;
        let mut entries = self.store.load(&normalized)?;

        let has_effects = entries
            .values()
            .any(|e| matches!(e.source, Some(Source::Effect { .. })));

        if has_effects
            && self
                .engine
                .capabilities()
                .iter()
                .any(|c| c == capabilities::EFFECTS)
        {
            let effects = match self
                .engine
                .handle(client, Request::EffectsList(EffectsListParams {}))?
            {
                Response::EffectsList(list) => list.effects,
                _ => {
                    return Err(Error::internal(
                        "unexpected response from engine effects.list",
                    ));
                }
            };

            for (device_id, entry) in &mut entries {
                if let Some(Source::Effect { effect_id, params }) = &mut entry.source {
                    *params = validate_effect_against_infos(
                        &normalized,
                        device_id,
                        effect_id,
                        params,
                        &effects,
                    )?;
                }
            }
        }

        let wait = p.wait == Some(true);
        let result = self
            .engine
            .apply_entries(client, "profiles.load", entries, wait)?;

        // Set after `apply_entries`, because `Engine::commit` clears `active_profile`.
        self.engine.set_active_profile(Some(normalized.clone()));
        self.engine.publish(Notification::ProfileChanged {
            name: normalized,
            action: ProfileAction::Loaded,
        });
        Ok(Response::Mutation(result))
    }

    fn handle_delete(&self, p: ProfilesDeleteParams) -> Result<Response> {
        let normalized = normalize_name(&p.name)?;
        self.store.delete(&normalized)?;
        if self.engine.active_profile().as_deref() == Some(normalized.as_str()) {
            self.engine.set_active_profile(None);
        }
        self.engine.publish(Notification::ProfileChanged {
            name: normalized,
            action: ProfileAction::Deleted,
        });
        Ok(Response::ProfilesDelete(ProfilesDeleteResult {}))
    }

    /// `profiles.set_meta` (add-scenes design D3): change profile metadata only. The saved
    /// sources and the active profile are left alone.
    fn handle_set_meta(&self, p: ProfilesSetMetaParams) -> Result<Response> {
        let normalized = normalize_name(&p.name)?;
        let patch = MetaPatch {
            display_name: p.display_name,
            icon: p.icon,
            order: p.order,
        }
        .validated()?;
        self.store.set_meta(&normalized, &patch)?;
        let summary = self
            .store
            .summary(&normalized, self.engine.effect_provider.as_deref())?;
        self.engine.publish(Notification::ProfileChanged {
            name: normalized,
            action: ProfileAction::Updated,
        });
        Ok(Response::ProfilesSetMeta(summary))
    }

    /// `profiles.add`: save ready-made profiles for every light Orlum knows, after the profiles
    /// there are. Nothing is applied. An unknown name fails before anything is written.
    fn handle_add(&self, p: &ProfilesAddParams) -> Result<ProfilesAddResult> {
        let ready = ready_made::all();
        let mut chosen = Vec::new();
        for name in &p.names {
            let wanted = name.trim();
            let Some(found) = ready.iter().find(|r| {
                r.name.eq_ignore_ascii_case(wanted) || r.display_name.eq_ignore_ascii_case(wanted)
            }) else {
                let names: Vec<&str> = ready.iter().map(|r| r.name.as_str()).collect();
                return Err(Error::not_found(format!(
                    "no ready-made profile is called '{wanted}'"
                ))
                .with_hint(format!("Ready-made profiles: {}.", names.join(", "))));
            };
            if !chosen.contains(&found) {
                chosen.push(found);
            }
        }
        if chosen.is_empty() {
            return Err(Error::invalid_params("'names' is empty")
                .with_hint("`profiles.ready_made` lists the names."));
        }

        let existing = self
            .store
            .list_with_previews(self.engine.effect_provider.as_deref())?;
        let mut order = existing.iter().filter_map(|s| s.order).max().unwrap_or(0);
        let effects = self
            .engine
            .effect_provider
            .as_ref()
            .map_or_default(|e| e.list());
        let mut result = ProfilesAddResult::default();
        for ready in chosen {
            let exists = existing.iter().any(|s| s.name == ready.name);
            if exists && !p.overwrite {
                result.skipped.push(ready.name.clone());
                continue;
            }
            let snapshot = self.ready_made_snapshot(ready, &effects)?;
            let place = if exists {
                None
            } else {
                order = order.saturating_add(ORDER_STEP);
                Some(Some(order))
            };
            let patch = MetaPatch {
                display_name: Some(Some(ready.display_name.clone())),
                icon: Some(Some(ready.icon.clone())),
                order: place,
            };
            self.store
                .save_with_meta(&ready.name, &snapshot, p.overwrite, &patch)?;
            self.engine.publish(Notification::ProfileChanged {
                name: ready.name.clone(),
                action: ProfileAction::Saved,
            });
            result.created.push(ready.name.clone());
        }
        Ok(result)
    }

    fn ready_made_snapshot(
        &self,
        ready: &ReadyMadeProfile,
        effects: &[EffectInfo],
    ) -> Result<DesiredSnapshot> {
        let mut snapshot = self
            .engine
            .entries_for_every_light(&ready.source, ready.brightness);
        if snapshot.is_empty() {
            return Err(
                Error::not_found("no lighting devices are connected").with_hint(
                    "Connect a device with lights (`orlum devices` lists them), then try again.",
                ),
            );
        }
        for (id, entry) in &mut snapshot {
            if let Some(Source::Effect { effect_id, params }) = &mut entry.source {
                *params =
                    validate_effect_against_infos(&ready.name, id, effect_id, params, effects)?;
            }
        }
        Ok(snapshot)
    }

    fn resolve_selector(
        &self,
        client: &ClientInfo,
        selector: String,
    ) -> Result<BTreeSet<DeviceId>> {
        let response = self.engine.handle(
            client,
            Request::DevicesList(DevicesListParams {
                selector: Some(selector),
                wait_scan: None,
            }),
        )?;
        match response {
            Response::DevicesList(list) => Ok(list.devices.into_iter().map(|d| d.id).collect()),
            _ => Err(Error::internal(
                "unexpected response from engine devices.list",
            )),
        }
    }
}

impl RequestHandler for ProfilesHandler {
    fn daemon_version(&self) -> String {
        self.engine.daemon_version()
    }

    fn capabilities(&self) -> Vec<String> {
        let mut caps = self.engine.capabilities();
        for cap in [
            capabilities::PROFILES,
            capabilities::SCENE_META,
            capabilities::READY_MADE_PROFILES,
        ] {
            if !caps.iter().any(|c| c == cap) {
                caps.push(cap.to_owned());
            }
        }
        caps
    }

    fn register_client(&self, client: &ClientInfo) -> Box<dyn Any + Send> {
        self.engine.register_client(client)
    }

    fn handle(&self, client: &ClientInfo, request: Request) -> Result<Response> {
        match request {
            Request::ProfilesList(_) => self.handle_list(),
            Request::ProfilesSave(p) => self.handle_save(client, p),
            Request::ProfilesLoad(p) => self.handle_load(client, p),
            Request::ProfilesDelete(p) => self.handle_delete(p),
            Request::ProfilesSetMeta(p) => self.handle_set_meta(p),
            Request::ProfilesReadyMade(_) => {
                Ok(Response::ProfilesReadyMade(ProfilesReadyMadeResult {
                    profiles: ready_made::all(),
                }))
            }
            Request::ProfilesAdd(p) => self.handle_add(&p).map(Response::ProfilesAdd),
            other => self.engine.handle(client, other),
        }
    }

    fn handle_as(
        &self,
        client: &ClientInfo,
        privilege: CallerPrivilege,
        request: Request,
    ) -> Result<Response> {
        match request {
            Request::ProfilesList(_)
            | Request::ProfilesSave(_)
            | Request::ProfilesLoad(_)
            | Request::ProfilesDelete(_)
            | Request::ProfilesSetMeta(_)
            | Request::ProfilesReadyMade(_)
            | Request::ProfilesAdd(_) => self.handle(client, request),
            other => self.engine.handle_as(client, privilege, other),
        }
    }
}
