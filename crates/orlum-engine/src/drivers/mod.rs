// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! `drivers.list` and `drivers.set`: switch a driver while the daemon runs (openspec change
//! add-runtime-device-packs, design D1, D2). Protocol packs are in [`packs`].

mod edit;
mod packs;
#[cfg(test)]
mod tests;

use orlum_core::{Error, Result};
use orlum_drivers::{Bus, Detector, DriverGate, DriverPart, Stability};
use orlum_proto::session::CallerPrivilege;
use orlum_proto::types::{
    ClientInfo, DriverDevice, DriverEntry, DriverStability, DriversListResult, DriversSetParams,
    DriversSetResult, Warning,
};

use self::edit::{DriversEdit, write_drivers};
use self::packs::Trial;
use crate::config::DriversSection;
use crate::engine::{Engine, HostMode};
use crate::events::lock;
use crate::zones::resize_allowed;

/// Drivers that the Windows service uses only when `enable` names them. AMD's `amdadlx64.dll`
/// crashes it on a rescan or when the card is released (seen on 2026-12-17 with driver
/// 32.0.21030.2001); the same calls in a signed-in user's process do not.
const NOT_IN_SERVICE: &[&str] = &["adlx"];

/// The gate for `[drivers]` in this kind of host.
pub(crate) fn host_gate(section: &DriversSection, mode: HostMode) -> DriverGate {
    let mut gate = section.gate();
    if mode == HostMode::Service {
        for name in NOT_IN_SERVICE {
            if !gate.enable.contains(*name) {
                gate.disable.insert((*name).to_owned());
            }
        }
    }
    gate
}

/// `[drivers]` as it is now, and the protocol pack on trial.
pub(crate) struct DriversState {
    section: DriversSection,
    mode: HostMode,
    trial: Option<Trial>,
}

impl DriversState {
    pub(crate) const fn new(section: DriversSection, mode: HostMode) -> Self {
        Self {
            section,
            mode,
            trial: None,
        }
    }

    /// The gate for this state: `[drivers]`, plus the pack on trial.
    fn gate(&self) -> DriverGate {
        let mut gate = host_gate(&self.section, self.mode);
        if let Some(t) = &self.trial {
            gate.disable.remove(&t.id);
            gate.enable.insert(t.id.clone());
        }
        gate
    }
}

/// A driver the buses know: a detector, or a part of another driver's device.
#[derive(Clone, Copy)]
enum Known {
    Detector(&'static dyn Detector),
    Part(DriverPart),
}

impl Known {
    fn name(self) -> &'static str {
        match self {
            Self::Detector(d) => d.name(),
            Self::Part(p) => p.name,
        }
    }

    fn stability(self) -> Stability {
        match self {
            Self::Detector(d) => d.stability(),
            Self::Part(p) => p.stability,
        }
    }

    fn allowed_by(self, gate: &DriverGate) -> bool {
        match self {
            Self::Detector(d) => gate.allows(d),
            Self::Part(p) => gate.allows_named(p.name, p.stability),
        }
    }

    fn chosen_in(self, gate: &DriverGate) -> bool {
        match self {
            Self::Detector(d) => gate.prefers(d),
            Self::Part(_) => self.allowed_by(gate),
        }
    }

    fn needs_restart(self) -> bool {
        match self {
            Self::Detector(d) => d.needs_restart(),
            Self::Part(_) => false,
        }
    }
}

/// The drivers of `bus`, in table order. A part hides a detector of the same name.
fn known_drivers(bus: &dyn Bus) -> Vec<Known> {
    let parts = bus.parts();
    bus.detectors()
        .iter()
        .filter(|d| !parts.iter().any(|p| p.name == d.name()))
        .map(|d| Known::Detector(*d))
        .chain(parts.iter().map(|p| Known::Part(*p)))
        .collect()
}

/// Refuse a caller that may not change drivers. `what` completes "... needs an elevated
/// Administrators terminal".
fn require_elevated(engine: &Engine, privilege: CallerPrivilege, what: &str) -> Result<()> {
    if resize_allowed(engine.mode, privilege) {
        return Ok(());
    }
    Err(Error::permission_denied(format!(
        "{what} needs an elevated Administrators terminal while Orlum runs as a service"
    ))
    .with_reason(orlum_core::reason::NOT_ELEVATED)
    .with_hint("Run this from an elevated terminal (Run as administrator)."))
}

impl Engine {
    /// Published devices that `name` drives, or would drive if it were on.
    fn driver_devices(&self, name: &str) -> Vec<DriverDevice> {
        self.device_list()
            .iter()
            .filter(|d| d.driver == name || d.driver_switch().0 == name)
            .map(|d| {
                let status = d.status();
                DriverDevice {
                    id: d.id.clone(),
                    name: d.info().name,
                    status: status.status,
                    hint: status.hint,
                }
            })
            .collect()
    }

    fn driver_entry(&self, bus: &'static str, d: Known, gate: &DriverGate) -> DriverEntry {
        DriverEntry {
            name: d.name().to_owned(),
            bus: bus.to_owned(),
            stability: match d.stability() {
                Stability::Verified => DriverStability::Verified,
                Stability::Experimental => DriverStability::Experimental,
            },
            enabled: d.allowed_by(gate),
            needs_restart: d.needs_restart(),
            devices: self.driver_devices(d.name()),
        }
    }

    fn find_driver(&self, name: &str) -> Option<(&'static str, Known)> {
        self.buses.iter().find_map(|b| {
            known_drivers(b.as_ref())
                .into_iter()
                .find(|d| d.name() == name)
                .map(|d| (b.name(), d))
        })
    }

    pub(crate) fn drivers_list(&self) -> DriversListResult {
        let gate = self.gate.get();
        DriversListResult {
            drivers: self
                .buses
                .iter()
                .flat_map(|b| {
                    known_drivers(b.as_ref())
                        .into_iter()
                        .map(|d| self.driver_entry(b.name(), d, &gate))
                })
                .collect(),
        }
    }

    /// Handle `drivers.set`: check privilege, write `config.toml`, then close and open only
    /// the devices whose driver changed.
    pub(crate) fn drivers_set(
        &self,
        client: &ClientInfo,
        privilege: CallerPrivilege,
        p: &DriversSetParams,
    ) -> Result<DriversSetResult> {
        require_elevated(self, privilege, "switching a driver")?;
        let _changes = lock(&self.driver_changes);
        let name = p.name.trim();
        let (bus, driver) = self.find_driver(name).ok_or_else(|| {
            Error::not_found(format!("no driver '{name}'")).with_hint(
                "Run `orlum driver list --all` for the names. A driver is listed only while its bus is on in config.toml.",
            )
        })?;
        if lock(&self.drivers)
            .trial
            .as_ref()
            .is_some_and(|t| t.id == name)
        {
            if p.enabled {
                return Err(
                    Error::invalid_params(format!("'{name}' is a protocol pack on trial"))
                        .with_hint(format!(
                            "It is on already. Use `orlum pack keep {name}` to keep it."
                        )),
                );
            }
            // Nothing to save: a trial that is switched off is over.
            let mut entry = self.driver_entry(bus, driver, &self.gate.get());
            entry.enabled = false;
            self.end_trial_locked(self.pack_bus()?.1, "switched off");
            return Ok(DriversSetResult {
                driver: entry,
                previous: true,
                warnings: Vec::new(),
            });
        }

        let previous = driver.allowed_by(&self.gate.get());
        let edit = {
            let state = lock(&self.drivers);
            plan_switch(&state.section, state.mode, driver, p.enabled)
        };
        // Persist first: if config.toml cannot be written, nothing is applied.
        let path = self.paths.config_file();
        write_drivers(&path, &edit)?;
        let gate = {
            let mut state = lock(&self.drivers);
            edit.apply(&mut state.section);
            state.gate()
        };
        tracing::info!(
            client = %client.attribution(),
            method = "drivers.set",
            driver = driver.name(),
            enabled = p.enabled,
            path = %path.display(),
            "driver switch saved"
        );
        self.change_claims(|| self.gate.set(gate));

        let mut warnings = Vec::new();
        if driver.needs_restart() {
            warnings.push(Warning {
                code: "restart_required".to_owned(),
                message: format!("'{name}' takes full effect after Orlum restarts"),
                hint: (self.mode == HostMode::Service).then(|| {
                    "Run `orlumd stop`, then `orlumd start`, from an elevated terminal.".to_owned()
                }),
            });
        }
        Ok(DriversSetResult {
            driver: self.driver_entry(bus, driver, &self.gate.get()),
            previous,
            warnings,
        })
    }
}

/// The smallest change to `[drivers]` that makes `driver` enabled or not.
fn plan_switch(
    section: &DriversSection,
    mode: HostMode,
    driver: Known,
    enabled: bool,
) -> DriversEdit {
    let name = driver.name().to_owned();
    let mut edit = DriversEdit::default();
    let mut after = section.clone();
    if enabled {
        edit.disable_remove = Some(name.clone());
        edit.apply(&mut after);
        // By name also when it is on by default: then it goes before other untested drivers.
        if !driver.chosen_in(&host_gate(&after, mode)) {
            edit.enable_add = Some(name);
        }
    } else {
        edit.enable_remove = Some(name.clone());
        edit.apply(&mut after);
        if driver.allowed_by(&host_gate(&after, mode)) {
            edit.disable_add = Some(name);
        }
    }
    edit
}
