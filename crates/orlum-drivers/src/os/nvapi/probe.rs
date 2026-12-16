// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
// Ported from NVIDIA NVAPI SDK: nvapi.h, nvapi_lite_common.h, nvapi_interface.h @ 51e5aae4bc40c3ccd3fb7d4dfd94256e7bfc496e (upstream MIT)
// Copyright (c) 2019-2026 NVIDIA CORPORATION & AFFILIATES. All rights reserved.
//! Detection: match the NVML GPU to its NVAPI GPU, and the read-only probe report.

use std::sync::Arc;

use orlum_core::{DeviceId, Result};

use super::api::{GpuHandle, NvApi};
use super::ffi::*;
use super::zones::{partner_model, retain_controllable, zones_from_control, zones_from_info};
use super::{DRIVER, Illumination};

/// What NVAPI adds to an NVML GPU device.
#[derive(Default)]
pub(in crate::os) struct Board {
    /// `"<Partner> <svid>:<ssid>"` from the PCI subsystem id.
    pub model: Option<String>,
    /// Present only when the GPU reports at least one controllable zone.
    pub illumination: Option<Illumination>,
    /// The matching NVAPI GPU and its enumeration index (for I2C drivers).
    pub gpu: Option<(GpuHandle, usize)>,
}

/// Find the NVAPI GPU on NVML's PCI bus `bus` and read its partner and, with `illum` (the
/// `nvapi_illum` driver allowed), its illumination zones. Never fails: a missing GPU or failed
/// query leaves the device exactly as NVML describes it.
pub(in crate::os) fn probe_board(api: &Arc<NvApi>, bus: u32, id: &DeviceId, illum: bool) -> Board {
    let (gpu, gpu_index) = match api.gpu_on_bus(bus) {
        Ok(Some(found)) => found,
        Ok(None) => {
            tracing::info!(device_id = %id, bus = "os", driver = DRIVER, pci_bus = bus, "no NVAPI GPU on this PCI bus");
            return Board::default();
        }
        Err(e) => {
            tracing::info!(device_id = %id, bus = "os", driver = DRIVER, error = %e, "NVAPI GPU enumeration failed");
            return Board::default();
        }
    };
    let model = api
        .pci_identifiers(gpu)
        .map(|p| partner_model(p.subsystem_id))
        .map_err(|e| {
            tracing::debug!(device_id = %id, bus = "os", driver = DRIVER, error = %e, "no PCI identifiers");
        })
        .ok();
    if !illum {
        return Board {
            model,
            illumination: None,
            gpu: Some((gpu, gpu_index)),
        };
    }
    let zones = match api.illum_zones_control(gpu) {
        Ok(ctrl) => {
            let mut zones = match api.illum_zones_info(gpu) {
                Ok(info) => zones_from_info(&info),
                Err(e) => {
                    tracing::debug!(device_id = %id, bus = "os", driver = DRIVER, error = %e, "zone info unavailable; using the control list");
                    zones_from_control(&ctrl)
                }
            };
            retain_controllable(&mut zones, &ctrl);
            zones
        }
        Err(e) => {
            // Card without illumination (spec "Card without controllable zones").
            tracing::info!(device_id = %id, bus = "os", driver = DRIVER, error = %e, "no GPU illumination zones");
            Vec::new()
        }
    };
    tracing::info!(device_id = %id, bus = "os", driver = DRIVER, zones = zones.len(), model = ?model, "NVAPI board probed");
    Board {
        model,
        illumination: (!zones.is_empty()).then(|| Illumination {
            api: Arc::clone(api),
            gpu,
            zones,
            last: None,
        }),
        gpu: Some((gpu, gpu_index)),
    }
}

/// Read-only report of one physical GPU for `examples/nvapi-probe.rs`.
#[derive(Debug, Clone)]
pub struct NvapiGpuReport {
    pub name: Option<String>,
    pub pci_bus: Option<u32>,
    /// `(device id word, subsystem id word, revision)` from `NvAPI_GPU_GetPCIIdentifiers`.
    pub pci_ids: Option<(u32, u32, u32)>,
    /// The `model` the GPU device would get.
    pub model: Option<String>,
    /// One line per illumination device, or the error.
    pub illum_devices: std::result::Result<Vec<String>, String>,
    /// One line per illumination zone (info and current control), or the error.
    pub illum_zones: std::result::Result<Vec<String>, String>,
    /// The single-LED zones the driver would expose, by name.
    pub exposed: Vec<String>,
}

fn zone_type_name(t: u32) -> &'static str {
    match t {
        NV_GPU_CLIENT_ILLUM_ZONE_TYPE_RGB => "RGB",
        NV_GPU_CLIENT_ILLUM_ZONE_TYPE_COLOR_FIXED => "colour-fixed",
        NV_GPU_CLIENT_ILLUM_ZONE_TYPE_RGBW => "RGBW",
        NV_GPU_CLIENT_ILLUM_ZONE_TYPE_SINGLE_COLOR => "single-colour",
        _ => "invalid",
    }
}

fn device_type_name(t: u32) -> &'static str {
    match t {
        NV_GPU_CLIENT_ILLUM_DEVICE_TYPE_MCUV10 => "MCU v1.0",
        NV_GPU_CLIENT_ILLUM_DEVICE_TYPE_GPIO_PWM_RGBW_V10 => "GPIO PWM RGBW v1.0",
        NV_GPU_CLIENT_ILLUM_DEVICE_TYPE_GPIO_PWM_SINGLE_COLOR_V10 => "GPIO PWM single colour v1.0",
        _ => "invalid",
    }
}

/// Describe a zone's current manual colour data (read-only).
fn describe_control(z: &NvGpuClientIllumZoneControlV1) -> String {
    let mode = match z.ctrl_mode {
        NV_GPU_CLIENT_ILLUM_CTRL_MODE_MANUAL => "manual",
        NV_GPU_CLIENT_ILLUM_CTRL_MODE_PIECEWISE_LINEAR => "piecewise linear",
        _ => "other",
    };
    // SAFETY: every union member is plain integers, so reading any member of the
    // zero-initialised, driver-filled struct is defined.
    let data = unsafe {
        match z.zone_type {
            NV_GPU_CLIENT_ILLUM_ZONE_TYPE_RGB => {
                let p = z.data.rgb.data.manual_rgb.rgb_params;
                format!(
                    "rgb {:02x}{:02x}{:02x} {}%",
                    p.color_r, p.color_g, p.color_b, p.brightness_pct
                )
            }
            NV_GPU_CLIENT_ILLUM_ZONE_TYPE_RGBW => {
                let p = z.data.rgbw.data.manual_rgbw.rgbw_params;
                format!(
                    "rgbw {:02x}{:02x}{:02x}{:02x} {}%",
                    p.color_r, p.color_g, p.color_b, p.color_w, p.brightness_pct
                )
            }
            NV_GPU_CLIENT_ILLUM_ZONE_TYPE_SINGLE_COLOR => format!(
                "{}%",
                z.data
                    .single_color
                    .data
                    .manual_single_color
                    .single_color_params
                    .brightness_pct
            ),
            NV_GPU_CLIENT_ILLUM_ZONE_TYPE_COLOR_FIXED => format!(
                "{}%",
                z.data
                    .color_fixed
                    .data
                    .manual_color_fixed
                    .color_fixed_params
                    .brightness_pct
            ),
            _ => String::new(),
        }
    };
    format!("mode {mode} {data}")
}

/// Load NVAPI and describe every physical GPU, read-only: enumeration, name, PCI ids, bus,
/// illumination devices and zones (info and current control). Never calls a set function.
pub fn probe() -> Result<Vec<NvapiGpuReport>> {
    let api = Arc::new(NvApi::load()?);
    let mut out = Vec::new();
    for gpu in api.gpus()? {
        let ids = api.pci_identifiers(gpu).ok();
        let illum_devices = api
            .illum_devices_info(gpu)
            .map(|p| {
                let n =
                    (p.num_illum_devices as usize).min(NV_GPU_CLIENT_ILLUM_DEVICE_NUM_DEVICES_MAX);
                p.devices[..n]
                    .iter()
                    .enumerate()
                    .map(|(i, d)| {
                        format!(
                            "device {i}: {} (control mode mask {:#x})",
                            device_type_name(d.device_type),
                            d.ctrl_mode_mask
                        )
                    })
                    .collect()
            })
            .map_err(|e| e.to_string());
        let info = api.illum_zones_info(gpu);
        let ctrl = api.illum_zones_control(gpu);
        let illum_zones = match (&info, &ctrl) {
            (Err(a), Err(b)) => Err(format!("{a}; {b}")),
            _ => {
                let n_info = info.as_ref().map_or(0, |i| i.num_illum_zones as usize);
                let n_ctrl = ctrl
                    .as_ref()
                    .map_or(0, |c| c.num_illum_zones_control as usize);
                let n = n_info
                    .max(n_ctrl)
                    .min(NV_GPU_CLIENT_ILLUM_ZONE_NUM_ZONES_MAX);
                Ok((0..n)
                    .map(|i| {
                        let mut line = format!("zone {i}:");
                        if let Ok(info) = &info
                            && i < n_info
                        {
                            let z = &info.zones[i];
                            line.push_str(&format!(
                                " {} at location {:#x} (illum device {}, provider {})",
                                zone_type_name(z.zone_type),
                                z.zone_location,
                                z.illum_device_idx,
                                z.prov_idx
                            ));
                        }
                        if let Ok(ctrl) = &ctrl
                            && i < n_ctrl
                        {
                            line.push_str(&format!("; now {}", describe_control(&ctrl.zones[i])));
                        }
                        line
                    })
                    .collect())
            }
        };
        let mut exposed = match (&info, &ctrl) {
            (Ok(info), _) => zones_from_info(info),
            (Err(_), Ok(ctrl)) => zones_from_control(ctrl),
            _ => Vec::new(),
        };
        match &ctrl {
            Ok(ctrl) => retain_controllable(&mut exposed, ctrl),
            Err(_) => exposed.clear(),
        }
        out.push(NvapiGpuReport {
            name: api.full_name(gpu),
            pci_bus: api.bus_id(gpu).ok(),
            pci_ids: ids.map(|p| (p.device_id, p.subsystem_id, p.revision_id)),
            model: ids.map(|p| partner_model(p.subsystem_id)),
            illum_devices,
            illum_zones,
            exposed: exposed
                .into_iter()
                .map(|z| format!("{} ({:?}, NVAPI zone {})", z.name, z.color, z.index))
                .collect(),
        });
    }
    Ok(out)
}
