// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
// Ported from NVIDIA NVAPI SDK: nvapi.h, nvapi_lite_common.h, nvapi_interface.h @ 51e5aae4bc40c3ccd3fb7d4dfd94256e7bfc496e (upstream MIT)
// Copyright (c) 2019-2026 NVIDIA CORPORATION & AFFILIATES. All rights reserved.

use orlum_core::{Caps, OutputFormat};

use super::ffi::*;
use super::zones::*;
use super::*;

#[test]
fn version_constants_match_the_header() {
    // MAKE_NVAPI_VERSION(struct, 1) = sizeof(struct) | (1 << 16), sizes computed by hand
    // from nvapi.h for 64-bit Windows.
    assert_eq!(NV_GPU_CLIENT_ILLUM_DEVICE_INFO_PARAMS_VER_1, 0x0001_1148); // 4424
    assert_eq!(NV_GPU_CLIENT_ILLUM_ZONE_INFO_PARAMS_VER_1, 0x0001_11C8); // 4552
    assert_eq!(NV_GPU_CLIENT_ILLUM_ZONE_CONTROL_PARAMS_VER_1, 0x0001_194C); // 6476
    assert_eq!(NV_GPU_CLIENT_ILLUM_ZONE_CONTROL_PARAMS_VER_1, 72012);
}

fn info(zones: &[(u32, u32)]) -> Box<NvGpuClientIllumZoneInfoParamsV1> {
    let mut p = NvGpuClientIllumZoneInfoParamsV1::zeroed_box();
    p.num_illum_zones = zones.len() as u32;
    for (slot, &(t, loc)) in p.zones.iter_mut().zip(zones) {
        slot.zone_type = t;
        slot.zone_location = loc;
    }
    p
}

fn control(types: &[u32]) -> Box<NvGpuClientIllumZoneControlParamsV1> {
    let mut p = NvGpuClientIllumZoneControlParamsV1::zeroed_box();
    p.num_illum_zones_control = types.len() as u32;
    for (slot, &t) in p.zones.iter_mut().zip(types) {
        slot.zone_type = t;
    }
    p
}

fn bytes<T>(v: &T) -> Vec<u8> {
    // SAFETY: `T` is one of the zero-initialised header structs, which have no padding
    // bytes that were not written (see the offset assertions), so every byte is
    // initialised; the slice does not outlive `v`.
    unsafe { std::slice::from_raw_parts(std::ptr::from_ref::<T>(v).cast::<u8>(), size_of::<T>()) }
        .to_vec()
}

const RGB: u32 = NV_GPU_CLIENT_ILLUM_ZONE_TYPE_RGB;
const RGBW: u32 = NV_GPU_CLIENT_ILLUM_ZONE_TYPE_RGBW;
const SINGLE: u32 = NV_GPU_CLIENT_ILLUM_ZONE_TYPE_SINGLE_COLOR;
const FIXED: u32 = NV_GPU_CLIENT_ILLUM_ZONE_TYPE_COLOR_FIXED;

#[test]
fn zones_are_named_and_colour_fixed_is_skipped() {
    let zones = zones_from_info(&info(&[
        (RGB, NV_GPU_CLIENT_ILLUM_ZONE_LOCATION_GPU_TOP_0),
        (FIXED, NV_GPU_CLIENT_ILLUM_ZONE_LOCATION_GPU_FRONT_0),
        (RGBW, NV_GPU_CLIENT_ILLUM_ZONE_LOCATION_SLI_TOP_0),
        (SINGLE, NV_GPU_CLIENT_ILLUM_ZONE_LOCATION_INVALID),
        (RGB, NV_GPU_CLIENT_ILLUM_ZONE_LOCATION_GPU_TOP_0),
        (NV_GPU_CLIENT_ILLUM_ZONE_TYPE_INVALID, 0),
        (RGB, NV_GPU_CLIENT_ILLUM_ZONE_LOCATION_GPU_BACK_0 + 1),
    ]));
    let got: Vec<(usize, ZoneColor, &str)> = zones
        .iter()
        .map(|z| (z.index, z.color, z.name.as_str()))
        .collect();
    assert_eq!(
        got,
        vec![
            (0, ZoneColor::Rgb, "Top"),
            (2, ZoneColor::Rgbw, "SLI bridge"),
            (3, ZoneColor::Single, "Zone 4"),
            (4, ZoneColor::Rgb, "Zone 5"),
            (6, ZoneColor::Rgb, "Back 2"),
        ]
    );
    let l = lighting(&zones).expect("lighting");
    assert_eq!(l.zones.len(), 5);
    assert!(l.zones.iter().all(|z| z.leds().len() == 1));
    assert_eq!(l.modes[0].name, "Direct");
    assert!(l.caps.direct && l.caps.output_format == OutputFormat::Rgb);
    assert_eq!(l.min_frame_interval, Duration::from_millis(100));
}

#[test]
fn no_zones_keeps_the_sensor_device() {
    assert!(zones_from_info(&info(&[])).is_empty());
    assert!(zones_from_info(&info(&[(FIXED, 0)])).is_empty());
    let l = lighting(&[]).expect("lighting");
    assert!(l.zones.is_empty() && l.modes.is_empty());
    assert_eq!(l.caps, Caps::default());
    assert_eq!(l.min_frame_interval, Duration::from_secs(1));
}

#[test]
fn control_fallback_and_type_check() {
    let ctrl = control(&[RGB, FIXED, SINGLE]);
    let zones = zones_from_control(&ctrl);
    assert_eq!(
        zones.iter().map(|z| z.name.as_str()).collect::<Vec<_>>(),
        ["Zone 1", "Zone 3"]
    );
    // Info says RGBW where control says RGB: not writable, so not exposed.
    let mut from_info = zones_from_info(&info(&[(RGBW, 0), (FIXED, 8), (SINGLE, 12)]));
    retain_controllable(&mut from_info, &ctrl);
    assert_eq!(from_info.len(), 1);
    assert_eq!(from_info[0].index, 2);
}

#[test]
fn frame_writes_rgb_rgbw_and_single_colour() {
    let mut ctrl = control(&[RGB, RGBW, SINGLE]);
    let zones = zones_from_control(&ctrl);
    let colors = [
        Rgb { r: 1, g: 2, b: 3 },
        Rgb {
            r: 10,
            g: 20,
            b: 30,
        },
        Rgb { r: 0, g: 128, b: 0 },
    ];
    apply_frame(&mut ctrl, &zones, &colors).expect("apply");
    assert_eq!(ctrl.version, NV_GPU_CLIENT_ILLUM_ZONE_CONTROL_PARAMS_VER_1);
    assert_eq!(ctrl.flags & B_DEFAULT, 0);
    assert!(
        ctrl.zones[..3]
            .iter()
            .all(|z| z.ctrl_mode == NV_GPU_CLIENT_ILLUM_CTRL_MODE_MANUAL)
    );
    // Raw bytes at the union start (zone offset 8).
    let z0 = bytes(&ctrl.zones[0]);
    assert_eq!(&z0[8..12], &[1, 2, 3, 100]);
    let z1 = bytes(&ctrl.zones[1]);
    assert_eq!(&z1[8..13], &[10, 20, 30, 0, 100]);
    let z2 = bytes(&ctrl.zones[2]);
    assert_eq!(z2[8], 50); // 128 / 255 of 100 %, rounded
    assert_eq!(single_brightness(Rgb { r: 255, g: 0, b: 0 }), 100);
    assert_eq!(single_brightness(Rgb { r: 0, g: 0, b: 0 }), 0);

    assert!(apply_frame(&mut ctrl, &zones, &colors[..2]).is_err());
    ctrl.zones[1].zone_type = RGB;
    assert!(apply_frame(&mut ctrl, &zones, &colors).is_err());
}

#[test]
fn read_modify_write_leaves_other_fields_untouched() {
    let mut ctrl = control(&[RGB, FIXED, RGBW]);
    // Fill everything with a pattern, as if the driver had returned it, then restore the
    // types and count.
    let pattern: Vec<u8> = (0..size_of::<NvGpuClientIllumZoneControlParamsV1>())
        .map(|i| (i % 251) as u8 | 1)
        .collect();
    // SAFETY: the struct is plain integers and unions of them, every byte pattern is a
    // valid value, and `pattern` has exactly its size.
    unsafe {
        std::ptr::copy_nonoverlapping(
            pattern.as_ptr(),
            (&raw mut *ctrl).cast::<u8>(),
            pattern.len(),
        );
    }
    ctrl.num_illum_zones_control = 3;
    ctrl.zones[0].zone_type = RGB;
    ctrl.zones[1].zone_type = FIXED;
    ctrl.zones[2].zone_type = RGBW;
    ctrl.flags |= B_DEFAULT;
    let before = bytes(&*ctrl);

    let zones = zones_from_control(&ctrl);
    assert_eq!(zones.len(), 2);
    apply_frame(&mut ctrl, &zones, &[Rgb { r: 9, g: 8, b: 7 }; 2]).expect("apply");
    let after = bytes(&*ctrl);

    let zone = |i: usize| 76 + i * 200;
    let mut changed: Vec<usize> = (0..before.len())
        .filter(|&i| before[i] != after[i])
        .collect();
    // Allowed changes: version (0..4), bDefault bit (4), ctrlMode of zones 0 and 2, and the
    // manual colour bytes of zones 0 (4 bytes) and 2 (5 bytes).
    let mut allowed: Vec<usize> = (0..4).chain([4]).collect();
    for (z, n) in [(0, 4), (2, 5)] {
        allowed.extend(zone(z) + 4..zone(z) + 8);
        allowed.extend(zone(z) + 8..zone(z) + 8 + n);
    }
    changed.retain(|i| !allowed.contains(i));
    assert!(changed.is_empty(), "unexpected bytes changed: {changed:?}");
    // The reserved bit field (bits 31:1) and the colour-fixed zone are as read.
    assert_eq!(after[4] & 0xFE, before[4] & 0xFE);
    assert_eq!(&after[5..8], &before[5..8]);
    assert_eq!(after[zone(1)..zone(2)], before[zone(1)..zone(2)]);
    assert_eq!(ctrl.flags & B_DEFAULT, 0);
}

#[test]
fn partner_model_text() {
    assert_eq!(partner_model(0x4183_1458), "Gigabyte 1458:4183");
    assert!(partner_model(0x4183_1458).starts_with("Gigabyte"));
    assert_eq!(partner_model(0x1234_10de), "NVIDIA 10de:1234");
    assert_eq!(partner_model(0x0001_abcd), "abcd:0001");
}
