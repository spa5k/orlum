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

use std::ffi::{c_char, c_void};
use std::fmt;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use orlum_core::{Caps, DeviceId, Error, ModeInfo, ModeParams, OutputFormat, Result, Rgb, Zone};
use windows::Win32::Foundation::{FreeLibrary, HMODULE};
use windows::Win32::System::LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows::core::w;

use self::ffi::*;

pub(super) mod i2c;

/// Driver name used with the `[drivers]` gate.
pub(super) const DRIVER: &str = "nvapi_illum";

/// Frame interval floor for GPU illumination writes.
pub(super) const MIN_FRAME_INTERVAL: Duration = Duration::from_millis(100);

/// Declarations matching NVIDIA's NVAPI SDK headers for 64-bit Windows (`#pragma pack(8)`,
/// which is natural alignment for every type here). Field names follow the header in snake
/// case. Sizes and field offsets are checked at compile time below.
#[allow(dead_code)]
pub(super) mod ffi {
    use std::ffi::{c_char, c_void};
    use std::mem::{offset_of, size_of};

    /// `NvAPI_Status`.
    pub type NvStatus = i32;
    /// `NvPhysicalGpuHandle` (opaque pointer).
    pub type NvPhysicalGpuHandle = *mut c_void;

    pub const NVAPI_OK: NvStatus = 0;
    pub const NVAPI_MAX_PHYSICAL_GPUS: usize = 64;
    pub const NVAPI_SHORT_STRING_MAX: usize = 64;
    pub const NV_GPU_CLIENT_ILLUM_DEVICE_NUM_DEVICES_MAX: usize = 32;
    pub const NV_GPU_CLIENT_ILLUM_ZONE_NUM_ZONES_MAX: usize = 32;
    pub const NV_GPU_CLIENT_ILLUM_CTRL_MODE_PIECEWISE_LINEAR_COLOR_ENDPOINTS: usize = 2;

    // Function ids (nvapi_interface.h).
    pub const ID_INITIALIZE: u32 = 0x0150_e828;
    pub const ID_UNLOAD: u32 = 0xd22b_dd7e;
    pub const ID_ENUM_PHYSICAL_GPUS: u32 = 0xe5ac_921f;
    pub const ID_GPU_GET_FULL_NAME: u32 = 0xceee_8e9f;
    pub const ID_GPU_GET_PCI_IDENTIFIERS: u32 = 0x2ddf_b66e;
    pub const ID_GPU_GET_BUS_ID: u32 = 0x1be0_b8e5;
    pub const ID_GPU_CLIENT_ILLUM_DEVICES_GET_INFO: u32 = 0xd410_0e58;
    pub const ID_GPU_CLIENT_ILLUM_ZONES_GET_INFO: u32 = 0x4b81_241b;
    pub const ID_GPU_CLIENT_ILLUM_ZONES_GET_CONTROL: u32 = 0x3dbf_5764;
    pub const ID_GPU_CLIENT_ILLUM_ZONES_SET_CONTROL: u32 = 0x197d_065e;

    // NV_GPU_CLIENT_ILLUM_CTRL_MODE (4-byte enum).
    pub const NV_GPU_CLIENT_ILLUM_CTRL_MODE_MANUAL: u32 = 0;
    pub const NV_GPU_CLIENT_ILLUM_CTRL_MODE_PIECEWISE_LINEAR: u32 = 1;
    pub const NV_GPU_CLIENT_ILLUM_CTRL_MODE_INVALID: u32 = 0xFF;

    // NV_GPU_CLIENT_ILLUM_ZONE_LOCATION (4-byte enum). Bits 1:0 number, 4:2 location,
    // 7:5 type (GPU / SLI).
    pub const NV_GPU_CLIENT_ILLUM_ZONE_LOCATION_GPU_TOP_0: u32 = 0x00;
    pub const NV_GPU_CLIENT_ILLUM_ZONE_LOCATION_GPU_FRONT_0: u32 = 0x08;
    pub const NV_GPU_CLIENT_ILLUM_ZONE_LOCATION_GPU_BACK_0: u32 = 0x0C;
    pub const NV_GPU_CLIENT_ILLUM_ZONE_LOCATION_SLI_TOP_0: u32 = 0x20;
    pub const NV_GPU_CLIENT_ILLUM_ZONE_LOCATION_INVALID: u32 = 0xFFFF_FFFF;

    // NV_GPU_CLIENT_ILLUM_DEVICE_TYPE (4-byte enum).
    pub const NV_GPU_CLIENT_ILLUM_DEVICE_TYPE_INVALID: u32 = 0;
    pub const NV_GPU_CLIENT_ILLUM_DEVICE_TYPE_MCUV10: u32 = 1;
    pub const NV_GPU_CLIENT_ILLUM_DEVICE_TYPE_GPIO_PWM_RGBW_V10: u32 = 2;
    pub const NV_GPU_CLIENT_ILLUM_DEVICE_TYPE_GPIO_PWM_SINGLE_COLOR_V10: u32 = 3;

    // NV_GPU_CLIENT_ILLUM_ZONE_TYPE (4-byte enum).
    pub const NV_GPU_CLIENT_ILLUM_ZONE_TYPE_INVALID: u32 = 0;
    pub const NV_GPU_CLIENT_ILLUM_ZONE_TYPE_RGB: u32 = 1;
    pub const NV_GPU_CLIENT_ILLUM_ZONE_TYPE_COLOR_FIXED: u32 = 2;
    pub const NV_GPU_CLIENT_ILLUM_ZONE_TYPE_RGBW: u32 = 3;
    pub const NV_GPU_CLIENT_ILLUM_ZONE_TYPE_SINGLE_COLOR: u32 = 4;

    /// `MAKE_NVAPI_VERSION(type, ver)`: `sizeof(type) | (ver << 16)`.
    pub const fn make_nvapi_version(size: usize, ver: u32) -> u32 {
        size as u32 | (ver << 16)
    }

    // ---- Illumination devices ---------------------------------------------------------

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct NvGpuClientIllumDeviceInfoDataMcuv10 {
        pub i2c_dev_idx: u8,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct NvGpuClientIllumDeviceInfoDataGpioPwmRgbw {
        pub gpio_pin_red: u8,
        pub gpio_pin_green: u8,
        pub gpio_pin_blue: u8,
        pub gpio_pin_white: u8,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct NvGpuClientIllumDeviceInfoDataGpioPwmSingleColor {
        pub gpio_pin_single_color: u8,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub union NvGpuClientIllumDeviceInfoData {
        pub mcuv10: NvGpuClientIllumDeviceInfoDataMcuv10,
        pub gpio_pwm_rgbwv10: NvGpuClientIllumDeviceInfoDataGpioPwmRgbw,
        pub gpio_pwm_single_colorv10: NvGpuClientIllumDeviceInfoDataGpioPwmSingleColor,
        pub rsvd: [u8; 64],
    }

    /// `NV_GPU_CLIENT_ILLUM_DEVICE_INFO_V1`.
    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct NvGpuClientIllumDeviceInfoV1 {
        pub device_type: u32,
        pub ctrl_mode_mask: u32,
        pub data: NvGpuClientIllumDeviceInfoData,
        pub rsvd: [u8; 64],
    }

    /// `NV_GPU_CLIENT_ILLUM_DEVICE_INFO_PARAMS_V1`.
    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct NvGpuClientIllumDeviceInfoParamsV1 {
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
    pub struct NvGpuClientIllumZoneInfoDataByte {
        pub rsvd: u8,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub union NvGpuClientIllumZoneInfoData {
        pub rgb: NvGpuClientIllumZoneInfoDataByte,
        pub rgbw: NvGpuClientIllumZoneInfoDataByte,
        pub single_color: NvGpuClientIllumZoneInfoDataByte,
        pub rsvd: [u8; 64],
    }

    /// `NV_GPU_CLIENT_ILLUM_ZONE_INFO_V1`.
    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct NvGpuClientIllumZoneInfoV1 {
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
    pub struct NvGpuClientIllumZoneInfoParamsV1 {
        pub version: u32,
        pub num_illum_zones: u32,
        pub rsvd: [u8; 64],
        pub zones: [NvGpuClientIllumZoneInfoV1; NV_GPU_CLIENT_ILLUM_ZONE_NUM_ZONES_MAX],
    }

    // ---- Illumination zone control ----------------------------------------------------

    /// `NV_GPU_CLIENT_ILLUM_ZONE_CONTROL_DATA_PIECEWISE_LINEAR`.
    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct NvGpuClientIllumZoneControlDataPiecewiseLinear {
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
    pub struct NvGpuClientIllumZoneControlDataManualRgbParams {
        pub color_r: u8,
        pub color_g: u8,
        pub color_b: u8,
        pub brightness_pct: u8,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct NvGpuClientIllumZoneControlDataManualRgb {
        pub rgb_params: NvGpuClientIllumZoneControlDataManualRgbParams,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct NvGpuClientIllumZoneControlDataPiecewiseLinearRgb {
        pub rgb_params: [NvGpuClientIllumZoneControlDataManualRgbParams;
            NV_GPU_CLIENT_ILLUM_CTRL_MODE_PIECEWISE_LINEAR_COLOR_ENDPOINTS],
        pub piecewise_linear_data: NvGpuClientIllumZoneControlDataPiecewiseLinear,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub union NvGpuClientIllumZoneControlDataRgbUnion {
        pub manual_rgb: NvGpuClientIllumZoneControlDataManualRgb,
        pub piecewise_linear_rgb: NvGpuClientIllumZoneControlDataPiecewiseLinearRgb,
        pub rsvd: [u8; 64],
    }

    /// `NV_GPU_CLIENT_ILLUM_ZONE_CONTROL_DATA_RGB`.
    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct NvGpuClientIllumZoneControlDataRgb {
        pub data: NvGpuClientIllumZoneControlDataRgbUnion,
        pub rsvd: [u8; 64],
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct NvGpuClientIllumZoneControlDataManualColorFixedParams {
        pub brightness_pct: u8,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct NvGpuClientIllumZoneControlDataManualColorFixed {
        pub color_fixed_params: NvGpuClientIllumZoneControlDataManualColorFixedParams,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct NvGpuClientIllumZoneControlDataPiecewiseLinearColorFixed {
        pub color_fixed_params: [NvGpuClientIllumZoneControlDataManualColorFixedParams;
            NV_GPU_CLIENT_ILLUM_CTRL_MODE_PIECEWISE_LINEAR_COLOR_ENDPOINTS],
        pub piecewise_linear_data: NvGpuClientIllumZoneControlDataPiecewiseLinear,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub union NvGpuClientIllumZoneControlDataColorFixedUnion {
        pub manual_color_fixed: NvGpuClientIllumZoneControlDataManualColorFixed,
        pub piecewise_linear_color_fixed: NvGpuClientIllumZoneControlDataPiecewiseLinearColorFixed,
        pub rsvd: [u8; 64],
    }

    /// `NV_GPU_CLIENT_ILLUM_ZONE_CONTROL_DATA_COLOR_FIXED`.
    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct NvGpuClientIllumZoneControlDataColorFixed {
        pub data: NvGpuClientIllumZoneControlDataColorFixedUnion,
        pub rsvd: [u8; 64],
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct NvGpuClientIllumZoneControlDataManualRgbwParams {
        pub color_r: u8,
        pub color_g: u8,
        pub color_b: u8,
        pub color_w: u8,
        pub brightness_pct: u8,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct NvGpuClientIllumZoneControlDataManualRgbw {
        pub rgbw_params: NvGpuClientIllumZoneControlDataManualRgbwParams,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct NvGpuClientIllumZoneControlDataPiecewiseLinearRgbw {
        pub rgbw_params: [NvGpuClientIllumZoneControlDataManualRgbwParams;
            NV_GPU_CLIENT_ILLUM_CTRL_MODE_PIECEWISE_LINEAR_COLOR_ENDPOINTS],
        pub piecewise_linear_data: NvGpuClientIllumZoneControlDataPiecewiseLinear,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub union NvGpuClientIllumZoneControlDataRgbwUnion {
        pub manual_rgbw: NvGpuClientIllumZoneControlDataManualRgbw,
        pub piecewise_linear_rgbw: NvGpuClientIllumZoneControlDataPiecewiseLinearRgbw,
        pub rsvd: [u8; 64],
    }

    /// `NV_GPU_CLIENT_ILLUM_ZONE_CONTROL_DATA_RGBW`.
    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct NvGpuClientIllumZoneControlDataRgbw {
        pub data: NvGpuClientIllumZoneControlDataRgbwUnion,
        pub rsvd: [u8; 64],
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct NvGpuClientIllumZoneControlDataManualSingleColorParams {
        pub brightness_pct: u8,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct NvGpuClientIllumZoneControlDataManualSingleColor {
        pub single_color_params: NvGpuClientIllumZoneControlDataManualSingleColorParams,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct NvGpuClientIllumZoneControlDataPiecewiseLinearSingleColor {
        pub single_color_params: [NvGpuClientIllumZoneControlDataManualSingleColorParams;
            NV_GPU_CLIENT_ILLUM_CTRL_MODE_PIECEWISE_LINEAR_COLOR_ENDPOINTS],
        pub piecewise_linear_data: NvGpuClientIllumZoneControlDataPiecewiseLinear,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub union NvGpuClientIllumZoneControlDataSingleColorUnion {
        pub manual_single_color: NvGpuClientIllumZoneControlDataManualSingleColor,
        pub piecewise_linear_single_color:
            NvGpuClientIllumZoneControlDataPiecewiseLinearSingleColor,
        pub rsvd: [u8; 64],
    }

    /// `NV_GPU_CLIENT_ILLUM_ZONE_CONTROL_DATA_SINGLE_COLOR`.
    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct NvGpuClientIllumZoneControlDataSingleColor {
        pub data: NvGpuClientIllumZoneControlDataSingleColorUnion,
        pub rsvd: [u8; 64],
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub union NvGpuClientIllumZoneControlData {
        pub rgb: NvGpuClientIllumZoneControlDataRgb,
        pub color_fixed: NvGpuClientIllumZoneControlDataColorFixed,
        pub rgbw: NvGpuClientIllumZoneControlDataRgbw,
        pub single_color: NvGpuClientIllumZoneControlDataSingleColor,
        pub rsvd: [u8; 64],
    }

    /// `NV_GPU_CLIENT_ILLUM_ZONE_CONTROL_V1`.
    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct NvGpuClientIllumZoneControlV1 {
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
    pub struct NvGpuClientIllumZoneControlParamsV1 {
        pub version: u32,
        pub flags: u32,
        pub num_illum_zones_control: u32,
        pub rsvd: [u8; 64],
        pub zones: [NvGpuClientIllumZoneControlV1; NV_GPU_CLIENT_ILLUM_ZONE_NUM_ZONES_MAX],
    }

    /// Bit 0 of [`NvGpuClientIllumZoneControlParamsV1::flags`].
    pub const B_DEFAULT: u32 = 1;

    pub const NV_GPU_CLIENT_ILLUM_DEVICE_INFO_PARAMS_VER_1: u32 =
        make_nvapi_version(size_of::<NvGpuClientIllumDeviceInfoParamsV1>(), 1);
    pub const NV_GPU_CLIENT_ILLUM_ZONE_INFO_PARAMS_VER_1: u32 =
        make_nvapi_version(size_of::<NvGpuClientIllumZoneInfoParamsV1>(), 1);
    pub const NV_GPU_CLIENT_ILLUM_ZONE_CONTROL_PARAMS_VER_1: u32 =
        make_nvapi_version(size_of::<NvGpuClientIllumZoneControlParamsV1>(), 1);

    // Sizes (64-bit Windows, computed by hand from the header; see the protocol notes).
    const _: () = assert!(size_of::<NvGpuClientIllumDeviceInfoV1>() == 136);
    const _: () = assert!(size_of::<NvGpuClientIllumDeviceInfoParamsV1>() == 4424);
    const _: () = assert!(size_of::<NvGpuClientIllumZoneInfoV1>() == 140);
    const _: () = assert!(size_of::<NvGpuClientIllumZoneInfoParamsV1>() == 4552);
    const _: () = assert!(size_of::<NvGpuClientIllumZoneControlDataPiecewiseLinear>() == 20);
    const _: () = assert!(size_of::<NvGpuClientIllumZoneControlDataPiecewiseLinearRgb>() == 28);
    const _: () =
        assert!(size_of::<NvGpuClientIllumZoneControlDataPiecewiseLinearColorFixed>() == 24);
    const _: () = assert!(size_of::<NvGpuClientIllumZoneControlDataManualRgbwParams>() == 5);
    const _: () = assert!(size_of::<NvGpuClientIllumZoneControlDataPiecewiseLinearRgbw>() == 32);
    const _: () =
        assert!(size_of::<NvGpuClientIllumZoneControlDataPiecewiseLinearSingleColor>() == 24);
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

    pub type FnQueryInterface = unsafe extern "C" fn(u32) -> *mut c_void;
    pub type FnStatus = unsafe extern "C" fn() -> NvStatus;
    pub type FnEnumPhysicalGpus =
        unsafe extern "C" fn(*mut NvPhysicalGpuHandle, *mut u32) -> NvStatus;
    pub type FnGetFullName = unsafe extern "C" fn(NvPhysicalGpuHandle, *mut c_char) -> NvStatus;
    pub type FnGetPciIdentifiers = unsafe extern "C" fn(
        NvPhysicalGpuHandle,
        *mut u32,
        *mut u32,
        *mut u32,
        *mut u32,
    ) -> NvStatus;
    pub type FnGetBusId = unsafe extern "C" fn(NvPhysicalGpuHandle, *mut u32) -> NvStatus;
    pub type FnIllumDevicesGetInfo = unsafe extern "C" fn(
        NvPhysicalGpuHandle,
        *mut NvGpuClientIllumDeviceInfoParamsV1,
    ) -> NvStatus;
    pub type FnIllumZonesGetInfo = unsafe extern "C" fn(
        NvPhysicalGpuHandle,
        *mut NvGpuClientIllumZoneInfoParamsV1,
    ) -> NvStatus;
    pub type FnIllumZonesControl = unsafe extern "C" fn(
        NvPhysicalGpuHandle,
        *mut NvGpuClientIllumZoneControlParamsV1,
    ) -> NvStatus;

    /// Types whose all-zero bit pattern is a valid value.
    ///
    /// # Safety
    /// Implement only for `repr(C)` types built from integers, integer arrays and unions of
    /// them (no pointers, references, `bool`s or enums with invalid values).
    pub unsafe trait Zeroable: Sized {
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
}

/// How a zone takes colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ZoneColor {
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
pub(super) struct IllumZone {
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
pub(super) fn zones_from_info(info: &NvGpuClientIllumZoneInfoParamsV1) -> Vec<IllumZone> {
    let n = (info.num_illum_zones as usize).min(NV_GPU_CLIENT_ILLUM_ZONE_NUM_ZONES_MAX);
    expose(
        info.zones[..n]
            .iter()
            .map(|z| (z.zone_type, Some(z.zone_location))),
    )
}

/// Exposed zones from `NvAPI_GPU_ClientIllumZonesGetControl` (no locations): the fallback
/// when the info call is missing or fails.
pub(super) fn zones_from_control(ctrl: &NvGpuClientIllumZoneControlParamsV1) -> Vec<IllumZone> {
    let n = (ctrl.num_illum_zones_control as usize).min(NV_GPU_CLIENT_ILLUM_ZONE_NUM_ZONES_MAX);
    expose(ctrl.zones[..n].iter().map(|z| (z.zone_type, None)))
}

/// Keep only the zones whose type in the control struct matches (what can be written).
fn retain_controllable(zones: &mut Vec<IllumZone>, ctrl: &NvGpuClientIllumZoneControlParamsV1) {
    let n = (ctrl.num_illum_zones_control as usize).min(NV_GPU_CLIENT_ILLUM_ZONE_NUM_ZONES_MAX);
    zones.retain(|z| z.index < n && ctrl.zones[z.index].zone_type == z.color.zone_type());
}

/// Single-colour brightness (0..=100) for an RGB colour: its brightest channel.
fn single_brightness(c: Rgb) -> u8 {
    let max = u16::from(c.r.max(c.g).max(c.b));
    ((max * 100 + 127) / 255) as u8
}

/// Write one colour per exposed zone into a control struct read with `GetControl`
/// (read-modify-write). Sets the manual mode and the colour data of the exposed zones only,
/// at 100 % brightness (single-colour zones: brightness from the colour), and selects the
/// active settings (`bDefault = 0`). Every other byte is left as read.
pub(super) fn apply_frame(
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
pub(super) struct Lighting {
    pub zones: Vec<Zone>,
    pub modes: Vec<ModeInfo>,
    pub caps: Caps,
    pub min_frame_interval: Duration,
}

/// Zones, modes and caps for the exposed zones. Without zones: exactly the zoneless,
/// read-only sensor device (no zones or modes, default caps, 1 s frame interval).
pub(super) fn lighting(zones: &[IllumZone]) -> Result<Lighting> {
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
pub(super) fn partner_name(subsystem_vendor: u16) -> Option<&'static str> {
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
pub(super) fn partner_model(subsystem_id: u32) -> String {
    let vendor = (subsystem_id & 0xFFFF) as u16;
    let device = (subsystem_id >> 16) as u16;
    match partner_name(vendor) {
        Some(p) => format!("{p} {vendor:04x}:{device:04x}"),
        None => format!("{vendor:04x}:{device:04x}"),
    }
}

/// Opaque physical GPU handle.
#[derive(Debug, Clone, Copy)]
pub(super) struct GpuHandle(NvPhysicalGpuHandle);

// SAFETY: the handle is an opaque token that is only passed back to NVAPI, always under
// `NvApi::calls`; NVAPI handles are process-wide and not tied to a thread.
unsafe impl Send for GpuHandle {}
// SAFETY: as above; the handle is never dereferenced by Orlum.
unsafe impl Sync for GpuHandle {}

/// PCI identifiers of a GPU (`NvAPI_GPU_GetPCIIdentifiers`).
#[derive(Debug, Clone, Copy)]
pub(super) struct PciIds {
    /// Device id (high 16 bits) and vendor id (low 16 bits).
    pub device_id: u32,
    /// Subsystem device id (high 16 bits) and subsystem vendor id (low 16 bits).
    pub subsystem_id: u32,
    pub revision_id: u32,
    pub ext_device_id: u32,
}

/// The loaded library and the entry points Orlum uses.
pub(super) struct NvApi {
    module: HMODULE,
    /// NVAPI does not document thread safety, so every call is serialised.
    calls: Mutex<()>,
    unload: FnStatus,
    enum_gpus: FnEnumPhysicalGpus,
    bus_id: FnGetBusId,
    pci_ids: FnGetPciIdentifiers,
    full_name: Option<FnGetFullName>,
    devices_info: Option<FnIllumDevicesGetInfo>,
    zones_info: Option<FnIllumZonesGetInfo>,
    zones_get: Option<FnIllumZonesControl>,
    zones_set: Option<FnIllumZonesControl>,
    /// `NvAPI_I2CWriteEx` / `NvAPI_I2CReadEx` (`i2c.rs`); missing means no I2C.
    i2c_write: Option<i2c::FnI2cEx>,
    i2c_read: Option<i2c::FnI2cEx>,
}

// SAFETY: the struct holds a module handle and plain function pointers into that module,
// which stays loaded until `Drop`; all calls are serialised by `calls`.
unsafe impl Send for NvApi {}
// SAFETY: as above.
unsafe impl Sync for NvApi {}

impl fmt::Debug for NvApi {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NvApi").finish_non_exhaustive()
    }
}

fn nvapi_err(what: &str, code: NvStatus) -> Error {
    Error::device_io(format!("{what} failed (NVAPI status {code})"))
}

/// Resolve a function by id.
///
/// # Safety
/// `query` must be the loaded library's `nvapi_QueryInterface` and `T` the function pointer
/// type of the function with that id.
unsafe fn by_id<T: Copy>(query: FnQueryInterface, id: u32) -> Option<T> {
    // SAFETY: `query` is `nvapi_QueryInterface` (caller contract); it takes an id and
    // returns a code pointer or null.
    let p = unsafe { query(id) };
    if p.is_null() {
        return None;
    }
    debug_assert_eq!(size_of::<T>(), size_of_val(&p));
    // SAFETY: `p` is a non-null code pointer and `T` is that function's pointer type
    // (caller contract), the same size as a data pointer on Windows.
    Some(unsafe { std::mem::transmute_copy::<*mut c_void, T>(&p) })
}

impl NvApi {
    /// Load `nvapi64.dll` from System32 and initialise it. Calls nothing on any GPU.
    pub(super) fn load() -> Result<Self> {
        // SAFETY: the name is a NUL-terminated literal; the search is restricted to System32.
        let module =
            unsafe { LoadLibraryExW(w!("nvapi64.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) }
                .map_err(|e| Error::unsupported(format!("nvapi64.dll is not available: {e}")))?;
        // SAFETY: `module` is loaded; `nvapi_QueryInterface` takes a u32 id and returns a
        // pointer.
        let query: Option<FnQueryInterface> =
            unsafe { super::nvml::sym(module, c"nvapi_QueryInterface") };
        let resolved = query.and_then(|q| {
            // SAFETY: `q` is `nvapi_QueryInterface` and each target type matches the
            // header's prototype for that id.
            unsafe {
                let init: FnStatus = by_id(q, ID_INITIALIZE)?;
                Some((
                    init,
                    Self {
                        module,
                        calls: Mutex::new(()),
                        unload: by_id(q, ID_UNLOAD)?,
                        enum_gpus: by_id(q, ID_ENUM_PHYSICAL_GPUS)?,
                        bus_id: by_id(q, ID_GPU_GET_BUS_ID)?,
                        pci_ids: by_id(q, ID_GPU_GET_PCI_IDENTIFIERS)?,
                        full_name: by_id(q, ID_GPU_GET_FULL_NAME),
                        devices_info: by_id(q, ID_GPU_CLIENT_ILLUM_DEVICES_GET_INFO),
                        zones_info: by_id(q, ID_GPU_CLIENT_ILLUM_ZONES_GET_INFO),
                        zones_get: by_id(q, ID_GPU_CLIENT_ILLUM_ZONES_GET_CONTROL),
                        zones_set: by_id(q, ID_GPU_CLIENT_ILLUM_ZONES_SET_CONTROL),
                        i2c_write: by_id(q, i2c::ID_I2C_WRITE_EX),
                        i2c_read: by_id(q, i2c::ID_I2C_READ_EX),
                    },
                ))
            }
        });
        let Some((init, lib)) = resolved else {
            // SAFETY: `module` was loaded above and nothing from it is in use; no `NvApi`
            // escaped, so `Drop` (which unloads) does not run.
            let _ = unsafe { FreeLibrary(module) };
            return Err(Error::unsupported("nvapi64.dll lacks a required function"));
        };
        // SAFETY: the resolved `NvAPI_Initialize` takes no arguments.
        let rc = unsafe { init() };
        if rc != NVAPI_OK {
            // Initialise failed, so unload must not run: skip `Drop`, free the module only.
            std::mem::forget(lib);
            // SAFETY: `module` was loaded above and nothing from it is in use.
            let _ = unsafe { FreeLibrary(module) };
            return Err(nvapi_err("NvAPI_Initialize", rc));
        }
        Ok(lib)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, ()> {
        self.calls
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Physical GPU handles.
    pub(super) fn gpus(&self) -> Result<Vec<GpuHandle>> {
        let mut handles: [NvPhysicalGpuHandle; NVAPI_MAX_PHYSICAL_GPUS] =
            [std::ptr::null_mut(); NVAPI_MAX_PHYSICAL_GPUS];
        let mut count: u32 = 0;
        let _g = self.lock();
        // SAFETY: `handles` has room for NVAPI_MAX_PHYSICAL_GPUS handles as the prototype
        // requires and `count` is a valid out pointer.
        let rc = unsafe { (self.enum_gpus)(handles.as_mut_ptr(), &raw mut count) };
        if rc != NVAPI_OK {
            return Err(nvapi_err("NvAPI_EnumPhysicalGPUs", rc));
        }
        let n = (count as usize).min(NVAPI_MAX_PHYSICAL_GPUS);
        Ok(handles[..n].iter().map(|&h| GpuHandle(h)).collect())
    }

    /// PCI bus number of a GPU.
    pub(super) fn bus_id(&self, gpu: GpuHandle) -> Result<u32> {
        let mut bus: u32 = 0;
        let _g = self.lock();
        // SAFETY: `gpu` came from NvAPI_EnumPhysicalGPUs; `bus` is a valid out pointer.
        let rc = unsafe { (self.bus_id)(gpu.0, &raw mut bus) };
        if rc != NVAPI_OK {
            return Err(nvapi_err("NvAPI_GPU_GetBusId", rc));
        }
        Ok(bus)
    }

    /// The physical GPU on PCI bus `bus` (the NVML GPU match) and its enumeration index.
    pub(super) fn gpu_on_bus(&self, bus: u32) -> Result<Option<(GpuHandle, usize)>> {
        for (index, gpu) in self.gpus()?.into_iter().enumerate() {
            if self.bus_id(gpu).ok() == Some(bus) {
                return Ok(Some((gpu, index)));
            }
        }
        Ok(None)
    }

    pub(super) fn pci_identifiers(&self, gpu: GpuHandle) -> Result<PciIds> {
        let mut ids = PciIds {
            device_id: 0,
            subsystem_id: 0,
            revision_id: 0,
            ext_device_id: 0,
        };
        let _g = self.lock();
        // SAFETY: `gpu` came from NVAPI; the four out pointers are valid.
        let rc = unsafe {
            (self.pci_ids)(
                gpu.0,
                &raw mut ids.device_id,
                &raw mut ids.subsystem_id,
                &raw mut ids.revision_id,
                &raw mut ids.ext_device_id,
            )
        };
        if rc != NVAPI_OK {
            return Err(nvapi_err("NvAPI_GPU_GetPCIIdentifiers", rc));
        }
        Ok(ids)
    }

    pub(super) fn full_name(&self, gpu: GpuHandle) -> Option<String> {
        let f = self.full_name?;
        let mut buf = [0 as c_char; NVAPI_SHORT_STRING_MAX];
        let _g = self.lock();
        // SAFETY: `buf` is an NvAPI_ShortString (64 bytes) as the prototype requires.
        let rc = unsafe { f(gpu.0, buf.as_mut_ptr()) };
        (rc == NVAPI_OK).then(|| super::nvml::c_buf(&buf))
    }

    pub(super) fn illum_devices_info(
        &self,
        gpu: GpuHandle,
    ) -> Result<Box<NvGpuClientIllumDeviceInfoParamsV1>> {
        let f = self
            .devices_info
            .ok_or_else(|| Error::unsupported("NvAPI_GPU_ClientIllumDevicesGetInfo is missing"))?;
        let mut p = NvGpuClientIllumDeviceInfoParamsV1::zeroed_box();
        p.version = NV_GPU_CLIENT_ILLUM_DEVICE_INFO_PARAMS_VER_1;
        let _g = self.lock();
        // SAFETY: `p` is a writable, versioned struct of the header's layout.
        let rc = unsafe { f(gpu.0, &raw mut *p) };
        if rc != NVAPI_OK {
            return Err(nvapi_err("NvAPI_GPU_ClientIllumDevicesGetInfo", rc));
        }
        Ok(p)
    }

    pub(super) fn illum_zones_info(
        &self,
        gpu: GpuHandle,
    ) -> Result<Box<NvGpuClientIllumZoneInfoParamsV1>> {
        let f = self
            .zones_info
            .ok_or_else(|| Error::unsupported("NvAPI_GPU_ClientIllumZonesGetInfo is missing"))?;
        let mut p = NvGpuClientIllumZoneInfoParamsV1::zeroed_box();
        p.version = NV_GPU_CLIENT_ILLUM_ZONE_INFO_PARAMS_VER_1;
        let _g = self.lock();
        // SAFETY: `p` is a writable, versioned struct of the header's layout.
        let rc = unsafe { f(gpu.0, &raw mut *p) };
        if rc != NVAPI_OK {
            return Err(nvapi_err("NvAPI_GPU_ClientIllumZonesGetInfo", rc));
        }
        Ok(p)
    }

    /// Current (active, `bDefault = 0`) zone control. Fails when the set call is missing,
    /// so a zone list built from it is always writable.
    pub(super) fn illum_zones_control(
        &self,
        gpu: GpuHandle,
    ) -> Result<Box<NvGpuClientIllumZoneControlParamsV1>> {
        let (Some(f), Some(_)) = (self.zones_get, self.zones_set) else {
            return Err(Error::unsupported(
                "NvAPI_GPU_ClientIllumZonesGetControl/SetControl are missing",
            ));
        };
        let mut p = NvGpuClientIllumZoneControlParamsV1::zeroed_box();
        p.version = NV_GPU_CLIENT_ILLUM_ZONE_CONTROL_PARAMS_VER_1;
        p.flags &= !B_DEFAULT;
        let _g = self.lock();
        // SAFETY: `p` is a writable, versioned struct of the header's layout.
        let rc = unsafe { f(gpu.0, &raw mut *p) };
        if rc != NVAPI_OK {
            return Err(nvapi_err("NvAPI_GPU_ClientIllumZonesGetControl", rc));
        }
        Ok(p)
    }

    /// Write zone control to the active settings. Refuses anything with `bDefault` set.
    fn set_illum_zones_control(
        &self,
        gpu: GpuHandle,
        p: &mut NvGpuClientIllumZoneControlParamsV1,
    ) -> Result<()> {
        let f = self
            .zones_set
            .ok_or_else(|| Error::unsupported("NvAPI_GPU_ClientIllumZonesSetControl is missing"))?;
        if p.flags & B_DEFAULT != 0 || p.version != NV_GPU_CLIENT_ILLUM_ZONE_CONTROL_PARAMS_VER_1 {
            return Err(Error::internal(
                "refusing to write GPU illumination defaults or an unversioned struct",
            ));
        }
        let _g = self.lock();
        // SAFETY: `p` is a versioned struct of the header's layout, read with GetControl and
        // changed only in the colour data of exposed zones.
        let rc = unsafe { f(gpu.0, p) };
        if rc != NVAPI_OK {
            return Err(nvapi_err("NvAPI_GPU_ClientIllumZonesSetControl", rc));
        }
        Ok(())
    }
}

impl Drop for NvApi {
    fn drop(&mut self) {
        let _g = self.lock();
        // SAFETY: initialise succeeded for every constructed `NvApi` (see `load`); unload is
        // called once. The module is released only when unload succeeded, so nothing NVAPI
        // still holds can point into a freed module.
        unsafe {
            if (self.unload)() == NVAPI_OK {
                let _ = FreeLibrary(self.module);
            }
        }
    }
}

/// Writable illumination of one GPU.
pub(super) struct Illumination {
    api: Arc<NvApi>,
    gpu: GpuHandle,
    zones: Vec<IllumZone>,
    last: Option<Vec<Rgb>>,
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

/// What NVAPI adds to an NVML GPU device.
#[derive(Default)]
pub(super) struct Board {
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
pub(super) fn probe_board(api: &Arc<NvApi>, bus: u32, id: &DeviceId, illum: bool) -> Board {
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

#[cfg(test)]
mod tests {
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
        unsafe {
            std::slice::from_raw_parts(std::ptr::from_ref::<T>(v).cast::<u8>(), size_of::<T>())
        }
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
}
