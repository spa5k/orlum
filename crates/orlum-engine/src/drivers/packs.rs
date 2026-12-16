// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! `packs.*`: try a protocol pack while the daemon runs, then keep it or let it go (openspec
//! change add-runtime-device-packs, design D3, D4).
//!
//! A trial lives in memory only. It ends after [`TRIAL`], on `packs.remove`, when the daemon
//! stops, or when the device fails [`WRITE_STRIKES`] writes in a row.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, RecvTimeoutError, Sender};
use orlum_core::{Error, Result};
use orlum_drivers::Bus;
use orlum_drivers::hid::HidCandidate;
use orlum_drivers::hid::pack::{self, Pack, PackTable};
use orlum_proto::session::CallerPrivilege;
use orlum_proto::types::{
    ClientInfo, PackEntry, PackResult, PackState, PacksListResult, PacksRemoveResult, Warning,
};

use super::edit::{DriversEdit, write_drivers};
use super::require_elevated;
use crate::engine::{Engine, HostMode};
use crate::events::lock;
use crate::persist::atomic_write;

/// How long a pack runs without `packs.keep`.
pub(super) const TRIAL: Duration = Duration::from_secs(600);
/// Failed writes in a row that end a trial.
pub(super) const WRITE_STRIKES: u32 = 3;
/// Largest pack text accepted. The biggest repository pack is far below it.
const MAX_PACK_TEXT: usize = 256 * 1024;

/// The pack on trial.
pub(super) struct Trial {
    pub id: String,
    text: String,
    ends_at: Instant,
    /// Dropped with the trial, which stops its timer thread.
    _timer: Sender<()>,
}

/// Who claims the devices a pack wants.
struct Wanted {
    devices: Vec<HidCandidate>,
    /// Switched-off drivers that know one of them.
    switched_off: Vec<&'static str>,
}

impl Engine {
    /// The bus whose detector table takes protocol packs.
    fn pack_bus(&self) -> Result<(&dyn Bus, &PackTable)> {
        if self.mode == HostMode::Standalone {
            return Err(Error::unsupported(
                "protocol packs can be changed only in the Orlum service or `orlumd run`",
            )
            .with_hint("Run the command without --standalone."));
        }
        self.buses
            .iter()
            .find_map(|b| b.packs().map(|t| (b.as_ref(), t)))
            .ok_or_else(|| {
                Error::unsupported("the HID bus is off, so protocol packs cannot run").with_hint(
                    if self.instance.is_some() {
                        "A test instance sees no USB devices. Run the command without --instance."
                    } else {
                        "Remove `hid = false` under `[buses]` in config.toml and restart Orlum."
                    },
                )
            })
    }

    fn protocols_dir(&self) -> PathBuf {
        self.paths.root().join("protocols")
    }

    fn pack_entry(&self, p: &Pack) -> PackEntry {
        let seconds_left = lock(&self.drivers)
            .trial
            .as_ref()
            .filter(|t| t.id == p.id)
            .map(|t| {
                t.ends_at
                    .saturating_duration_since(Instant::now())
                    .as_secs()
            });
        PackEntry {
            id: p.id.clone(),
            name: p.name.clone(),
            vendor: p.vendor.clone(),
            state: if seconds_left.is_some() {
                PackState::Trial
            } else {
                PackState::Kept
            },
            enabled: self.gate.get().allows_named(&p.id, p.stability()),
            notes: p.notes.clone(),
            hash: p.hash.clone(),
            file: seconds_left.is_none().then(|| p.source.clone()),
            seconds_left,
            usb_ids: p
                .devices
                .iter()
                .map(|d| format!("{:04x}:{:04x}", d.vid, d.pid))
                .collect(),
            devices: self.driver_devices(&p.id),
        }
    }

    pub(crate) fn packs_list(&self) -> PacksListResult {
        let mut packs: Vec<PackEntry> = self
            .buses
            .iter()
            .filter_map(|b| b.packs())
            .flat_map(PackTable::user_packs)
            .map(|p| self.pack_entry(p))
            .collect();
        packs.sort_by_key(|p| p.state != PackState::Trial);
        PacksListResult { packs }
    }

    /// Handle `packs.try`: check the pack and the devices it matches, then run it in memory.
    pub(crate) fn packs_try(
        &self,
        client: &ClientInfo,
        privilege: CallerPrivilege,
        text: &str,
    ) -> Result<PackResult> {
        require_elevated(self, privilege, "trying a protocol pack")?;
        let (bus, table) = self.pack_bus()?;
        if text.len() > MAX_PACK_TEXT {
            return Err(Error::invalid_params(format!(
                "the pack is {} bytes; at most {MAX_PACK_TEXT} are accepted",
                text.len()
            )));
        }
        let mut new = pack::parse_user("pack", text)?;
        new.source = self
            .protocols_dir()
            .join(format!("{}.toml", new.id))
            .display()
            .to_string();

        let _changes = lock(&self.driver_changes);
        let running = lock(&self.drivers).trial.as_ref().map(|t| t.id.clone());
        if running.as_ref() != Some(&new.id) && bus.detectors().iter().any(|d| d.name() == new.id) {
            return Err(Error::already_exists(format!(
                "a driver named '{}' already exists",
                new.id
            ))
            .with_hint(if table.user_packs().iter().any(|p| p.id == new.id) {
                format!("Remove the kept pack first (`orlum pack remove {}`), or give this one another id.", new.id)
            } else {
                "Give the pack another id.".to_owned()
            }));
        }
        let wanted = self.wanted_devices(bus, &new, running.as_deref())?;
        for h in &wanted.devices {
            pack::check_candidate(&new, h)?;
        }

        let id = new.id.clone();
        let hash = new.hash.clone();
        let (timer, stop) = crossbeam_channel::bounded(0);
        let ends_at = Instant::now() + TRIAL;
        let added = self.change_claims(|| {
            if let Some(old) = &running {
                table.remove(old);
            }
            let added = table.add(new);
            let mut state = lock(&self.drivers);
            state.trial = added.is_ok().then(|| Trial {
                id: id.clone(),
                text: text.to_owned(),
                ends_at,
                _timer: timer,
            });
            self.gate.set(state.gate());
            added
        })?;
        tracing::warn!(
            client = %client.attribution(),
            method = "packs.try",
            bus = bus.name(),
            driver = %id,
            %hash,
            devices = wanted.devices.len(),
            minutes = TRIAL.as_secs() / 60,
            "protocol pack on trial"
        );
        self.start_trial_timer(ends_at, stop);

        let warnings = wanted
            .switched_off
            .iter()
            .map(|driver| Warning {
                code: "driver_switched_off".to_owned(),
                message: format!("the driver '{driver}' knows this device but is switched off"),
                hint: Some(format!(
                    "It may work without a new pack: `orlum pack remove {id}`, then `orlum driver enable {driver}`."
                )),
            })
            .collect();
        Ok(PackResult {
            pack: self.pack_entry(added),
            warnings,
        })
    }

    /// The connected devices `new` matches. Fails when there is none, or when a driver that
    /// is on already drives one. `running` is the pack on trial, which `new` replaces.
    fn wanted_devices(&self, bus: &dyn Bus, new: &Pack, running: Option<&str>) -> Result<Wanted> {
        let gate = self.gate.get();
        let mut wanted = Wanted {
            devices: Vec::new(),
            switched_off: Vec::new(),
        };
        for cand in bus.scan()? {
            let Some(h) = cand.as_hid() else {
                continue;
            };
            if new.find(h).is_none() {
                continue;
            }
            for d in bus.detectors() {
                if running == Some(d.name()) || !d.matches(&cand) {
                    continue;
                }
                if gate.allows(*d) {
                    let name = d.name();
                    return Err(Error::already_exists(format!(
                        "device '{}' already works with the driver '{name}'",
                        h.id
                    ))
                    .with_hint(format!(
                        "To try the pack instead, switch that driver off first: `orlum driver disable {name}`. Nothing was sent to the device."
                    )));
                }
                if !wanted.switched_off.contains(&d.name()) {
                    wanted.switched_off.push(d.name());
                }
            }
            wanted.devices.push(h.clone());
        }
        if wanted.devices.is_empty() {
            let ids: Vec<String> = new
                .devices
                .iter()
                .map(|d| format!("{:04x}:{:04x}", d.vid, d.pid))
                .collect();
            return Err(Error::not_found(format!(
                "no connected device matches pack '{}' ({})",
                new.id,
                ids.join(", ")
            ))
            .with_hint(
                "Plug the device in, and compare `interface` in the pack with `orlum support enumerate`. A trial needs the device.",
            ));
        }
        Ok(wanted)
    }

    /// Handle `packs.keep`: store the pack on trial and allow it in `config.toml`.
    pub(crate) fn packs_keep(
        &self,
        client: &ClientInfo,
        privilege: CallerPrivilege,
        id: &str,
    ) -> Result<PackResult> {
        require_elevated(self, privilege, "keeping a protocol pack")?;
        let (bus, table) = self.pack_bus()?;
        let _changes = lock(&self.driver_changes);
        let pack = table.user_packs().into_iter().find(|p| p.id == id);
        let text = lock(&self.drivers)
            .trial
            .as_ref()
            .filter(|t| t.id == id)
            .map(|t| t.text.clone());
        let (Some(pack), Some(text)) = (pack, text) else {
            return Err(if pack.is_some() {
                Error::already_exists(format!("pack '{id}' is already kept"))
            } else {
                Error::not_found(format!("no protocol pack '{id}' is on trial")).with_hint(
                    "A trial ends after ten minutes. Start it again with `orlum pack try <file>`.",
                )
            });
        };

        let file = PathBuf::from(&pack.source);
        if file.exists() {
            return Err(Error::already_exists(format!(
                "{} already exists and is not this pack",
                file.display()
            ))
            .with_hint("Move that file away, or give the pack another id."));
        }
        let cannot = |e: &Error| {
            Error::internal(e.message().to_owned()).with_hint(format!(
                "Check that Orlum can write to {}.",
                self.paths.root().display()
            ))
        };
        std::fs::create_dir_all(self.protocols_dir()).map_err(|e| {
            cannot(&Error::internal(format!(
                "cannot create {}: {e}",
                self.protocols_dir().display()
            )))
        })?;
        atomic_write(&file, text.as_bytes()).map_err(|e| cannot(&e))?;
        let edit = DriversEdit {
            enable_add: Some(id.to_owned()),
            disable_remove: Some(id.to_owned()),
            user_packs: true,
            ..DriversEdit::default()
        };
        if let Err(e) = write_drivers(&self.paths.config_file(), &edit) {
            // Without the entry in config.toml the file would lie there unused.
            std::fs::remove_file(&file).ok();
            return Err(e);
        }
        {
            // The gate allows the same names as during the trial, so nothing is reopened.
            let mut state = lock(&self.drivers);
            edit.apply(&mut state.section);
            state.trial = None;
            self.gate.set(state.gate());
        }
        tracing::warn!(
            client = %client.attribution(),
            method = "packs.keep",
            bus = bus.name(),
            driver = %id,
            hash = %pack.hash,
            file = %file.display(),
            "protocol pack kept"
        );
        Ok(PackResult {
            pack: self.pack_entry(pack),
            warnings: Vec::new(),
        })
    }

    /// Handle `packs.remove`: end the trial, or delete a kept pack's file and its entry in
    /// `config.toml`.
    pub(crate) fn packs_remove(
        &self,
        client: &ClientInfo,
        privilege: CallerPrivilege,
        id: &str,
    ) -> Result<PacksRemoveResult> {
        require_elevated(self, privilege, "removing a protocol pack")?;
        let (bus, table) = self.pack_bus()?;
        let _changes = lock(&self.driver_changes);
        let pack = table
            .user_packs()
            .into_iter()
            .find(|p| p.id == id)
            .ok_or_else(|| {
                Error::not_found(format!("no user protocol pack '{id}'")).with_hint(
                    "Run `orlum pack list` to see them. Built-in packs cannot be removed; use `orlum driver disable`.",
                )
            })?;
        let state = if self.on_trial(id) {
            self.end_trial_locked(table, "removed");
            PackState::Trial
        } else {
            match std::fs::remove_file(&pack.source) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => {
                    return Err(
                        Error::internal(format!("cannot delete {}: {e}", pack.source))
                            .with_hint("Close the program that has the file open and try again."),
                    );
                }
            }
            let edit = DriversEdit {
                enable_remove: Some(id.to_owned()),
                disable_remove: Some(id.to_owned()),
                ..DriversEdit::default()
            };
            let saved = write_drivers(&self.paths.config_file(), &edit);
            self.change_claims(|| {
                table.remove(id);
                let mut state = lock(&self.drivers);
                edit.apply(&mut state.section);
                self.gate.set(state.gate());
            });
            saved?;
            PackState::Kept
        };
        tracing::warn!(
            client = %client.attribution(),
            method = "packs.remove",
            bus = bus.name(),
            driver = %id,
            hash = %pack.hash,
            "protocol pack removed"
        );
        Ok(PacksRemoveResult {
            id: id.to_owned(),
            state,
        })
    }

    fn on_trial(&self, id: &str) -> bool {
        lock(&self.drivers)
            .trial
            .as_ref()
            .is_some_and(|t| t.id == id)
    }

    /// Take the pack on trial out. The caller holds `driver_changes`.
    fn end_trial_locked(&self, table: &PackTable, why: &str) {
        self.change_claims(|| {
            let mut state = lock(&self.drivers);
            if let Some(t) = state.trial.take() {
                table.remove(&t.id);
                self.gate.set(state.gate());
                tracing::warn!(bus = "hid", driver = %t.id, why, "protocol pack trial ended");
            }
        });
    }

    /// End the trial if its time is up at `now`. Returns whether it ended.
    pub(super) fn end_trial_if_due(&self, now: Instant) -> bool {
        let Ok((_, table)) = self.pack_bus() else {
            return false;
        };
        let _changes = lock(&self.driver_changes);
        let due = lock(&self.drivers)
            .trial
            .as_ref()
            .is_some_and(|t| now >= t.ends_at);
        if due {
            self.end_trial_locked(table, "time is up");
        }
        due
    }

    fn start_trial_timer(&self, ends_at: Instant, stop: Receiver<()>) {
        let weak = std::sync::Weak::clone(&self.me);
        let spawned = std::thread::Builder::new()
            .name("orlum-pack-trial".to_owned())
            .spawn(move || {
                // A dropped sender means the trial is over (kept, removed, replaced, or the
                // engine is gone).
                if stop.recv_deadline(ends_at) == Err(RecvTimeoutError::Timeout)
                    && let Some(engine) = weak.upgrade()
                    && !engine.is_shutting_down()
                {
                    engine.end_trial_if_due(Instant::now());
                }
            });
        if let Err(e) = spawned {
            tracing::error!(bus = "hid", driver = "pack", error = %e, "no timer for the trial; it ends with Orlum");
        }
    }

    /// Called by a worker after every failed write. A pack on trial that fails
    /// [`WRITE_STRIKES`] times in a row is taken out, on another thread: this one belongs to
    /// the device that has to close.
    pub(crate) fn device_write_failed(&self, driver: &str, in_a_row: u32) {
        if in_a_row < WRITE_STRIKES || !self.on_trial(driver) {
            return;
        }
        let Some(me) = self.me.upgrade() else {
            return;
        };
        let id = driver.to_owned();
        let spawned = std::thread::Builder::new()
            .name("orlum-pack-trial".to_owned())
            .spawn(move || {
                let Ok((_, table)) = me.pack_bus() else {
                    return;
                };
                let _changes = lock(&me.driver_changes);
                if me.on_trial(&id) && !me.is_shutting_down() {
                    me.end_trial_locked(table, "three writes in a row failed");
                }
            });
        if let Err(e) = spawned {
            tracing::error!(bus = "hid", driver, error = %e, "could not end the trial of a failing pack");
        }
    }
}
