// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! The `os` bus (add-device-capabilities design D10): devices read from the operating system
//! or a vendor library instead of a device protocol. The sensors are **read-only**; the only
//! writes are GPU illumination frames from the experimental `nvapi_illum` driver.
//!
//! - `os:0000:0000:host` ("This PC", kind `system`): processor and memory load.
//! - `os:10de:<pid4>:gpu<n>` (kind `gpu`): NVIDIA readings through the system's `nvml.dll`,
//!   loaded at run time from System32 (the vendor-library rule in `openspec/config.yaml`).
//!   With `[sensors] nvapi = true` and `nvapi_illum` allowed by `[drivers]`, also the board
//!   partner and the illumination zones through `nvapi64.dll` (add-broad-device-support D8).

mod host;
mod nvapi;
mod nvml;

pub use nvapi::{NvapiGpuReport, probe as nvapi_probe};

use std::sync::{Arc, Mutex};
use std::time::Duration;

use lightsmith_core::{DeviceId, Error, Result};

use crate::{Bus, Candidate, Detector, Device, DriverGate, Stability};

/// Floor for the sensor poll interval.
pub const MIN_INTERVAL: Duration = Duration::from_millis(1000);
/// Default sensor poll interval (`[sensors] interval_ms`).
pub const DEFAULT_INTERVAL: Duration = Duration::from_millis(2000);

/// Configuration of the `os` bus (from `[sensors]`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OsConfig {
    /// Look for NVIDIA GPUs through NVML.
    pub nvml: bool,
    /// Look for NVIDIA illumination zones and the board partner through NVAPI. Used only when
    /// the bus's gate also allows the experimental `nvapi_illum` driver.
    pub nvapi: bool,
    /// Poll interval for sensor readings (at least [`MIN_INTERVAL`]).
    pub interval: Duration,
}

impl Default for OsConfig {
    fn default() -> Self {
        Self {
            nvml: true,
            nvapi: true,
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
    nvapi: Option<Arc<nvapi::NvApi>>,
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
    /// Decides whether the experimental `nvapi_illum` driver may load NVAPI.
    gate: DriverGate,
    /// `None` until first use; `Some(None)` when NVML is unavailable.
    nvml: Mutex<Option<Option<Arc<nvml::Nvml>>>>,
    /// `None` until first use; `Some(None)` when NVAPI is off or unavailable.
    nvapi: Mutex<Option<Option<Arc<nvapi::NvApi>>>>,
}

/// Whether NVAPI (`nvapi_illum`) may be loaded: `[sensors] nvapi` and the driver gate.
fn nvapi_allowed(config: &OsConfig, gate: &DriverGate) -> bool {
    config.nvapi && gate.allows_named(nvapi::DRIVER, Stability::Experimental)
}

impl OsBus {
    /// A bus with the default gate (verified drivers only, so no NVAPI).
    pub fn new(mut config: OsConfig) -> Self {
        config.interval = config.interval.max(MIN_INTERVAL);
        Self {
            config,
            gate: DriverGate::default(),
            nvml: Mutex::new(None),
            nvapi: Mutex::new(None),
        }
    }

    /// Use `gate` (the `[drivers]` section) for the experimental `nvapi_illum` driver.
    pub fn with_gate(mut self, gate: DriverGate) -> Self {
        self.gate = gate;
        self
    }

    fn nvapi(&self) -> Option<Arc<nvapi::NvApi>> {
        if !nvapi_allowed(&self.config, &self.gate) {
            return None;
        }
        let mut guard = self.nvapi.lock().unwrap_or_else(|e| e.into_inner());
        guard
            .get_or_insert_with(|| match nvapi::NvApi::load() {
                Ok(n) => {
                    tracing::info!(bus = "os", driver = nvapi::DRIVER, "NVAPI loaded");
                    Some(Arc::new(n))
                }
                Err(e) => {
                    tracing::info!(bus = "os", driver = nvapi::DRIVER, error = %e, "no NVAPI; GPU lighting unavailable");
                    None
                }
            })
            .clone()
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
            nvapi: None,
        })];
        if let Some(nvml) = self.nvml() {
            match nvml.gpus() {
                Ok(gpus) => {
                    // Loaded (once) only when there is an NVIDIA GPU and the driver is on.
                    let nvapi = if gpus.is_empty() { None } else { self.nvapi() };
                    for (index, pci_device) in gpus {
                        out.push(Candidate::Os(OsCandidate {
                            id: DeviceId::new("os", 0x10de, pci_device, format!("gpu{index}"))?,
                            target: OsTarget::NvidiaGpu { index, pci_device },
                            interval: self.config.interval,
                            nvml: Some(Arc::clone(&nvml)),
                            nvapi: nvapi.clone(),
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
            oc.nvapi.clone(),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nvapi_needs_the_setting_and_the_gate() {
        let on = OsConfig::default();
        let off = OsConfig {
            nvapi: false,
            ..OsConfig::default()
        };
        let enabled = DriverGate {
            enable: ["nvapi_illum".to_owned()].into(),
            ..DriverGate::default()
        };
        // Default gate: verified drivers only, so the GPU stays a sensors-only device and
        // nvapi64.dll is never loaded.
        assert!(!nvapi_allowed(&on, &DriverGate::default()));
        assert!(nvapi_allowed(&on, &enabled));
        assert!(nvapi_allowed(&on, &DriverGate::allow_all()));
        assert!(!nvapi_allowed(&off, &enabled));
        let disabled = DriverGate {
            disable: ["nvapi_illum".to_owned()].into(),
            ..DriverGate::allow_all()
        };
        assert!(!nvapi_allowed(&on, &disabled));
        // `OsBus::new` alone never loads NVAPI.
        assert!(OsBus::new(on).nvapi().is_none());
    }
}
