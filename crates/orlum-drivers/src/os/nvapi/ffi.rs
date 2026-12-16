// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
// Ported from NVIDIA NVAPI SDK: nvapi.h, nvapi_lite_common.h, nvapi_interface.h @ 51e5aae4bc40c3ccd3fb7d4dfd94256e7bfc496e (upstream MIT)
// Copyright (c) 2019-2026 NVIDIA CORPORATION & AFFILIATES. All rights reserved.
//! Declarations matching NVIDIA's NVAPI SDK headers for 64-bit Windows (`#pragma pack(8)`,
//! which is natural alignment for every type here). Field names follow the header in snake
//! case. Sizes and field offsets are checked at compile time below.

use std::ffi::{c_char, c_void};
use std::mem::{offset_of, size_of};

/// `NvAPI_Status`.
pub(crate) type NvStatus = i32;
/// `NvPhysicalGpuHandle` (opaque pointer).
pub(crate) type NvPhysicalGpuHandle = *mut c_void;

pub(crate) const NVAPI_OK: NvStatus = 0;
pub(crate) const NVAPI_MAX_PHYSICAL_GPUS: usize = 64;
pub(crate) const NVAPI_SHORT_STRING_MAX: usize = 64;
pub(crate) const NV_GPU_CLIENT_ILLUM_DEVICE_NUM_DEVICES_MAX: usize = 32;
pub(crate) const NV_GPU_CLIENT_ILLUM_ZONE_NUM_ZONES_MAX: usize = 32;
pub(crate) const NV_GPU_CLIENT_ILLUM_CTRL_MODE_PIECEWISE_LINEAR_COLOR_ENDPOINTS: usize = 2;

// Function ids (nvapi_interface.h).
pub(crate) const ID_INITIALIZE: u32 = 0x0150_e828;
pub(crate) const ID_UNLOAD: u32 = 0xd22b_dd7e;
pub(crate) const ID_ENUM_PHYSICAL_GPUS: u32 = 0xe5ac_921f;
pub(crate) const ID_GPU_GET_FULL_NAME: u32 = 0xceee_8e9f;
pub(crate) const ID_GPU_GET_PCI_IDENTIFIERS: u32 = 0x2ddf_b66e;
pub(crate) const ID_GPU_GET_BUS_ID: u32 = 0x1be0_b8e5;
pub(crate) const ID_GPU_CLIENT_ILLUM_DEVICES_GET_INFO: u32 = 0xd410_0e58;
pub(crate) const ID_GPU_CLIENT_ILLUM_ZONES_GET_INFO: u32 = 0x4b81_241b;
pub(crate) const ID_GPU_CLIENT_ILLUM_ZONES_GET_CONTROL: u32 = 0x3dbf_5764;
pub(crate) const ID_GPU_CLIENT_ILLUM_ZONES_SET_CONTROL: u32 = 0x197d_065e;

// NV_GPU_CLIENT_ILLUM_CTRL_MODE (4-byte enum).
pub(crate) const NV_GPU_CLIENT_ILLUM_CTRL_MODE_MANUAL: u32 = 0;
pub(crate) const NV_GPU_CLIENT_ILLUM_CTRL_MODE_PIECEWISE_LINEAR: u32 = 1;
pub(crate) const NV_GPU_CLIENT_ILLUM_CTRL_MODE_INVALID: u32 = 0xFF;

// NV_GPU_CLIENT_ILLUM_ZONE_LOCATION (4-byte enum). Bits 1:0 number, 4:2 location,
// 7:5 type (GPU / SLI).
pub(crate) const NV_GPU_CLIENT_ILLUM_ZONE_LOCATION_GPU_TOP_0: u32 = 0x00;
pub(crate) const NV_GPU_CLIENT_ILLUM_ZONE_LOCATION_GPU_FRONT_0: u32 = 0x08;
pub(crate) const NV_GPU_CLIENT_ILLUM_ZONE_LOCATION_GPU_BACK_0: u32 = 0x0C;
pub(crate) const NV_GPU_CLIENT_ILLUM_ZONE_LOCATION_SLI_TOP_0: u32 = 0x20;
pub(crate) const NV_GPU_CLIENT_ILLUM_ZONE_LOCATION_INVALID: u32 = 0xFFFF_FFFF;

// NV_GPU_CLIENT_ILLUM_DEVICE_TYPE (4-byte enum).
pub(crate) const NV_GPU_CLIENT_ILLUM_DEVICE_TYPE_INVALID: u32 = 0;
pub(crate) const NV_GPU_CLIENT_ILLUM_DEVICE_TYPE_MCUV10: u32 = 1;
pub(crate) const NV_GPU_CLIENT_ILLUM_DEVICE_TYPE_GPIO_PWM_RGBW_V10: u32 = 2;
pub(crate) const NV_GPU_CLIENT_ILLUM_DEVICE_TYPE_GPIO_PWM_SINGLE_COLOR_V10: u32 = 3;

// NV_GPU_CLIENT_ILLUM_ZONE_TYPE (4-byte enum).
pub(crate) const NV_GPU_CLIENT_ILLUM_ZONE_TYPE_INVALID: u32 = 0;
pub(crate) const NV_GPU_CLIENT_ILLUM_ZONE_TYPE_RGB: u32 = 1;
pub(crate) const NV_GPU_CLIENT_ILLUM_ZONE_TYPE_COLOR_FIXED: u32 = 2;
pub(crate) const NV_GPU_CLIENT_ILLUM_ZONE_TYPE_RGBW: u32 = 3;
pub(crate) const NV_GPU_CLIENT_ILLUM_ZONE_TYPE_SINGLE_COLOR: u32 = 4;

/// `MAKE_NVAPI_VERSION(type, ver)`: `sizeof(type) | (ver << 16)`.
pub(crate) const fn make_nvapi_version(size: usize, ver: u32) -> u32 {
    size as u32 | (ver << 16)
}

// ---- Illumination devices ---------------------------------------------------------

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct NvGpuClientIllumDeviceInfoDataMcuv10 {
    pub i2c_dev_idx: u8,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct NvGpuClientIllumDeviceInfoDataGpioPwmRgbw {
    pub gpio_pin_red: u8,
    pub gpio_pin_green: u8,
    pub gpio_pin_blue: u8,
    pub gpio_pin_white: u8,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct NvGpuClientIllumDeviceInfoDataGpioPwmSingleColor {
    pub gpio_pin_single_color: u8,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) union NvGpuClientIllumDeviceInfoData {
    pub mcuv10: NvGpuClientIllumDeviceInfoDataMcuv10,
    pub gpio_pwm_rgbwv10: NvGpuClientIllumDeviceInfoDataGpioPwmRgbw,
    pub gpio_pwm_single_colorv10: NvGpuClientIllumDeviceInfoDataGpioPwmSingleColor,
    pub rsvd: [u8; 64],
}

/// `NV_GPU_CLIENT_ILLUM_DEVICE_INFO_V1`.
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct NvGpuClientIllumDeviceInfoV1 {
    pub device_type: u32,
    pub ctrl_mode_mask: u32,
    pub data: NvGpuClientIllumDeviceInfoData,
    pub rsvd: [u8; 64],
}

/// `NV_GPU_CLIENT_ILLUM_DEVICE_INFO_PARAMS_V1`.
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct NvGpuClientIllumDeviceInfoParamsV1 {
    pub version: u32,
    pub num_illum_devices: u32,
    pub rsvd: [u8; 64],
    pub devices: [NvGpuClientIllumDeviceInfoV1; NV_GPU_CLIENT_ILLUM_DEVICE_NUM_DEVICES_MAX],
}

// ---- Illumination zone info -------------------------------------------------------

/// `NV_GPU_CLIENT_ILLUM_ZONE_INFO_DATA_RGB`, `_RGBW` and `_SINGLE_COLOR` (all one
/// reserved byte).
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct NvGpuClientIllumZoneInfoDataByte {
    pub rsvd: u8,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) union NvGpuClientIllumZoneInfoData {
    pub rgb: NvGpuClientIllumZoneInfoDataByte,
    pub rgbw: NvGpuClientIllumZoneInfoDataByte,
    pub single_color: NvGpuClientIllumZoneInfoDataByte,
    pub rsvd: [u8; 64],
}

/// `NV_GPU_CLIENT_ILLUM_ZONE_INFO_V1`.
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct NvGpuClientIllumZoneInfoV1 {
    pub zone_type: u32,
    pub illum_device_idx: u8,
    pub prov_idx: u8,
    pub zone_location: u32,
    pub data: NvGpuClientIllumZoneInfoData,
    pub rsvd: [u8; 64],
}

/// `NV_GPU_CLIENT_ILLUM_ZONE_INFO_PARAMS_V1`.
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct NvGpuClientIllumZoneInfoParamsV1 {
    pub version: u32,
    pub num_illum_zones: u32,
    pub rsvd: [u8; 64],
    pub zones: [NvGpuClientIllumZoneInfoV1; NV_GPU_CLIENT_ILLUM_ZONE_NUM_ZONES_MAX],
}

// ---- Illumination zone control ----------------------------------------------------

/// `NV_GPU_CLIENT_ILLUM_ZONE_CONTROL_DATA_PIECEWISE_LINEAR`.
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct NvGpuClientIllumZoneControlDataPiecewiseLinear {
    pub cycle_type: u32,
    pub grp_count: u8,
    pub rise_time_ms: u16,
    pub fall_time_ms: u16,
    pub a_time_ms: u16,
    pub b_time_ms: u16,
    pub grp_idle_time_ms: u16,
    pub phase_offset_ms: u16,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct NvGpuClientIllumZoneControlDataManualRgbParams {
    pub color_r: u8,
    pub color_g: u8,
    pub color_b: u8,
    pub brightness_pct: u8,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct NvGpuClientIllumZoneControlDataManualRgb {
    pub rgb_params: NvGpuClientIllumZoneControlDataManualRgbParams,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct NvGpuClientIllumZoneControlDataPiecewiseLinearRgb {
    pub rgb_params: [NvGpuClientIllumZoneControlDataManualRgbParams;
        NV_GPU_CLIENT_ILLUM_CTRL_MODE_PIECEWISE_LINEAR_COLOR_ENDPOINTS],
    pub piecewise_linear_data: NvGpuClientIllumZoneControlDataPiecewiseLinear,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) union NvGpuClientIllumZoneControlDataRgbUnion {
    pub manual_rgb: NvGpuClientIllumZoneControlDataManualRgb,
    pub piecewise_linear_rgb: NvGpuClientIllumZoneControlDataPiecewiseLinearRgb,
    pub rsvd: [u8; 64],
}

/// `NV_GPU_CLIENT_ILLUM_ZONE_CONTROL_DATA_RGB`.
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct NvGpuClientIllumZoneControlDataRgb {
    pub data: NvGpuClientIllumZoneControlDataRgbUnion,
    pub rsvd: [u8; 64],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct NvGpuClientIllumZoneControlDataManualColorFixedParams {
    pub brightness_pct: u8,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct NvGpuClientIllumZoneControlDataManualColorFixed {
    pub color_fixed_params: NvGpuClientIllumZoneControlDataManualColorFixedParams,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct NvGpuClientIllumZoneControlDataPiecewiseLinearColorFixed {
    pub color_fixed_params: [NvGpuClientIllumZoneControlDataManualColorFixedParams;
        NV_GPU_CLIENT_ILLUM_CTRL_MODE_PIECEWISE_LINEAR_COLOR_ENDPOINTS],
    pub piecewise_linear_data: NvGpuClientIllumZoneControlDataPiecewiseLinear,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) union NvGpuClientIllumZoneControlDataColorFixedUnion {
    pub manual_color_fixed: NvGpuClientIllumZoneControlDataManualColorFixed,
    pub piecewise_linear_color_fixed: NvGpuClientIllumZoneControlDataPiecewiseLinearColorFixed,
    pub rsvd: [u8; 64],
}

/// `NV_GPU_CLIENT_ILLUM_ZONE_CONTROL_DATA_COLOR_FIXED`.
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct NvGpuClientIllumZoneControlDataColorFixed {
    pub data: NvGpuClientIllumZoneControlDataColorFixedUnion,
    pub rsvd: [u8; 64],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct NvGpuClientIllumZoneControlDataManualRgbwParams {
    pub color_r: u8,
    pub color_g: u8,
    pub color_b: u8,
    pub color_w: u8,
    pub brightness_pct: u8,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct NvGpuClientIllumZoneControlDataManualRgbw {
    pub rgbw_params: NvGpuClientIllumZoneControlDataManualRgbwParams,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct NvGpuClientIllumZoneControlDataPiecewiseLinearRgbw {
    pub rgbw_params: [NvGpuClientIllumZoneControlDataManualRgbwParams;
        NV_GPU_CLIENT_ILLUM_CTRL_MODE_PIECEWISE_LINEAR_COLOR_ENDPOINTS],
    pub piecewise_linear_data: NvGpuClientIllumZoneControlDataPiecewiseLinear,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) union NvGpuClientIllumZoneControlDataRgbwUnion {
    pub manual_rgbw: NvGpuClientIllumZoneControlDataManualRgbw,
    pub piecewise_linear_rgbw: NvGpuClientIllumZoneControlDataPiecewiseLinearRgbw,
    pub rsvd: [u8; 64],
}

/// `NV_GPU_CLIENT_ILLUM_ZONE_CONTROL_DATA_RGBW`.
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct NvGpuClientIllumZoneControlDataRgbw {
    pub data: NvGpuClientIllumZoneControlDataRgbwUnion,
    pub rsvd: [u8; 64],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct NvGpuClientIllumZoneControlDataManualSingleColorParams {
    pub brightness_pct: u8,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct NvGpuClientIllumZoneControlDataManualSingleColor {
    pub single_color_params: NvGpuClientIllumZoneControlDataManualSingleColorParams,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct NvGpuClientIllumZoneControlDataPiecewiseLinearSingleColor {
    pub single_color_params: [NvGpuClientIllumZoneControlDataManualSingleColorParams;
        NV_GPU_CLIENT_ILLUM_CTRL_MODE_PIECEWISE_LINEAR_COLOR_ENDPOINTS],
    pub piecewise_linear_data: NvGpuClientIllumZoneControlDataPiecewiseLinear,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) union NvGpuClientIllumZoneControlDataSingleColorUnion {
    pub manual_single_color: NvGpuClientIllumZoneControlDataManualSingleColor,
    pub piecewise_linear_single_color: NvGpuClientIllumZoneControlDataPiecewiseLinearSingleColor,
    pub rsvd: [u8; 64],
}

/// `NV_GPU_CLIENT_ILLUM_ZONE_CONTROL_DATA_SINGLE_COLOR`.
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct NvGpuClientIllumZoneControlDataSingleColor {
    pub data: NvGpuClientIllumZoneControlDataSingleColorUnion,
    pub rsvd: [u8; 64],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) union NvGpuClientIllumZoneControlData {
    pub rgb: NvGpuClientIllumZoneControlDataRgb,
    pub color_fixed: NvGpuClientIllumZoneControlDataColorFixed,
    pub rgbw: NvGpuClientIllumZoneControlDataRgbw,
    pub single_color: NvGpuClientIllumZoneControlDataSingleColor,
    pub rsvd: [u8; 64],
}

/// `NV_GPU_CLIENT_ILLUM_ZONE_CONTROL_V1`.
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct NvGpuClientIllumZoneControlV1 {
    pub zone_type: u32,
    pub ctrl_mode: u32,
    pub data: NvGpuClientIllumZoneControlData,
    pub rsvd: [u8; 64],
}

/// `NV_GPU_CLIENT_ILLUM_ZONE_CONTROL_PARAMS_V1`. `flags` holds the header's bit fields
/// `bDefault : 1` (bit 0) and `rsvdField : 31` (bits 31:1), MSVC allocates bit fields
/// from the least significant bit.
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct NvGpuClientIllumZoneControlParamsV1 {
    pub version: u32,
    pub flags: u32,
    pub num_illum_zones_control: u32,
    pub rsvd: [u8; 64],
    pub zones: [NvGpuClientIllumZoneControlV1; NV_GPU_CLIENT_ILLUM_ZONE_NUM_ZONES_MAX],
}

/// Bit 0 of [`NvGpuClientIllumZoneControlParamsV1::flags`].
pub(crate) const B_DEFAULT: u32 = 1;

pub(crate) const NV_GPU_CLIENT_ILLUM_DEVICE_INFO_PARAMS_VER_1: u32 =
    make_nvapi_version(size_of::<NvGpuClientIllumDeviceInfoParamsV1>(), 1);
pub(crate) const NV_GPU_CLIENT_ILLUM_ZONE_INFO_PARAMS_VER_1: u32 =
    make_nvapi_version(size_of::<NvGpuClientIllumZoneInfoParamsV1>(), 1);
pub(crate) const NV_GPU_CLIENT_ILLUM_ZONE_CONTROL_PARAMS_VER_1: u32 =
    make_nvapi_version(size_of::<NvGpuClientIllumZoneControlParamsV1>(), 1);

// Sizes (64-bit Windows, computed by hand from the header; see the protocol notes).
const _: () = assert!(size_of::<NvGpuClientIllumDeviceInfoV1>() == 136);
const _: () = assert!(size_of::<NvGpuClientIllumDeviceInfoParamsV1>() == 4424);
const _: () = assert!(size_of::<NvGpuClientIllumZoneInfoV1>() == 140);
const _: () = assert!(size_of::<NvGpuClientIllumZoneInfoParamsV1>() == 4552);
const _: () = assert!(size_of::<NvGpuClientIllumZoneControlDataPiecewiseLinear>() == 20);
const _: () = assert!(size_of::<NvGpuClientIllumZoneControlDataPiecewiseLinearRgb>() == 28);
const _: () = assert!(size_of::<NvGpuClientIllumZoneControlDataPiecewiseLinearColorFixed>() == 24);
const _: () = assert!(size_of::<NvGpuClientIllumZoneControlDataManualRgbwParams>() == 5);
const _: () = assert!(size_of::<NvGpuClientIllumZoneControlDataPiecewiseLinearRgbw>() == 32);
const _: () = assert!(size_of::<NvGpuClientIllumZoneControlDataPiecewiseLinearSingleColor>() == 24);
const _: () = assert!(size_of::<NvGpuClientIllumZoneControlDataRgb>() == 128);
const _: () = assert!(size_of::<NvGpuClientIllumZoneControlDataColorFixed>() == 128);
const _: () = assert!(size_of::<NvGpuClientIllumZoneControlDataRgbw>() == 128);
const _: () = assert!(size_of::<NvGpuClientIllumZoneControlDataSingleColor>() == 128);
const _: () = assert!(size_of::<NvGpuClientIllumZoneControlData>() == 128);
const _: () = assert!(size_of::<NvGpuClientIllumZoneControlV1>() == 200);
const _: () = assert!(size_of::<NvGpuClientIllumZoneControlParamsV1>() == 6476);

// Field offsets.
const _: () = assert!(offset_of!(NvGpuClientIllumDeviceInfoV1, ctrl_mode_mask) == 4);
const _: () = assert!(offset_of!(NvGpuClientIllumDeviceInfoV1, data) == 8);
const _: () = assert!(offset_of!(NvGpuClientIllumDeviceInfoV1, rsvd) == 72);
const _: () = assert!(offset_of!(NvGpuClientIllumDeviceInfoParamsV1, devices) == 72);
const _: () = assert!(offset_of!(NvGpuClientIllumZoneInfoV1, illum_device_idx) == 4);
const _: () = assert!(offset_of!(NvGpuClientIllumZoneInfoV1, prov_idx) == 5);
const _: () = assert!(offset_of!(NvGpuClientIllumZoneInfoV1, zone_location) == 8);
const _: () = assert!(offset_of!(NvGpuClientIllumZoneInfoV1, data) == 12);
const _: () = assert!(offset_of!(NvGpuClientIllumZoneInfoV1, rsvd) == 76);
const _: () = assert!(offset_of!(NvGpuClientIllumZoneInfoParamsV1, zones) == 72);
const _: () =
    assert!(offset_of!(NvGpuClientIllumZoneControlDataPiecewiseLinear, rise_time_ms) == 6);
const _: () = assert!(
    offset_of!(
        NvGpuClientIllumZoneControlDataPiecewiseLinear,
        phase_offset_ms
    ) == 16
);
const _: () = assert!(
    offset_of!(
        NvGpuClientIllumZoneControlDataPiecewiseLinearRgbw,
        piecewise_linear_data
    ) == 12
);
const _: () = assert!(offset_of!(NvGpuClientIllumZoneControlDataRgb, rsvd) == 64);
const _: () = assert!(offset_of!(NvGpuClientIllumZoneControlV1, ctrl_mode) == 4);
const _: () = assert!(offset_of!(NvGpuClientIllumZoneControlV1, data) == 8);
const _: () = assert!(offset_of!(NvGpuClientIllumZoneControlV1, rsvd) == 136);
const _: () = assert!(offset_of!(NvGpuClientIllumZoneControlParamsV1, flags) == 4);
const _: () =
    assert!(offset_of!(NvGpuClientIllumZoneControlParamsV1, num_illum_zones_control) == 8);
const _: () = assert!(offset_of!(NvGpuClientIllumZoneControlParamsV1, rsvd) == 12);
const _: () = assert!(offset_of!(NvGpuClientIllumZoneControlParamsV1, zones) == 76);

pub(crate) type FnQueryInterface = unsafe extern "C" fn(u32) -> *mut c_void;
pub(crate) type FnStatus = unsafe extern "C" fn() -> NvStatus;
pub(crate) type FnEnumPhysicalGpus =
    unsafe extern "C" fn(*mut NvPhysicalGpuHandle, *mut u32) -> NvStatus;
pub(crate) type FnGetFullName = unsafe extern "C" fn(NvPhysicalGpuHandle, *mut c_char) -> NvStatus;
pub(crate) type FnGetPciIdentifiers =
    unsafe extern "C" fn(NvPhysicalGpuHandle, *mut u32, *mut u32, *mut u32, *mut u32) -> NvStatus;
pub(crate) type FnGetBusId = unsafe extern "C" fn(NvPhysicalGpuHandle, *mut u32) -> NvStatus;
pub(crate) type FnIllumDevicesGetInfo =
    unsafe extern "C" fn(NvPhysicalGpuHandle, *mut NvGpuClientIllumDeviceInfoParamsV1) -> NvStatus;
pub(crate) type FnIllumZonesGetInfo =
    unsafe extern "C" fn(NvPhysicalGpuHandle, *mut NvGpuClientIllumZoneInfoParamsV1) -> NvStatus;
pub(crate) type FnIllumZonesControl =
    unsafe extern "C" fn(NvPhysicalGpuHandle, *mut NvGpuClientIllumZoneControlParamsV1) -> NvStatus;

/// Types whose all-zero bit pattern is a valid value.
///
/// # Safety
/// Implement only for `repr(C)` types built from integers, integer arrays and unions of
/// them (no pointers, references, `bool`s or enums with invalid values).
pub(crate) unsafe trait Zeroable: Sized {
    fn zeroed_box() -> Box<Self> {
        // SAFETY: the trait contract guarantees all-zero bytes are a valid `Self`.
        Box::new(unsafe { std::mem::zeroed() })
    }
}

// SAFETY: integers, integer arrays and unions of integer structs only.
unsafe impl Zeroable for NvGpuClientIllumDeviceInfoParamsV1 {}
// SAFETY: integers, integer arrays and unions of integer structs only.
unsafe impl Zeroable for NvGpuClientIllumZoneInfoParamsV1 {}
// SAFETY: integers, integer arrays and unions of integer structs only.
unsafe impl Zeroable for NvGpuClientIllumZoneControlParamsV1 {}
