// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! The experimental `smbus` bus: DIMM and motherboard lighting controllers on the
//! motherboard's SMBus, reached on Windows through PawnIO (docs/protocols/smbus-dram.md).
//!
//! Off unless `[smbus] enabled = true`. Every driver here is `experimental`, so nothing is
//! opened unless `[drivers]` also allows it. Safety model (docs/PLAN.md §5):
//!
//! - Only hosts on the PCI allow-list ([`host::HOST_ALLOW_LIST`]) are bound.
//! - The scan is read-only ([`probe`]): plain byte/word reads through `ReadOnly`, only at
//!   the per-family address tables in [`guard`]. The SPD addresses are read for their type
//!   bytes only, without paging.
//! - Writes happen only in `open()` and later, after the signature is re-verified, and
//!   always through [`guard::Guard`], which refuses writes to `0x30`-`0x37` and `0x50`-`0x57`
//!   whatever the driver asks. Each family also checks its own registers and values; save
//!   to flash is never sent.
//! - The scan result is cached: rescans do not touch the bus again, except after an opt-in
//!   ENE remap (`[smbus] allow_remap = true`), which moves controllers to new addresses.

pub mod corsair;
pub mod ene;
pub mod fury;
pub mod guard;
pub mod host;
#[cfg(windows)]
pub mod pawnio;
pub mod probe;
pub mod xfer;

#[cfg(test)]
mod tests;

use std::fmt;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use lightsmith_core::{DeviceId, DeviceInfo, DeviceKind, Error, ModeSettings, Result};

use crate::{Bus, Candidate, Detector, Device, Stability};
use guard::ENE_SHARED_ADDRESS;
use host::{Host, HostInfo};
use probe::HostEvidence;

/// Bus name.
pub const BUS: &str = "smbus";

/// Scan error reason: PawnIO is not installed, cannot be loaded, or the process lacks the
/// rights it needs (Administrator / the Lightsmith service).
pub const REASON_PAWNIO_MISSING: &str = "pawnio_missing";
/// Scan error reason: PawnIO is installed but the SMBus module files were not found.
pub const REASON_PAWNIO_MODULES_MISSING: &str = "pawnio_modules_missing";
/// Scan error reason: this OS has no SMBus backend.
pub const REASON_NO_BACKEND: &str = "no_smbus_backend";
/// Open error reason: the read-back signature no longer matches.
pub const REASON_SIGNATURE_MISMATCH: &str = "signature_mismatch";
/// Open error reason: an unknown controller id, model code or config table.
pub const REASON_UNKNOWN_CONTROLLER: &str = "unknown_controller";

/// Where users get PawnIO. Lightsmith never installs it.
pub const PAWNIO_URL: &str = "https://pawnio.eu";

/// `[smbus]` in config.toml.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SmbusConfig {
    /// Create the `smbus` bus (default false). Nothing is loaded while this is false.
    pub enabled: bool,
    /// Allow moving ENE DIMM controllers from the shared address `0x77` to their own
    /// addresses (default false; lasts until the next power-off).
    pub allow_remap: bool,
    /// Extra folders searched for the PawnIO module files (`SmbusI801.bin`,
    /// `SmbusPIIX4.bin`), after `<folder of the running program>\pawnio\`. The engine adds
    /// `<data_root>\pawnio\`.
    pub module_dirs: Vec<PathBuf>,
}

/// Source of bound SMBus hosts (PawnIO on Windows). Loading hosts sends nothing on any bus.
pub trait Backend: Send + Sync {
    fn hosts(&self) -> Result<Vec<Host>>;
}

/// What a candidate is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// ENE controller (Aura motherboard or DIMM_LED) whose mirror registers passed.
    Ene { addr: u8 },
    /// T-Force Xtreem controller whose mirror registers passed.
    Xtreem { addr: u8 },
    /// Something answered at the FURY address of a populated slot. `signature_seen`: the
    /// `FURY` signature was readable without a transaction. `slots`: FURY candidates of the
    /// same generation on this host.
    Fury {
        addr: u8,
        slot: u8,
        ddr5: bool,
        signature_seen: bool,
        slots: u8,
    },
    /// Corsair Vengeance RGB whose signature registers passed.
    Corsair { addr: u8 },
}

impl Target {
    pub fn addr(&self) -> u8 {
        match *self {
            Self::Ene { addr }
            | Self::Xtreem { addr }
            | Self::Fury { addr, .. }
            | Self::Corsair { addr } => addr,
        }
    }
}

/// State shared by the bus and its candidates.
struct Shared {
    allow_remap: bool,
    cache: Mutex<Option<Vec<Candidate>>>,
    notify: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
}

impl Shared {
    /// Forget the cached scan and ask the engine for a rescan (after a remap).
    fn invalidate(&self) {
        *self.cache.lock().unwrap_or_else(|e| e.into_inner()) = None;
        let notify = self
            .notify
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        if let Some(n) = notify {
            n();
        }
    }
}

/// Candidate produced by [`SmbusBus::scan`].
#[derive(Clone)]
pub struct SmbusCandidate {
    pub id: DeviceId,
    pub target: Target,
    host: Arc<Host>,
    shared: Arc<Shared>,
}

impl fmt::Debug for SmbusCandidate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SmbusCandidate")
            .field("id", &self.id)
            .field("target", &self.target)
            .field("host", self.host.info())
            .finish()
    }
}

impl SmbusCandidate {
    /// Human-readable location, e.g. `PIIX4 port 0 (1022:790b), address 0x77`.
    pub fn label(&self) -> String {
        format!(
            "{}, address 0x{:02x}",
            self.host.info().label(),
            self.target.addr()
        )
    }
}

/// Device id `smbus:<pci vendor>:<pci device>:p<port>-a<addr>`.
pub fn device_id(info: &HostInfo, addr: u8) -> Result<DeviceId> {
    DeviceId::new(
        BUS,
        info.pci_vendor,
        info.pci_device,
        format!("p{}-a{addr:02x}", info.port),
    )
}

/// Build the candidates for one host from its read-only evidence. One candidate per address:
/// a Corsair signature wins, then ENE, then Xtreem, then FURY.
fn candidates_from(
    host: &Arc<Host>,
    ev: &HostEvidence,
    shared: &Arc<Shared>,
) -> Result<Vec<Candidate>> {
    let info = host.info();
    let mut targets: Vec<Target> = Vec::new();
    let mut push = |t: Target| {
        if !targets.iter().any(|x| x.addr() == t.addr()) {
            targets.push(t);
        }
    };
    for m in ev.corsair.iter().filter(|m| m.passed) {
        push(Target::Corsair { addr: m.addr });
    }
    for m in ev.ene_dram.iter().chain(&ev.ene_mobo).filter(|m| m.passed) {
        push(Target::Ene { addr: m.addr });
    }
    for m in ev.xtreem.iter().filter(|m| m.passed) {
        push(Target::Xtreem { addr: m.addr });
    }
    for f in ev.fury.iter().filter(|f| f.ack) {
        let slots = ev
            .fury
            .iter()
            .filter(|o| o.ack && o.ddr5 == f.ddr5)
            .count()
            .min(4) as u8;
        push(Target::Fury {
            addr: f.addr,
            slot: f.slot,
            ddr5: f.ddr5,
            signature_seen: f.signature,
            slots,
        });
    }
    targets
        .into_iter()
        .map(|target| {
            Ok(Candidate::Smbus(SmbusCandidate {
                id: device_id(info, target.addr())?,
                target,
                host: Arc::clone(host),
                shared: Arc::clone(shared),
            }))
        })
        .collect()
}

/// The `smbus` bus.
pub struct SmbusBus {
    backend: Box<dyn Backend>,
    hosts: Mutex<Option<Vec<Arc<Host>>>>,
    shared: Arc<Shared>,
}

impl SmbusBus {
    /// A bus with the platform backend (PawnIO on Windows).
    pub fn new(config: &SmbusConfig) -> Self {
        Self::with_backend(config, default_backend(config))
    }

    /// A bus over `backend` (tests, tools).
    pub fn with_backend(config: &SmbusConfig, backend: Box<dyn Backend>) -> Self {
        Self {
            backend,
            hosts: Mutex::new(None),
            shared: Arc::new(Shared {
                allow_remap: config.allow_remap,
                cache: Mutex::new(None),
                notify: Mutex::new(None),
            }),
        }
    }

    fn hosts(&self) -> Result<Vec<Arc<Host>>> {
        let mut guard = self.hosts.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(h) = guard.as_ref() {
            return Ok(h.clone());
        }
        let mut hosts = Vec::new();
        for h in self.backend.hosts()? {
            let i = h.info();
            match host::host_allowed(i.pci_vendor, i.pci_device) {
                Some(name) => {
                    tracing::info!(bus = BUS, host = %i.label(), controller = name, "SMBus host bound");
                    hosts.push(Arc::new(h));
                }
                None => {
                    tracing::info!(bus = BUS, host = %i.label(), "SMBus host not on the allow-list; left alone");
                }
            }
        }
        *guard = Some(hosts.clone());
        Ok(hosts)
    }
}

impl Bus for SmbusBus {
    fn name(&self) -> &'static str {
        BUS
    }

    fn scan(&self) -> Result<Vec<Candidate>> {
        if let Some(c) = self
            .shared
            .cache
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
        {
            return Ok(c.clone());
        }
        let mut out = Vec::new();
        for host in self.hosts()? {
            let ev = {
                let mut bus = host.lock();
                let pacer = Arc::clone(host.pacer());
                probe::probe_host(&mut **bus, host.info(), &move |d| pacer(d))
            };
            tracing::debug!(bus = BUS, host = %host.info().label(), evidence = ?ev, "SMBus scan evidence");
            out.extend(candidates_from(&host, &ev, &self.shared)?);
        }
        *self.shared.cache.lock().unwrap_or_else(|e| e.into_inner()) = Some(out.clone());
        Ok(out)
    }

    fn detectors(&self) -> &'static [&'static dyn Detector] {
        DETECTORS
    }

    fn set_change_notifier(&self, notify: Arc<dyn Fn() + Send + Sync>) {
        *self.shared.notify.lock().unwrap_or_else(|e| e.into_inner()) = Some(notify);
    }
}

/// Build the `smbus` bus for `config`.
pub fn bus(config: &SmbusConfig) -> Box<dyn Bus> {
    Box::new(SmbusBus::new(config))
}

#[cfg(windows)]
fn default_backend(config: &SmbusConfig) -> Box<dyn Backend> {
    Box::new(pawnio::PawnIoBackend::new(config.module_dirs.clone()))
}

#[cfg(not(windows))]
fn default_backend(_: &SmbusConfig) -> Box<dyn Backend> {
    struct NoBackend;
    impl Backend for NoBackend {
        fn hosts(&self) -> Result<Vec<Host>> {
            Err(
                Error::unsupported("no SMBus backend exists for this operating system")
                    .with_reason(REASON_NO_BACKEND)
                    .with_hint("The smbus bus is implemented only on Windows, through PawnIO."),
            )
        }
    }
    Box::new(NoBackend)
}

/// Capabilities shared by the SMBus lighting drivers.
pub(crate) fn caps(per_led: bool, hardware_brightness: bool) -> lightsmith_core::Caps {
    let mut caps = lightsmith_core::Caps::default();
    caps.direct = true;
    caps.per_led = per_led;
    caps.hardware_brightness = hardware_brightness;
    caps.hardware_modes = true;
    caps
}

pub(crate) fn closed_error(id: &DeviceId) -> Error {
    Error::device_io(format!("device '{id}' is closed"))
}

/// Name of mode `index` after validating `settings` against it.
pub(crate) fn mode_at(info: &DeviceInfo, index: usize, settings: &ModeSettings) -> Result<String> {
    let mode = info.modes.get(index).ok_or_else(|| {
        Error::not_found(format!(
            "mode index {index} not found on device '{}'",
            info.id
        ))
    })?;
    mode.params.validate(settings)?;
    Ok(mode.name.clone())
}

fn smbus_candidate(c: &Candidate) -> Option<&SmbusCandidate> {
    #[allow(unreachable_patterns)]
    match c {
        Candidate::Smbus(s) => Some(s),
        _ => None,
    }
}

fn candidate_for<'a>(c: &'a Candidate, driver: &str) -> Result<&'a SmbusCandidate> {
    smbus_candidate(c).ok_or_else(|| {
        Error::unsupported(format!("the {driver} driver only opens smbus candidates"))
    })
}

struct EneDetector;

impl Detector for EneDetector {
    fn name(&self) -> &'static str {
        ene::ENE_DRIVER
    }
    fn stability(&self) -> Stability {
        Stability::Experimental
    }
    fn matches(&self, c: &Candidate) -> bool {
        smbus_candidate(c).is_some_and(|s| matches!(s.target, Target::Ene { .. }))
    }
    fn identify(&self, c: &Candidate) -> Option<DeviceId> {
        smbus_candidate(c).map(|s| s.id.clone())
    }
    fn open(&self, c: &Candidate) -> Result<Box<dyn Device>> {
        let s = candidate_for(c, self.name())?;
        let addr = s.target.addr();
        if s.shared.allow_remap && addr == ENE_SHARED_ADDRESS {
            let moved = {
                let mut bus = s.host.lock();
                let ident = ene::identify(&mut **bus, addr)?;
                if ident.model.kind == DeviceKind::Dram {
                    let pacer = Arc::clone(s.host.pacer());
                    ene::remap_shared(&mut **bus, &move |d| pacer(d))?
                } else {
                    Vec::new()
                }
            };
            if !moved.is_empty() {
                tracing::info!(device_id = %s.id, bus = BUS, driver = self.name(), moved = ?moved, "ENE DIMM controllers remapped; rescanning");
                s.shared.invalidate();
                return Err(Error::unsupported(format!(
                    "the ENE DIMM controllers at 0x77 were moved to {moved:02x?}; they appear as separate devices after the rescan"
                ))
                .with_reason(ene::REASON_REMAPPED));
            }
        }
        let dev = ene::open_ene(Arc::clone(&s.host), s.id.clone(), addr, s.label())?;
        tracing::info!(device_id = %s.id, bus = BUS, driver = self.name(), "opened ENE controller");
        Ok(Box::new(dev))
    }
}

struct XtreemDetector;

impl Detector for XtreemDetector {
    fn name(&self) -> &'static str {
        ene::XTREEM_DRIVER
    }
    fn stability(&self) -> Stability {
        Stability::Experimental
    }
    fn matches(&self, c: &Candidate) -> bool {
        smbus_candidate(c).is_some_and(|s| matches!(s.target, Target::Xtreem { .. }))
    }
    fn identify(&self, c: &Candidate) -> Option<DeviceId> {
        smbus_candidate(c).map(|s| s.id.clone())
    }
    fn open(&self, c: &Candidate) -> Result<Box<dyn Device>> {
        let s = candidate_for(c, self.name())?;
        let dev = ene::open_xtreem(
            Arc::clone(&s.host),
            s.id.clone(),
            s.target.addr(),
            s.label(),
        )?;
        Ok(Box::new(dev))
    }
}

struct FuryDetector;

impl Detector for FuryDetector {
    fn name(&self) -> &'static str {
        fury::DRIVER
    }
    fn stability(&self) -> Stability {
        Stability::Experimental
    }
    fn matches(&self, c: &Candidate) -> bool {
        smbus_candidate(c).is_some_and(|s| matches!(s.target, Target::Fury { .. }))
    }
    fn identify(&self, c: &Candidate) -> Option<DeviceId> {
        smbus_candidate(c).map(|s| s.id.clone())
    }
    fn open(&self, c: &Candidate) -> Result<Box<dyn Device>> {
        let s = candidate_for(c, self.name())?;
        let Target::Fury {
            addr, ddr5, slots, ..
        } = s.target
        else {
            return Err(Error::unsupported("not a FURY candidate"));
        };
        let dev = fury::open(
            Arc::clone(&s.host),
            s.id.clone(),
            addr,
            ddr5,
            slots,
            s.label(),
        )?;
        Ok(Box::new(dev))
    }
}

struct CorsairDetector;

impl Detector for CorsairDetector {
    fn name(&self) -> &'static str {
        corsair::DRIVER
    }
    fn stability(&self) -> Stability {
        Stability::Experimental
    }
    fn matches(&self, c: &Candidate) -> bool {
        smbus_candidate(c).is_some_and(|s| matches!(s.target, Target::Corsair { .. }))
    }
    fn identify(&self, c: &Candidate) -> Option<DeviceId> {
        smbus_candidate(c).map(|s| s.id.clone())
    }
    fn open(&self, c: &Candidate) -> Result<Box<dyn Device>> {
        let s = candidate_for(c, self.name())?;
        let dev = corsair::open(
            Arc::clone(&s.host),
            s.id.clone(),
            s.target.addr(),
            s.label(),
        )?;
        Ok(Box::new(dev))
    }
}

static ENE_DETECTOR: EneDetector = EneDetector;
static XTREEM_DETECTOR: XtreemDetector = XtreemDetector;
static FURY_DETECTOR: FuryDetector = FuryDetector;
static CORSAIR_DETECTOR: CorsairDetector = CorsairDetector;

/// Detector table of the `smbus` bus (all experimental).
pub static DETECTORS: &[&dyn Detector] = &[
    &ENE_DETECTOR,
    &XTREEM_DETECTOR,
    &FURY_DETECTOR,
    &CORSAIR_DETECTOR,
];

/// Driver names of the `smbus` bus.
pub const DRIVER_NAMES: &[&str] = &[
    ene::ENE_DRIVER,
    ene::XTREEM_DRIVER,
    fury::DRIVER,
    corsair::DRIVER,
];
