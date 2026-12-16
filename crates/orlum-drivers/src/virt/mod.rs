// SPDX-License-Identifier: GPL-3.0-or-later
//! Virtual bus, detector, configuration, and recording driver.

mod config;
mod device;
mod layout;
mod props;
mod recording;

use std::time::Duration;

use orlum_core::{DeviceId, Error, Result};

use crate::{Bus, Candidate, Detector, Device};

pub use config::{
    DEFAULT_MIN_FRAME_INTERVAL_MS, KeyboardLayout, STRIP_DEFAULT_LEDS, STRIP_MAX_LEDS,
    STRIP_MIN_LEDS, VirtualConfig, VirtualDeviceSpec, VirtualFault, VirtualKind,
};
pub use device::VirtualDevice;
pub use recording::{
    MAX_RECORDED_EVENTS, RecordedEvent, RecordedFrame, Recording, clear_recordings, recording,
};

/// Candidate produced by [`VirtualBus::scan`].
#[derive(Debug, Clone)]
pub struct VirtualCandidate {
    pub id: DeviceId,
    pub serial: String,
    pub ordinal: usize,
    pub spec: VirtualDeviceSpec,
}

impl VirtualCandidate {
    /// Human-readable candidate location string.
    pub fn label(&self) -> String {
        self.id.to_string()
    }
}

/// Bus that enumerates configured virtual devices deterministically on every scan.
#[derive(Debug, Clone)]
pub struct VirtualBus {
    config: VirtualConfig,
}

impl VirtualBus {
    /// Construct a virtual bus from `config`.
    pub fn new(config: VirtualConfig) -> Self {
        Self { config }
    }

    /// Access the virtual bus configuration.
    pub fn config(&self) -> &VirtualConfig {
        &self.config
    }
}

impl Bus for VirtualBus {
    fn name(&self) -> &'static str {
        "virtual"
    }

    fn scan(&self) -> Result<Vec<Candidate>> {
        if !self.config.enabled {
            return Ok(Vec::new());
        }

        self.config.validate()?;
        let specs = self.config.effective_devices();
        let mut kind_ordinals = config::KindOrdinals::default();
        let mut candidates = Vec::with_capacity(specs.len());

        for spec in specs {
            let ordinal = kind_ordinals.next(spec.kind);
            let serial = spec
                .serial
                .clone()
                .unwrap_or_else(|| format!("{}{ordinal}", spec.kind.serial_prefix()));
            let id = DeviceId::new("virtual", 0x0000, spec.kind.pid(), &serial)?;
            candidates.push(Candidate::Virtual(VirtualCandidate {
                id,
                serial,
                ordinal,
                spec,
            }));
        }

        Ok(candidates)
    }

    fn detectors(&self) -> &'static [&'static dyn Detector] {
        DETECTORS
    }
}

struct VirtualDetector;

impl Detector for VirtualDetector {
    fn name(&self) -> &'static str {
        "virtual"
    }

    fn matches(&self, c: &Candidate) -> bool {
        matches!(c, Candidate::Virtual(_))
    }

    fn identify(&self, c: &Candidate) -> Option<DeviceId> {
        #[allow(unreachable_patterns)]
        match c {
            Candidate::Virtual(vc) => Some(vc.id.clone()),
            _ => None,
        }
    }

    fn open(&self, c: &Candidate) -> Result<Box<dyn Device>> {
        #[allow(unreachable_patterns)]
        #[expect(
            clippy::manual_let_else,
            reason = "a virtual-only build has `Candidate::Virtual` as its sole variant, where `let ... else` would be an irrefutable pattern"
        )]
        let vc = match c {
            Candidate::Virtual(vc) => vc,
            _ => {
                return Err(Error::unsupported(
                    "virtual detector only opens virtual candidates",
                ));
            }
        };

        if vc.spec.open_delay_ms > 0 {
            std::thread::sleep(Duration::from_millis(vc.spec.open_delay_ms));
        }

        if vc.spec.fault == Some(VirtualFault::OpenFails) {
            return Err(Error::device_io(format!(
                "injected open failure on virtual device '{}'",
                vc.id
            )));
        }

        let info =
            layout::build_device_info(vc.id.clone(), vc.serial.clone(), vc.ordinal, &vc.spec)?;
        let recorder = recording::register_device(&info.id);
        let device = VirtualDevice::new(
            info,
            vc.spec.kind,
            vc.spec.write_latency_ms,
            vc.spec.fault,
            recorder,
        )
        .with_experimental(vc.spec.experimental);

        Ok(Box::new(device))
    }
}

static VIRTUAL_DETECTOR: VirtualDetector = VirtualDetector;

/// Static detector table for [`VirtualBus`].
pub static DETECTORS: &[&dyn Detector] = &[&VIRTUAL_DETECTOR];
