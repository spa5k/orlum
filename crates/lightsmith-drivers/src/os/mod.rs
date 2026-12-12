// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! The `os` bus (add-device-capabilities design D10): devices read from the operating system
//! or a vendor library instead of a device protocol. Everything here is **read-only**: no
//! device on this bus accepts frames, modes or property writes.
//!
//! - `os:0000:0000:host` ("This PC", kind `system`): processor and memory load.
//! - `os:10de:<pid4>:gpu<n>` (kind `gpu`): NVIDIA readings through the system's `nvml.dll`,
//!   loaded at run time from System32 (the vendor-library rule in `openspec/config.yaml`).

mod host;
mod nvml;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use lightsmith_core::{DeviceId, Error, Result};

use crate::{Bus, Candidate, Detector, Device};

/// Floor for the sensor poll interval.
pub const MIN_INTERVAL: Duration = Duration::from_millis(1000);
/// Default sensor poll interval (`[sensors] interval_ms`).
pub const DEFAULT_INTERVAL: Duration = Duration::from_millis(2000);

/// Configuration of the `os` bus (from `[sensors]`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OsConfig {
    /// Look for NVIDIA GPUs through NVML.
    pub nvml: bool,
    /// Poll interval for sensor readings (at least [`MIN_INTERVAL`]).
    pub interval: Duration,
}

impl Default for OsConfig {
    fn default() -> Self {
        Self {
            nvml: true,
            interval: DEFAULT_INTERVAL,
        }
    }
}

/// What an `os` candidate is.
#[derive(Debug, Clone)]
pub enum OsTarget {
    Host,
    /// NVML device index and PCI device id.
    NvidiaGpu {
        index: u32,
        pci_device: u16,
    },
}

/// Candidate produced by [`OsBus::scan`].
#[derive(Debug, Clone)]
pub struct OsCandidate {
    pub id: DeviceId,
    pub target: OsTarget,
    interval: Duration,
    nvml: Option<Arc<nvml::Nvml>>,
}

impl OsCandidate {
    /// Human-readable candidate location string.
    pub fn label(&self) -> String {
        self.id.to_string()
    }
}

/// The `os` bus.
pub struct OsBus {
    config: OsConfig,
    /// `None` until first use; `Some(None)` when NVML is unavailable.
    nvml: Mutex<Option<Option<Arc<nvml::Nvml>>>>,
}

impl OsBus {
    pub fn new(mut config: OsConfig) -> Self {
        config.interval = config.interval.max(MIN_INTERVAL);
        Self {
            config,
            nvml: Mutex::new(None),
        }
    }

    fn nvml(&self) -> Option<Arc<nvml::Nvml>> {
        if !self.config.nvml {
            return None;
        }
        let mut guard = self.nvml.lock().unwrap_or_else(|e| e.into_inner());
        guard
            .get_or_insert_with(|| match nvml::Nvml::load() {
                Ok(n) => {
                    tracing::info!(bus = "os", driver = "nvml", "NVIDIA management library loaded");
                    Some(Arc::new(n))
                }
                Err(e) => {
                    // Not a user-facing problem: machines without an NVIDIA driver have no GPU
                    // device (system-sensors spec, "Library missing").
                    tracing::info!(bus = "os", driver = "nvml", error = %e, "no NVIDIA GPU readings");
                    None
                }
            })
            .clone()
    }
}

impl Bus for OsBus {
    fn name(&self) -> &'static str {
        "os"
    }

    fn scan(&self) -> Result<Vec<Candidate>> {
        let mut out = vec![Candidate::Os(OsCandidate {
            id: DeviceId::new("os", 0x0000, 0x0000, "host")?,
            target: OsTarget::Host,
            interval: self.config.interval,
            nvml: None,
        })];
        if let Some(nvml) = self.nvml() {
            match nvml.gpus() {
                Ok(gpus) => {
                    for (index, pci_device) in gpus {
                        out.push(Candidate::Os(OsCandidate {
                            id: DeviceId::new("os", 0x10de, pci_device, format!("gpu{index}"))?,
                            target: OsTarget::NvidiaGpu { index, pci_device },
                            interval: self.config.interval,
                            nvml: Some(Arc::clone(&nvml)),
                        }));
                    }
                }
                Err(e) => {
                    tracing::info!(bus = "os", driver = "nvml", error = %e, "NVML GPU enumeration failed")
                }
            }
        }
        Ok(out)
    }

    fn detectors(&self) -> &'static [&'static dyn Detector] {
        DETECTORS
    }
}

struct HostDetector;

impl Detector for HostDetector {
    fn name(&self) -> &'static str {
        "host"
    }

    fn matches(&self, c: &Candidate) -> bool {
        matches!(
            c,
            Candidate::Os(OsCandidate {
                target: OsTarget::Host,
                ..
            })
        )
    }

    fn identify(&self, c: &Candidate) -> Option<DeviceId> {
        os_id(c)
    }

    fn open(&self, c: &Candidate) -> Result<Box<dyn Device>> {
        let oc = os_candidate(c)?;
        Ok(Box::new(host::HostDevice::open(
            oc.id.clone(),
            oc.interval,
        )?))
    }
}

struct NvmlDetector;

impl Detector for NvmlDetector {
    fn name(&self) -> &'static str {
        "nvml"
    }

    fn matches(&self, c: &Candidate) -> bool {
        matches!(
            c,
            Candidate::Os(OsCandidate {
                target: OsTarget::NvidiaGpu { .. },
                ..
            })
        )
    }

    fn identify(&self, c: &Candidate) -> Option<DeviceId> {
        os_id(c)
    }

    fn open(&self, c: &Candidate) -> Result<Box<dyn Device>> {
        let oc = os_candidate(c)?;
        let (OsTarget::NvidiaGpu { index, .. }, Some(lib)) = (&oc.target, &oc.nvml) else {
            return Err(Error::unsupported("not an NVML candidate"));
        };
        Ok(Box::new(nvml::GpuDevice::open(
            Arc::clone(lib),
            oc.id.clone(),
            *index,
            oc.interval,
        )?))
    }
}

fn os_id(c: &Candidate) -> Option<DeviceId> {
    #[allow(unreachable_patterns)]
    match c {
        Candidate::Os(oc) => Some(oc.id.clone()),
        _ => None,
    }
}

fn os_candidate(c: &Candidate) -> Result<&OsCandidate> {
    #[allow(unreachable_patterns)]
    match c {
        Candidate::Os(oc) => Ok(oc),
        _ => Err(Error::unsupported(
            "the os detectors only open os candidates",
        )),
    }
}

/// Error for any lighting call on a read-only `os` device.
fn read_only(id: &DeviceId) -> Error {
    Error::unsupported(format!("device '{id}' is a read-only sensor device"))
        .with_hint("Devices on the os bus have no lights and accept no writes.")
}

static HOST_DETECTOR: HostDetector = HostDetector;
static NVML_DETECTOR: NvmlDetector = NvmlDetector;

/// Static detector table for [`OsBus`].
pub static DETECTORS: &[&dyn Detector] = &[&HOST_DETECTOR, &NVML_DETECTOR];
