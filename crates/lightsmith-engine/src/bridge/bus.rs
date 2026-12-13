// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! The `sdk` bus: the devices the bridge host offers, as the engine scans them (design D3).

use std::sync::Arc;

use lightsmith_core::Result;
use lightsmith_drivers::sdk::{BUS, proxy::DETECTORS};
use lightsmith_drivers::{Bus, Candidate, Detector, DriverGate};

use super::hub::Hub;

pub(crate) struct SdkBus {
    pub hub: Arc<Hub>,
    pub gate: DriverGate,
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

    fn gate(&self) -> &DriverGate {
        &self.gate
    }
}
