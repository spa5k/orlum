// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
// Ported from NVIDIA NVAPI SDK: nvapi.h, nvapi_lite_common.h, nvapi_interface.h @ 51e5aae4bc40c3ccd3fb7d4dfd94256e7bfc496e (upstream MIT)
// Copyright (c) 2019-2026 NVIDIA CORPORATION & AFFILIATES. All rights reserved.
//! Exposed zones, the frame write into the control struct, and the board partner table.

use std::time::Duration;

use orlum_core::{Caps, Error, ModeInfo, ModeParams, OutputFormat, Result, Rgb, Zone};

use super::MIN_FRAME_INTERVAL;
use super::ffi::*;

/// How a zone takes colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::os) enum ZoneColor {
    Rgb,
    Rgbw,
    Single,
}

impl ZoneColor {
    fn from_type(zone_type: u32) -> Option<Self> {
        match zone_type {
            NV_GPU_CLIENT_ILLUM_ZONE_TYPE_RGB => Some(Self::Rgb),
            NV_GPU_CLIENT_ILLUM_ZONE_TYPE_RGBW => Some(Self::Rgbw),
            NV_GPU_CLIENT_ILLUM_ZONE_TYPE_SINGLE_COLOR => Some(Self::Single),
            // Colour-fixed zones only dim; invalid / unknown types are left alone.
            _ => None,
        }
    }

    fn zone_type(self) -> u32 {
        match self {
            Self::Rgb => NV_GPU_CLIENT_ILLUM_ZONE_TYPE_RGB,
            Self::Rgbw => NV_GPU_CLIENT_ILLUM_ZONE_TYPE_RGBW,
            Self::Single => NV_GPU_CLIENT_ILLUM_ZONE_TYPE_SINGLE_COLOR,
        }
    }
}

/// A controllable NVAPI zone exposed as one single-LED Orlum zone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::os) struct IllumZone {
    /// Index into the NVAPI zone arrays.
    pub index: usize,
    pub color: ZoneColor,
    pub name: String,
}

/// Name for a zone location (`NV_GPU_CLIENT_ILLUM_ZONE_LOCATION`), when the header defines it.
fn location_name(location: u32) -> Option<String> {
    if location > 0xFF {
        return None;
    }
    let number = location & 0x3;
    let place = (location >> 2) & 0x7;
    let kind = (location >> 5) & 0x7;
    let base = match (kind, place) {
        (0, 0) => "Top",
        (0, 2) => "Front",
        (0, 3) => "Back",
        (1, 0) => "SLI bridge",
        _ => return None,
    };
    Some(if number == 0 {
        base.to_owned()
    } else {
        format!("{base} {}", number + 1)
    })
}

/// Map `(zone type, location)` per NVAPI zone index to the exposed zones: RGB, RGBW and
/// single-colour zones only, named from the location (else "Zone N", 1-based), names unique.
fn expose(zones: impl IntoIterator<Item = (u32, Option<u32>)>) -> Vec<IllumZone> {
    let mut out: Vec<IllumZone> = Vec::new();
    for (index, (zone_type, location)) in zones.into_iter().enumerate() {
        let Some(color) = ZoneColor::from_type(zone_type) else {
            continue;
        };
        let name = location
            .and_then(location_name)
            .filter(|n| !out.iter().any(|z| &z.name == n))
            .unwrap_or_else(|| format!("Zone {}", index + 1));
        out.push(IllumZone { index, color, name });
    }
    out
}

/// Exposed zones from `NvAPI_GPU_ClientIllumZonesGetInfo`.
pub(in crate::os) fn zones_from_info(info: &NvGpuClientIllumZoneInfoParamsV1) -> Vec<IllumZone> {
    let n = (info.num_illum_zones as usize).min(NV_GPU_CLIENT_ILLUM_ZONE_NUM_ZONES_MAX);
    expose(
        info.zones[..n]
            .iter()
            .map(|z| (z.zone_type, Some(z.zone_location))),
    )
}

/// Exposed zones from `NvAPI_GPU_ClientIllumZonesGetControl` (no locations): the fallback
/// when the info call is missing or fails.
pub(in crate::os) fn zones_from_control(
    ctrl: &NvGpuClientIllumZoneControlParamsV1,
) -> Vec<IllumZone> {
    let n = (ctrl.num_illum_zones_control as usize).min(NV_GPU_CLIENT_ILLUM_ZONE_NUM_ZONES_MAX);
    expose(ctrl.zones[..n].iter().map(|z| (z.zone_type, None)))
}

/// Keep only the zones whose type in the control struct matches (what can be written).
pub(super) fn retain_controllable(
    zones: &mut Vec<IllumZone>,
    ctrl: &NvGpuClientIllumZoneControlParamsV1,
) {
    let n = (ctrl.num_illum_zones_control as usize).min(NV_GPU_CLIENT_ILLUM_ZONE_NUM_ZONES_MAX);
    zones.retain(|z| z.index < n && ctrl.zones[z.index].zone_type == z.color.zone_type());
}

/// Single-colour brightness (0..=100) for an RGB colour: its brightest channel.
pub(super) fn single_brightness(c: Rgb) -> u8 {
    let max = u16::from(c.r.max(c.g).max(c.b));
    ((max * 100 + 127) / 255) as u8
}

/// Write one colour per exposed zone into a control struct read with `GetControl`
/// (read-modify-write). Sets the manual mode and the colour data of the exposed zones only,
/// at 100 % brightness (single-colour zones: brightness from the colour), and selects the
/// active settings (`bDefault = 0`). Every other byte is left as read.
pub(in crate::os) fn apply_frame(
    ctrl: &mut NvGpuClientIllumZoneControlParamsV1,
    zones: &[IllumZone],
    colors: &[Rgb],
) -> Result<()> {
    if colors.len() != zones.len() {
        return Err(Error::invalid_params(format!(
            "expected {} GPU zone colours, got {}",
            zones.len(),
            colors.len()
        )));
    }
    let n = (ctrl.num_illum_zones_control as usize).min(NV_GPU_CLIENT_ILLUM_ZONE_NUM_ZONES_MAX);
    for z in zones {
        if z.index >= n || ctrl.zones[z.index].zone_type != z.color.zone_type() {
            return Err(Error::device_io(format!(
                "GPU illumination zone {} changed type or disappeared",
                z.index + 1
            )));
        }
    }
    ctrl.version = NV_GPU_CLIENT_ILLUM_ZONE_CONTROL_PARAMS_VER_1;
    ctrl.flags &= !B_DEFAULT;
    for (z, &c) in zones.iter().zip(colors) {
        let slot = &mut ctrl.zones[z.index];
        slot.ctrl_mode = NV_GPU_CLIENT_ILLUM_CTRL_MODE_MANUAL;
        match z.color {
            ZoneColor::Rgb => {
                slot.data.rgb.data.manual_rgb = NvGpuClientIllumZoneControlDataManualRgb {
                    rgb_params: NvGpuClientIllumZoneControlDataManualRgbParams {
                        color_r: c.r,
                        color_g: c.g,
                        color_b: c.b,
                        brightness_pct: 100,
                    },
                };
            }
            ZoneColor::Rgbw => {
                slot.data.rgbw.data.manual_rgbw = NvGpuClientIllumZoneControlDataManualRgbw {
                    rgbw_params: NvGpuClientIllumZoneControlDataManualRgbwParams {
                        color_r: c.r,
                        color_g: c.g,
                        color_b: c.b,
                        color_w: 0,
                        brightness_pct: 100,
                    },
                };
            }
            ZoneColor::Single => {
                slot.data.single_color.data.manual_single_color =
                    NvGpuClientIllumZoneControlDataManualSingleColor {
                        single_color_params:
                            NvGpuClientIllumZoneControlDataManualSingleColorParams {
                                brightness_pct: single_brightness(c),
                            },
                    };
            }
        }
    }
    Ok(())
}

/// Lighting part of the GPU device description.
pub(in crate::os) struct Lighting {
    pub zones: Vec<Zone>,
    pub modes: Vec<ModeInfo>,
    pub caps: Caps,
    pub min_frame_interval: Duration,
}

/// Zones, modes and caps for the exposed zones. Without zones: exactly the zoneless,
/// read-only sensor device (no zones or modes, default caps, 1 s frame interval).
pub(in crate::os) fn lighting(zones: &[IllumZone]) -> Result<Lighting> {
    if zones.is_empty() {
        return Ok(Lighting {
            zones: Vec::new(),
            modes: Vec::new(),
            caps: Caps::default(),
            min_frame_interval: Duration::from_secs(1),
        });
    }
    let mut caps = Caps::default();
    caps.direct = true;
    caps.per_led = true;
    caps.output_format = OutputFormat::Rgb;
    Ok(Lighting {
        zones: zones
            .iter()
            .map(|z| Zone::single(z.name.clone()))
            .collect::<Result<_>>()?,
        modes: vec![ModeInfo::new("Direct", ModeParams::default())],
        caps,
        min_frame_interval: MIN_FRAME_INTERVAL,
    })
}

/// Board partner for a PCI subsystem vendor id (checked against pci.ids; see the notes).
pub(in crate::os) fn partner_name(subsystem_vendor: u16) -> Option<&'static str> {
    Some(match subsystem_vendor {
        0x1043 => "ASUS",
        0x1462 => "MSI",
        0x1458 => "Gigabyte",
        0x3842 => "EVGA",
        0x19da => "Zotac",
        0x196e => "PNY",
        0x1569 => "Palit",
        0x10b0 => "Gainward",
        0x1b4c => "Galax",
        0x7377 => "Colorful",
        0x10de => "NVIDIA",
        0x1da2 | 0x174b => "Sapphire",
        0x148c => "PowerColor",
        0x1682 => "XFX",
        0x1849 => "ASRock",
        _ => return None,
    })
}

/// Device `model` from the PCI subsystem id word of `NvAPI_GPU_GetPCIIdentifiers`
/// (subsystem device id in the high 16 bits, subsystem vendor id in the low 16 bits):
/// `"<Partner> <svid>:<ssid>"`, or `"<svid>:<ssid>"` for an unknown partner.
pub(in crate::os) fn partner_model(subsystem_id: u32) -> String {
    let vendor = (subsystem_id & 0xFFFF) as u16;
    let device = (subsystem_id >> 16) as u16;
    match partner_name(vendor) {
        Some(p) => format!("{p} {vendor:04x}:{device:04x}"),
        None => format!("{vendor:04x}:{device:04x}"),
    }
}
