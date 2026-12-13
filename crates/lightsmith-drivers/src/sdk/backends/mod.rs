// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! Registry of the compiled-in [`SdkBackend`]s, selected by bridge name.
//!
//! # Adding a vendor backend
//!
//! 1. Write `backends/<name>.rs` with `pub fn make(opts: &BackendOptions) -> Box<dyn
//!    SdkBackend>` and the backend (pure parts tested on every OS, Windows FFI behind
//!    `cfg(windows)`).
//! 2. Uncomment its `mod <name>;` line below and replace its `BackendEntry::stub("<name>")`
//!    line in [`BACKENDS`] with `BackendEntry::new("<name>", <name>::make)`.
//!
//! Each backend's two lines are separated from the others by comment lines so that
//! backends written in parallel merge without conflicts.

use lightsmith_core::{Error, Result, Rgb};
use lightsmith_proto::bridge::BridgeDevice;

use super::backend::{BackendOptions, SdkBackend};

mod common;
mod loopback;

// --- icue ---
mod icue;
// --- chroma ---
mod chroma;
// --- logitech ---
mod logitech;
// --- gamesense ---
mod gamesense;
// --- aura ---
mod aura;
// --- mysticlight ---
mod mysticlight;
// --- wooting ---
// mod wooting;
// --- end ---

/// Constructor of one backend. Called on the bridge's own thread.
pub type MakeBackend = fn(&BackendOptions) -> Box<dyn SdkBackend>;

/// One registry entry: a bridge name and its constructor (`None`: not implemented in this
/// build).
#[derive(Debug, Clone, Copy)]
pub struct BackendEntry {
    pub name: &'static str,
    make: Option<MakeBackend>,
}

impl BackendEntry {
    pub const fn new(name: &'static str, make: MakeBackend) -> Self {
        Self {
            name,
            make: Some(make),
        }
    }

    /// A bridge whose backend is not in this build: it reports `error`.
    pub const fn stub(name: &'static str) -> Self {
        Self { name, make: None }
    }

    /// Whether a real backend is compiled in.
    pub fn implemented(&self) -> bool {
        self.make.is_some()
    }

    /// Create the backend (on the calling thread).
    pub fn make(&self, opts: &BackendOptions) -> Box<dyn SdkBackend> {
        match self.make {
            Some(make) => make(opts),
            None => Box::new(Unimplemented { name: self.name }),
        }
    }
}

/// Every backend, by bridge name.
pub static BACKENDS: &[BackendEntry] = &[
    // --- icue ---
    BackendEntry::new("icue", icue::make),
    // --- chroma ---
    BackendEntry::new("chroma", chroma::make),
    // --- logitech ---
    BackendEntry::new("logitech", logitech::make),
    // --- gamesense ---
    BackendEntry::new("gamesense", gamesense::make),
    // --- aura ---
    BackendEntry::new("aura", aura::make),
    // --- mysticlight ---
    BackendEntry::new("mysticlight", mysticlight::make),
    // --- wooting ---
    BackendEntry::stub("wooting"),
    // --- loopback (LIGHTSMITH_INSTANCE only; the host checks) ---
    BackendEntry::new("loopback", loopback::make),
];

/// The backends compiled into this build.
pub fn backends() -> &'static [BackendEntry] {
    BACKENDS
}

/// The registry entry of a bridge.
pub fn backend(name: &str) -> Option<&'static BackendEntry> {
    BACKENDS.iter().find(|b| b.name == name)
}

/// Message of a bridge whose backend is not in this build.
pub const NOT_IMPLEMENTED: &str = "this bridge is not implemented in this build";

/// Stand-in for a vendor backend that has not landed: `connect` always fails (`error`).
struct Unimplemented {
    name: &'static str,
}

impl SdkBackend for Unimplemented {
    fn name(&self) -> &'static str {
        self.name
    }

    fn connect(&mut self) -> Result<()> {
        Err(Error::unsupported(NOT_IMPLEMENTED)
            .with_hint("Update Lightsmith; a later version adds this bridge."))
    }

    fn devices(&mut self) -> Result<Vec<BridgeDevice>> {
        Ok(Vec::new())
    }

    fn write(&mut self, _key: &str, _colors: &[Rgb]) -> Result<()> {
        Err(Error::unsupported(NOT_IMPLEMENTED))
    }

    fn release(&mut self, _key: &str) -> Result<()> {
        Ok(())
    }

    fn disconnect(&mut self) {}
}

pub use loopback::{GRID_KEY, STRIP_KEY, STRIP_LEDS};

#[cfg(test)]
mod tests {
    use lightsmith_proto::bridge::BridgeState;

    use super::*;
    use crate::sdk::spec::{BRIDGES, specs};

    #[test]
    fn every_bridge_has_an_entry() {
        for s in specs(true) {
            assert!(backend(s.name).is_some(), "{}", s.name);
        }
        assert_eq!(BACKENDS.len(), BRIDGES.len() + 1);
        assert!(backend("loopback").is_some_and(BackendEntry::implemented));
    }

    #[test]
    fn stubs_report_error() {
        for entry in BACKENDS.iter().filter(|b| !b.implemented()) {
            let mut b = entry.make(&BackendOptions::default());
            assert_eq!(b.name(), entry.name);
            let e = b.connect().expect_err("stub");
            assert_eq!(e.message(), NOT_IMPLEMENTED);
            assert_eq!(BridgeState::from_reason(e.reason()), BridgeState::Error);
            b.disconnect();
        }
    }
}
