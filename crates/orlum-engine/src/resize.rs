// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! `devices.resize_zone` (openspec change add-zone-resize-cli, design D1, D3, D5).

use std::sync::Arc;

use orlum_core::{DeviceInfo, Error, Result, Source};
use orlum_proto::session::CallerPrivilege;
use orlum_proto::types::{
    ClientInfo, Notification, ResizeZoneParams, ResizeZoneResult, Warning, ZoneCountSource,
};

use crate::engine::Engine;
use crate::events::lock;
use crate::handler::WAIT_BOUND;
use crate::hooks::EffectTarget;
use crate::worker::WorkerShared;
use crate::zones::{self, CountOrigin};

impl Engine {
    /// Handle `devices.resize_zone`: check privilege, validate, write `config.toml`, then
    /// resize the live device through its ordered command queue and refit its desired state.
    pub(crate) fn resize_zone(
        &self,
        client: &ClientInfo,
        privilege: CallerPrivilege,
        p: ResizeZoneParams,
    ) -> Result<ResizeZoneResult> {
        if !zones::resize_allowed(self.mode, privilege) {
            return Err(Error::permission_denied(
                "changing a zone's LED count needs an elevated Administrators terminal while Orlum runs as a service",
            )
            .with_reason(orlum_core::reason::NOT_ELEVATED)
            .with_hint("Run this from an elevated terminal (Run as administrator)."));
        }

        let _guard = lock(&self.mutation);
        let shared = self.read_devices().get(&p.id).cloned().ok_or_else(|| {
            Error::not_found(format!("device '{}' not found", p.id))
                .with_hint("Run `orlum devices` to list device ids.")
        })?;
        let info = shared.info();
        let wanted = p.zone.trim();
        let zone = info
            .zones
            .iter()
            .find(|z| z.name().eq_ignore_ascii_case(wanted))
            .ok_or_else(|| {
                let names: Vec<&str> = info.zones.iter().map(orlum_core::Zone::name).collect();
                Error::not_found(format!("zone '{wanted}' not found on device '{}'", p.id))
                    .with_hint(if names.is_empty() {
                        "The device has not reported its zones yet; try again when it is online."
                            .to_owned()
                    } else {
                        format!("Zones: {}.", names.join(", "))
                    })
            })?;
        let name = zone.name().to_owned();
        let Some(range) = zone.resizable() else {
            return Err(Error::unsupported(format!(
                "zone '{name}' of device '{}' has a fixed number of LEDs",
                p.id
            ))
            .with_hint("Only addressable (ARGB) headers and strips can be resized."));
        };
        let previous = zone.len();

        let (target, source, persisted) = match p.led_count {
            Some(n) => {
                let n = usize::try_from(n).unwrap_or(usize::MAX);
                if !range.contains(&n) {
                    return Err(Error::invalid_params(format!(
                        "LED count {n} is outside the range of zone '{name}' ({}..={})",
                        range.start(),
                        range.end()
                    ))
                    .with_reason(orlum_core::reason::OUT_OF_RANGE)
                    .with_hint(format!(
                        "Zone '{name}' takes {} to {} LEDs.",
                        range.start(),
                        range.end()
                    )));
                }
                (n, ZoneCountSource::Config, Some(n))
            }
            None => {
                let legacy =
                    zones::legacy(&self.config().hid.msi_mysticlight, shared.driver, &name);
                let resolved = zones::resolve(zone, None, legacy)
                    .ok_or_else(|| Error::internal(format!("zone '{name}' is not resizable")))?;
                let source = if resolved.origin == CountOrigin::Legacy {
                    ZoneCountSource::Config
                } else {
                    ZoneCountSource::Default
                };
                (resolved.count, source, None)
            }
        };

        // 1. Persist first: if config.toml cannot be written, nothing is applied.
        let path = self.paths.config_file();
        zones::write_zone_count(&path, &p.id, &name, persisted)?;
        zones::set_in_memory(
            &mut self
                .zone_config
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
            &p.id,
            &name,
            persisted,
        );
        // The saved value is in range now; drop a stale "clamped" warning for this zone.
        self.retain_warnings(|w| {
            !(w.code == "config_invalid" && zones::is_clamp_warning(&w.message, &p.id, &name))
        });
        tracing::info!(
            client = %client.attribution(),
            method = "devices.resize_zone",
            device_id = %p.id,
            bus = shared.bus,
            driver = shared.driver,
            zone = %name,
            from = previous,
            to = target,
            path = %path.display(),
            "zone LED count saved"
        );

        // 2. Apply to the live device.
        let mut warnings = Vec::new();
        if target != previous {
            let offline = || Warning {
                code: "device_offline".to_owned(),
                message: format!(
                    "device '{}' is not open; the new count applies when it opens again",
                    p.id
                ),
                hint: None,
            };
            match shared.send_resize(name.clone(), target) {
                Ok(rx) => match rx.recv_timeout(WAIT_BOUND) {
                    Ok(Ok(Some(new_info))) => self.after_resize(&shared, &info, &new_info, &name),
                    Ok(Ok(None)) => warnings.push(offline()),
                    Ok(Err(e)) => {
                        return Err(e.with_hint(format!(
                            "The count was saved to {} and applies when the device opens again.",
                            path.display()
                        )));
                    }
                    Err(_) => warnings.push(Warning {
                        code: "resize_pending".to_owned(),
                        message: format!(
                            "device '{}' did not confirm the resize in time; it is applied when the device catches up",
                            p.id
                        ),
                        hint: None,
                    }),
                },
                Err(e) if e.reason() == Some(orlum_core::reason::QUEUE_FULL) => return Err(e),
                Err(_) => warnings.push(offline()),
            }
        }

        Ok(ResizeZoneResult {
            id: p.id,
            zone: name,
            led_count: u32::try_from(target).unwrap_or(u32::MAX),
            previous: u32::try_from(previous).unwrap_or(u32::MAX),
            source,
            warnings,
        })
    }

    /// Refit the desired state of a device whose zone `zone` changed length (design D5) and
    /// announce the new device record.
    fn after_resize(
        &self,
        shared: &Arc<WorkerShared>,
        old: &DeviceInfo,
        new: &DeviceInfo,
        zone: &str,
    ) {
        let id = shared.id.clone();
        let new_len = new.zone_by_name(zone).map_or(0, orlum_core::Zone::len);
        let (changed, snapshot, effect) = {
            let mut store = lock(&self.store);
            let running = store.effects.contains(&id);
            let mut changed = None;
            let mut effect = None;
            if let Some(entry) = store.entries.get_mut(&id) {
                match &mut entry.source {
                    Some(Source::Static { colors }) if colors.len() > 1 => {
                        if let Ok(range) = old.zone_range(zone) {
                            *colors = zones::refit_zone_colors(colors, range, new_len);
                            changed = Some(entry.clone());
                        }
                    }
                    Some(Source::Effect { effect_id, params }) if running => {
                        effect = Some((effect_id.clone(), params.clone()));
                    }
                    _ => {}
                }
            }
            let snapshot = changed
                .as_ref()
                .and(self.persistence.as_ref())
                .map(|_| store.entries.clone());
            (changed, snapshot, effect)
        };

        if let (Some((effect_id, params)), Some(provider)) = (effect, &self.effect_provider) {
            // Re-render the running effect over the new LED positions.
            provider.stop(std::slice::from_ref(&id));
            lock(&self.store).effects.remove(&id);
            let epoch = shared.bump_epoch();
            let target = EffectTarget {
                info: new.clone(),
                sink: shared.sink(epoch),
            };
            match provider.start(&effect_id, &params, vec![target]) {
                Ok(()) => {
                    lock(&self.store).effects.insert(id.clone());
                }
                Err(e) => tracing::warn!(
                    device_id = %id,
                    bus = shared.bus,
                    driver = shared.driver,
                    effect_id,
                    error = %e,
                    "could not restart the effect after a resize"
                ),
            }
        }

        if let Some(entry) = changed {
            self.events.publish(Notification::StateChanged {
                id,
                source: entry.source,
                brightness: entry.brightness,
            });
        }
        if let (Some(p), Some(snapshot)) = (&self.persistence, snapshot) {
            p.changed(&snapshot);
        }
        self.events.publish(Notification::DeviceChanged {
            device: shared.summary(),
        });
    }
}

/// Fit a desired entry's static colour list to a device of `n` LEDs (profiles and restored
/// state saved at another length, design D5). Returns `true` if it changed.
pub(crate) fn refit_entry_colors(source: &mut Option<Source>, n: usize) -> bool {
    if let Some(Source::Static { colors }) = source
        && colors.len() > 1
        && colors.len() != n
    {
        *colors = zones::refit_colors(colors, n);
        return true;
    }
    false
}
