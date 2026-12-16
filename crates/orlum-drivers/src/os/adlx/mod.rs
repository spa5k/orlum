// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! AMD graphics cards through AMD's ADLX library (experimental driver `adlx`). Protocol notes:
//! docs/protocols/amd-adlx.md.
//!
//! `amdadlx64.dll` ships with the AMD display driver in System32. It is loaded at run time with
//! `LOAD_LIBRARY_SEARCH_SYSTEM32` (never from the working or program directory) and only when
//! `[sensors] adlx = true` and `[drivers]` allows `adlx` or a GPU I2C lighting driver
//! ([`allowed`]). Nothing AMD-owned is redistributed.
//!
//! What is used: GPU enumeration and identity (`IADLXSystem::GetGPUs`, `IADLXGPU`), the
//! current GPU metrics (temperature, load, fan speed; read-only), and the GPU's I2C interface
//! (`IADLXSystem::GetI2C`, `IADLXI2C`) as an [`I2cBus`] for the lighting protocols in
//! `gpu_i2c`. No tuning, fan, power or display setting is ever changed. Every interface
//! pointer ADLX returns is reference counted and released exactly once ([`Drop`] of its
//! owner), always before `ADLXTerminate`.
//!
//! The `#[repr(C)]` declarations in [`ffi`] are facts re-typed from AMD's public ADLX SDK
//! headers (<https://github.com/GPUOpen-LibrariesAndSDKs/ADLX>, MIT licence, Copyright
//! Advanced Micro Devices, Inc.): `SDK/Include/ADLX.h`, `ADLXDefines.h`, `ISystem.h`,
//! `II2C.h` and `IPerformanceMonitoring.h` at commit
//! `58f816d5e2d362cdd8ab6962bda0d16d0705d79f` (SDK 2.0.0.125). Every vtable prefix used here
//! is identical in tag `v1.0` (SDK 1.0.5.30), which is the version passed to
//! `ADLXInitialize`. No SDK code is copied. The SDK's licence notice:
//!
//! > Copyright Advanced Micro Devices, Inc. All rights reserved.
//! >
//! > Permission is hereby granted, free of charge, to any person obtaining a copy of this
//! > software and associated documentation files (the "Software"), to deal in the Software
//! > without restriction, including without limitation the rights to use, copy, modify, merge,
//! > publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons
//! > to whom the Software is furnished to do so, subject to the following conditions:
//! >
//! > The above copyright notice and this permission notice shall be included in all copies or
//! > substantial portions of the Software.
//! >
//! > THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED,
//! > INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR
//! > PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE
//! > FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR
//! > OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
//! > DEALINGS IN THE SOFTWARE.

use std::sync::Arc;
use std::time::Duration;

use orlum_core::property::ids;
use orlum_core::{
    DeviceId, DeviceInfo, DeviceKind, Error, ModeSettings, ParamValue, PropertyGroup, PropertySpec,
    PropertyUnit, Result,
};

use self::ffi::*;
use crate::gpu_i2c::{self, CardMatch, GpuI2cDriver, GpuLighting, PciIds};
use crate::i2c::ReadOnly;
use crate::{Device, DriverGate, Frame, Stability, check_frame_len};

/// Driver name used with the `[drivers]` gate.
pub(super) const DRIVER: &str = "adlx";

/// I2C clock used for every transfer (kHz), the value AMD's ADL I2C users pass.
pub(super) const I2C_SPEED_KHZ: i32 = 100;

/// Largest single transfer Orlum sends through ADLX (an Orlum limit; the SDK
/// documents none).
pub(super) const MAX_TRANSFER: usize = 128;

mod api;
#[allow(non_camel_case_types, clippy::upper_case_acronyms, dead_code)]
pub(crate) mod ffi;
mod probe;
mod tables;
#[cfg(test)]
mod tests;

pub(super) use self::api::{Adlx, AdlxGpu};
pub use self::probe::{AdlxGpuReport, AdlxReport, ProbeRead, probe};
pub use self::tables::{line_name, parse_line};

/// Whether `amdadlx64.dll` may be loaded: `[sensors] adlx` and a `[drivers]` gate that allows
/// the experimental `adlx` driver or any GPU I2C lighting driver. `disable = ["adlx"]` wins.
pub(super) fn allowed(config_adlx: bool, gate: &DriverGate) -> bool {
    config_adlx
        && !gate.disable.contains(DRIVER)
        && (gate.allows_named(DRIVER, Stability::Experimental)
            || gpu_i2c::DRIVERS
                .iter()
                .any(|d| gate.allows_named(d.name, d.stability)))
}

/// The lighting driver for a card, if its table lists the card and the gate allows it; `Err`
/// is the driver that claims the card but is switched off. Pure: no bus access.
pub(super) fn lighting_for(
    pci: PciIds,
    gate: &DriverGate,
) -> std::result::Result<Option<(&'static GpuI2cDriver, CardMatch)>, &'static GpuI2cDriver> {
    match gpu_i2c::claim(&pci) {
        Some((d, m)) if gate.allows_named(d.name, d.stability) => Ok(Some((d, m))),
        Some((d, _)) => Err(d),
        None => Ok(None),
    }
}

/// Lighting driver chosen at scan time (pure PCI match plus the gate; no bus access).
#[derive(Debug, Clone, Copy)]
pub(super) struct LightingClaim {
    pub driver: &'static GpuI2cDriver,
    pub card: CardMatch,
}

/// Ask ADLX for the I2C interface and hand it to the claimed driver: `IsSupported` for the
/// documented address, the driver's read-only identification, then `open` (which writes
/// nothing). Never fails: the GPU device is published without lighting instead.
fn attach_lighting(
    gpu: &Arc<AdlxGpu>,
    id: &DeviceId,
    claim: LightingClaim,
) -> Option<Box<dyn GpuLighting>> {
    let driver = claim.driver.name;
    let note = |what: &str, e: &Error| {
        tracing::info!(device_id = %id, bus = "os", driver, error = %e, "{what}; no GPU lighting");
    };
    let mut i2c = match gpu.i2c(I2C_LINE_OEM) {
        Ok(b) => b,
        Err(e) => {
            note("no ADLX I2C interface", &e);
            return None;
        }
    };
    match i2c.is_supported(claim.card.address) {
        Ok(true) => {}
        Ok(false) => {
            tracing::info!(
                device_id = %id,
                bus = "os",
                driver,
                address = claim.card.address,
                "ADLX reports this I2C address as not supported; no GPU lighting"
            );
            return None;
        }
        Err(e) => {
            note("ADLX I2C support query failed", &e);
            return None;
        }
    }
    if let Err(e) = (claim.driver.identify)(&mut ReadOnly(&mut i2c), &claim.card) {
        note("lighting controller did not answer", &e);
        return None;
    }
    match (claim.driver.open)(Box::new(i2c), &claim.card) {
        Ok(l) => {
            tracing::info!(device_id = %id, bus = "os", driver, board = claim.card.board, "GPU lighting attached");
            Some(l)
        }
        Err(e) => {
            note("lighting driver failed to open", &e);
            None
        }
    }
}

/// One AMD GPU: identity, read-only metrics and, when a lighting driver is allowed and its
/// controller answers, the card's lighting.
pub(super) struct AmdGpuDevice {
    gpu: Arc<AdlxGpu>,
    info: DeviceInfo,
    interval: Duration,
    lighting: Option<(&'static str, Box<dyn GpuLighting>)>,
    switched_off: Option<&'static str>,
}

impl AmdGpuDevice {
    pub(super) fn open(
        gpu: Arc<AdlxGpu>,
        id: DeviceId,
        interval: Duration,
        claim: Option<LightingClaim>,
        switched_off: Option<&'static str>,
    ) -> Result<Self> {
        let index = gpu.info.index;
        let model = gpu.info.pci.map(|p| {
            super::nvapi::partner_model(
                (u32::from(p.subsystem_device) << 16) | u32::from(p.subsystem_vendor),
            )
        });
        let lighting =
            claim.and_then(|c| attach_lighting(&gpu, &id, c).map(|l| (c.driver.name, l)));
        let layout = lighting.as_ref().map(|(_, l)| l.layout());

        // Publish only the readings this card answers (system-sensors spec).
        let mut properties = Vec::new();
        if let Ok(m) = gpu.metrics() {
            if m.temperature.is_some() {
                properties.push(
                    PropertySpec::number(
                        &ids::temp("gpu"),
                        PropertyGroup::Sensors,
                        "Graphics temperature",
                        0.0,
                        125.0,
                    )
                    .with_unit(PropertyUnit::Celsius)
                    .volatile(),
                );
            }
            if m.load.is_some() {
                properties.push(
                    PropertySpec::number(
                        &ids::load("gpu"),
                        PropertyGroup::Sensors,
                        "Graphics load",
                        0.0,
                        100.0,
                    )
                    .with_unit(PropertyUnit::Percent)
                    .volatile(),
                );
            }
            if m.fan_rpm.is_some() {
                properties.push(
                    PropertySpec::number(
                        &ids::fan_rpm(1),
                        PropertyGroup::Fans,
                        "Fan 1",
                        0.0,
                        10000.0,
                    )
                    .with_unit(PropertyUnit::Rpm)
                    .volatile(),
                );
            }
        }

        let name = gpu
            .info
            .name
            .clone()
            .unwrap_or_else(|| format!("AMD GPU {index}"));
        let info = DeviceInfo::new(
            id,
            DeviceKind::Gpu,
            "AMD",
            name,
            format!("ADLX GPU {index}"),
        )
        .with_zones(layout.as_ref().map_or_default(|l| l.zones.clone()))
        .with_modes(layout.as_ref().map_or_default(|l| l.modes.clone()))
        .with_caps(layout.as_ref().map_or_default(|l| l.caps))
        .with_min_frame_interval(
            layout
                .as_ref()
                .map_or(Duration::from_secs(1), |l| l.min_frame_interval),
        )
        .with_model(model)
        .with_firmware_version(
            gpu.info
                .vbios_version
                .as_ref()
                .map(|v| format!("VBIOS {v}")),
        )
        .with_properties(properties);
        info.validate()?;
        Ok(Self {
            gpu,
            info,
            interval,
            lighting,
            switched_off,
        })
    }
}

impl Device for AmdGpuDevice {
    fn experimental(&self) -> bool {
        self.lighting.is_some()
    }

    fn lighting_driver(&self) -> Option<(&'static str, bool)> {
        match &self.lighting {
            Some((name, _)) => Some((name, true)),
            None => self.switched_off.map(|name| (name, false)),
        }
    }

    fn info(&self) -> &DeviceInfo {
        &self.info
    }

    fn set_mode(&mut self, index: usize, settings: &ModeSettings) -> Result<()> {
        let Some((driver, lighting)) = self.lighting.as_mut() else {
            return Err(super::read_only(&self.info.id));
        };
        let mode = self.info.modes.get(index).ok_or_else(|| {
            Error::not_found(format!(
                "mode index {index} not found on device '{}'",
                self.info.id
            ))
        })?;
        mode.params.validate(settings)?;
        lighting.set_mode(index, settings).inspect_err(|e| {
            tracing::debug!(device_id = %self.info.id, bus = "os", driver = *driver, error = %e, "GPU lighting mode write failed");
        })
    }

    fn write_frame(&mut self, frame: Frame<'_>) -> Result<()> {
        let Some((driver, lighting)) = self.lighting.as_mut() else {
            return Err(super::read_only(&self.info.id));
        };
        check_frame_len(&self.info, &frame)?;
        let Frame::Rgb(colors) = frame else {
            return Err(Error::invalid_params("GPU lighting takes RGB frames"));
        };
        lighting.write_colors(colors).inspect_err(|e| {
            tracing::debug!(device_id = %self.info.id, bus = "os", driver = *driver, error = %e, "GPU lighting write failed");
        })
    }

    fn read_properties(&mut self, ids: &[&str]) -> Result<Vec<(String, ParamValue)>> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let m = match self.gpu.metrics() {
            Ok(m) => m,
            Err(e) => {
                tracing::debug!(device_id = %self.info.id, bus = "os", driver = DRIVER, error = %e, "GPU metrics read failed");
                return Err(e);
            }
        };
        Ok(ids
            .iter()
            .filter_map(|&id| {
                let v = match id {
                    "temp.gpu" => m.temperature,
                    "load.gpu" => m.load,
                    "fan.1.rpm" => m.fan_rpm,
                    _ => None,
                }?;
                Some((id.to_owned(), ParamValue::Number(v)))
            })
            .collect())
    }

    fn property_poll_interval(&self) -> Option<Duration> {
        (!self.info.properties.is_empty()).then_some(self.interval)
    }

    fn close(&mut self) -> Result<()> {
        Ok(())
    }
}
