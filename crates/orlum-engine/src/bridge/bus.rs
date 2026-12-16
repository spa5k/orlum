// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! The `sdk` bus: the devices the bridge host offers, as the engine scans them (design D3).

use std::sync::Arc;

use orlum_core::Result;
use orlum_drivers::sdk::{BUS, proxy::DETECTORS};
use orlum_drivers::{Bus, Candidate, Detector, DriverGate};

use super::hub::Hub;

pub(crate) struct SdkBus {
    pub hub: Arc<Hub>,
    /// The gate at start: the hub settles the bridges then (see `needs_restart`).
    pub gate: Arc<DriverGate>,
}

impl Bus for SdkBus {
    fn name(&self) -> &'static str {
        BUS
    }

    fn scan(&self) -> Result<Vec<Candidate>> {
        Ok(self.hub.candidates())
    }

    fn detectors(&self) -> &'static [&'static dyn Detector] {
        DETECTORS
    }

    fn gate(&self) -> Arc<DriverGate> {
        Arc::clone(&self.gate)
    }
}
