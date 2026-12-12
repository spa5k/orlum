// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! `RequestHandler` decorator adding `profiles.*` on top of [`Engine`].

use std::any::Any;
use std::collections::BTreeSet;
use std::sync::Arc;

use lightsmith_core::{DeviceId, Error, Result, Source};
use lightsmith_proto::session::{CallerPrivilege, RequestHandler};
use lightsmith_proto::types::{
    ClientInfo, DevicesListParams, EffectsListParams, Notification, ProfileAction,
    ProfilesDeleteParams, ProfilesDeleteResult, ProfilesListResult, ProfilesLoadParams,
    ProfilesSaveParams, ProfilesSetMetaParams, Request, Response, capabilities,
};

use crate::Engine;
use crate::hooks::DesiredSnapshot;
use crate::persist::profiles::{MetaPatch, ProfileStore, normalize_name};
use crate::persist::schema::validate_effect_against_infos;

/// Wraps [`Engine`] and handles `profiles.*`; every other method is delegated unchanged.
pub struct ProfilesHandler {
    engine: Arc<Engine>,
    store: ProfileStore,
}

impl ProfilesHandler {
    /// Wrap `engine` with `store` and advertise the `profiles` capability.
    pub fn new(engine: Arc<Engine>, store: ProfileStore) -> Arc<ProfilesHandler> {
        engine.add_capability(capabilities::PROFILES);
        engine.add_capability(capabilities::SCENE_META);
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
        let normalized = normalize_name(&p.name)?;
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

    /// `profiles.set_meta` (add-scenes design D3): change scene metadata only. The saved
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
        for cap in [capabilities::PROFILES, capabilities::SCENE_META] {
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
            | Request::ProfilesSetMeta(_) => self.handle(client, request),
            other => self.engine.handle_as(client, privilege, other),
        }
    }
}
