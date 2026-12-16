// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
// Ported from NVIDIA NVAPI SDK: nvapi.h, nvapi_lite_common.h, nvapi_interface.h @ 51e5aae4bc40c3ccd3fb7d4dfd94256e7bfc496e (upstream MIT)
// Copyright (c) 2019-2026 NVIDIA CORPORATION & AFFILIATES. All rights reserved.
//! NVIDIA GPU illumination zones and board partner through NVAPI (add-broad-device-support
//! design D8). Experimental driver name: `nvapi_illum`.
//!
//! Protocol notes: docs/protocols/gpu-lighting.md
//!
//! `nvapi64.dll` ships with the NVIDIA display driver in System32. It is loaded at run time with
//! `LOAD_LIBRARY_SEARCH_SYSTEM32`, and every function is resolved by its id through the DLL's
//! only export, `nvapi_QueryInterface`. Only these functions are resolved: initialise/unload,
//! GPU enumeration, name, PCI identifiers and bus, illumination device and zone info, zone
//! control get/set, and the plain I2C write/read used by GPU I2C lighting drivers (`i2c.rs`,
//! called only by an enabled I2C driver such as `gigabyte_gpu`, never by `nvapi_illum`).
//! Zone writes use the manual control mode on the *active* settings
//! (`bDefault = 0`); the card's power-on default is never written, and the illumination
//! *device* control (sync) setter is not resolved at all.
//!
//! The `#[repr(C)]` declarations in [`ffi`] are a translation of declarations in NVIDIA's
//! public NVAPI SDK headers (<https://github.com/NVIDIA/nvapi>), used under the MIT licence:
//!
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

use orlum_core::{Result, Rgb};

use self::zones::apply_frame;

mod api;
/// Declarations matching NVIDIA's NVAPI SDK headers (see the module docs).
#[allow(dead_code)]
pub(super) mod ffi;
pub(super) mod i2c;
mod probe;
#[cfg(test)]
mod tests;
mod zones;

use self::api::nvapi_err;
pub(super) use self::api::{GpuHandle, NvApi};
pub(super) use self::probe::{Board, probe_board};
pub use self::probe::{NvapiGpuReport, probe};
pub(super) use self::zones::{IllumZone, Lighting, lighting, partner_model};

/// Driver name used with the `[drivers]` gate.
pub(super) const DRIVER: &str = "nvapi_illum";

/// Frame interval floor for GPU illumination writes.
pub(super) const MIN_FRAME_INTERVAL: Duration = Duration::from_millis(100);

/// Writable illumination of one GPU.
pub(super) struct Illumination {
    pub(super) api: Arc<NvApi>,
    pub(super) gpu: GpuHandle,
    pub(super) zones: Vec<IllumZone>,
    pub(super) last: Option<Vec<Rgb>>,
}

impl Illumination {
    pub(super) fn zones(&self) -> &[IllumZone] {
        &self.zones
    }

    /// Read-modify-write one colour per exposed zone. Identical frames are skipped.
    pub(super) fn write(&mut self, colors: &[Rgb]) -> Result<()> {
        if self.last.as_deref() == Some(colors) {
            return Ok(());
        }
        let mut ctrl = self.api.illum_zones_control(self.gpu)?;
        apply_frame(&mut ctrl, &self.zones, colors)?;
        self.api.set_illum_zones_control(self.gpu, &mut ctrl)?;
        self.last = Some(colors.to_vec());
        Ok(())
    }
}
