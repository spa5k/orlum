// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Declarations matching AMD's ADLX SDK headers for 64-bit Windows. Names follow the headers
//! in snake case. `__stdcall` and `__cdecl` are the same convention on x64; methods use
//! `extern "system"` (`ADLX_STD_CALL`) and exports `extern "C"` (`ADLX_CDECL_CALL`). Vtable
//! slots Orlum never calls are `Slot` placeholders so every used slot stays at its
//! header position; the tests check each slot offset.

use std::ffi::{c_char, c_long, c_void};

/// `ADLX_RESULT` (a C enum: `int`).
pub(crate) type AdlxResult = i32;
pub(crate) const ADLX_OK: AdlxResult = 0;
pub(crate) const ADLX_ALREADY_ENABLED: AdlxResult = 1;
pub(crate) const ADLX_ALREADY_INITIALIZED: AdlxResult = 2;
pub(crate) const ADLX_FAIL: AdlxResult = 3;
pub(crate) const ADLX_INVALID_ARGS: AdlxResult = 4;
pub(crate) const ADLX_BAD_VER: AdlxResult = 5;
pub(crate) const ADLX_UNKNOWN_INTERFACE: AdlxResult = 6;
pub(crate) const ADLX_TERMINATED: AdlxResult = 7;
pub(crate) const ADLX_ADL_INIT_ERROR: AdlxResult = 8;
pub(crate) const ADLX_NOT_FOUND: AdlxResult = 9;
pub(crate) const ADLX_INVALID_OBJECT: AdlxResult = 10;
pub(crate) const ADLX_ORPHAN_OBJECTS: AdlxResult = 11;
pub(crate) const ADLX_NOT_SUPPORTED: AdlxResult = 12;
pub(crate) const ADLX_PENDING_OPERATION: AdlxResult = 13;
pub(crate) const ADLX_GPU_INACTIVE: AdlxResult = 14;
pub(crate) const ADLX_GPU_IN_USE: AdlxResult = 15;
pub(crate) const ADLX_TIMEOUT_OPERATION: AdlxResult = 16;
pub(crate) const ADLX_NOT_ACTIVE: AdlxResult = 17;
pub(crate) const ADLX_RESET_NEEDED: AdlxResult = 18;

/// `ADLX_SUCCEEDED(x)`.
pub(crate) const fn succeeded(r: AdlxResult) -> bool {
    matches!(r, ADLX_OK | ADLX_ALREADY_ENABLED | ADLX_ALREADY_INITIALIZED)
}

/// `adlx_bool` in C (`adlx_uint8`).
pub(crate) type AdlxBool = u8;
/// `adlx_long` (`long`, 32 bits on Windows).
pub(crate) type AdlxLong = c_long;

/// `ADLX_I2C_LINE` (a C enum: `int`).
pub(crate) type AdlxI2cLine = i32;
pub(crate) const I2C_LINE_OEM: AdlxI2cLine = 1;
pub(crate) const I2C_LINE_OD_CONTROL: AdlxI2cLine = 2;
pub(crate) const I2C_LINE_OEM2: AdlxI2cLine = 3;
pub(crate) const I2C_LINE_OEM3: AdlxI2cLine = 4;
pub(crate) const I2C_LINE_OEM4: AdlxI2cLine = 5;
pub(crate) const I2C_LINE_OEM5: AdlxI2cLine = 6;
pub(crate) const I2C_LINE_OEM6: AdlxI2cLine = 7;

/// `ADLX_MAKE_FULL_VER`.
pub(crate) const fn make_full_ver(major: u64, minor: u64, release: u64, build: u64) -> u64 {
    (major << 48) | (minor << 32) | (release << 16) | build
}
/// The SDK version Orlum declares to `ADLXInitialize`: tag `v1.0` (1.0.5.30), the
/// oldest SDK whose layouts of every interface used here match the current headers.
pub(crate) const ADLX_VERSION_USED: u64 = make_full_ver(1, 0, 5, 30);

/// A vtable slot Orlum never calls (one code pointer).
pub(crate) type Slot = *const c_void;

pub(crate) type FnQueryFullVersion = unsafe extern "C" fn(full_version: *mut u64) -> AdlxResult;
pub(crate) type FnQueryVersion = unsafe extern "C" fn(version: *mut *const c_char) -> AdlxResult;
pub(crate) type FnInitialize =
    unsafe extern "C" fn(version: u64, system: *mut *mut IADLXSystem) -> AdlxResult;
pub(crate) type FnTerminate = unsafe extern "C" fn() -> AdlxResult;

/// `IADLXSystem` (not reference counted; valid until `ADLXTerminate`).
#[repr(C)]
pub(crate) struct IADLXSystem {
    pub vtbl: *const IADLXSystemVtbl,
}

#[repr(C)]
pub(crate) struct IADLXSystemVtbl {
    pub get_hybrid_graphics_type: Slot,
    pub get_gpus: unsafe extern "system" fn(
        this: *mut IADLXSystem,
        gpus: *mut *mut IADLXGPUList,
    ) -> AdlxResult,
    pub query_interface: Slot,
    pub get_displays_services: Slot,
    pub get_desktops_services: Slot,
    pub get_gpus_changed_handling: Slot,
    pub enable_log: Slot,
    pub get_3d_settings_services: Slot,
    pub get_gpu_tuning_services: Slot,
    pub get_performance_monitoring_services: unsafe extern "system" fn(
        this: *mut IADLXSystem,
        services: *mut *mut IADLXPerformanceMonitoringServices,
    ) -> AdlxResult,
    pub total_system_ram: Slot,
    pub get_i2c: unsafe extern "system" fn(
        this: *mut IADLXSystem,
        gpu: *mut IADLXGPU,
        i2c: *mut *mut IADLXI2C,
    ) -> AdlxResult,
}

/// `IADLXGPU : IADLXInterface`.
#[repr(C)]
pub(crate) struct IADLXGPU {
    pub vtbl: *const IADLXGPUVtbl,
}

pub(crate) type FnGpuString =
    unsafe extern "system" fn(this: *mut IADLXGPU, value: *mut *const c_char) -> AdlxResult;

#[repr(C)]
pub(crate) struct IADLXGPUVtbl {
    pub acquire: Slot,
    pub release: unsafe extern "system" fn(this: *mut IADLXGPU) -> AdlxLong,
    pub query_interface: Slot,
    pub vendor_id: FnGpuString,
    pub asic_family_type: Slot,
    pub gpu_type: Slot,
    pub is_external: Slot,
    pub name: FnGpuString,
    pub driver_path: Slot,
    pub pnp_string: FnGpuString,
    pub has_desktops: Slot,
    pub total_vram: Slot,
    pub vram_type: Slot,
    pub bios_info: unsafe extern "system" fn(
        this: *mut IADLXGPU,
        part_number: *mut *const c_char,
        version: *mut *const c_char,
        date: *mut *const c_char,
    ) -> AdlxResult,
    pub device_id: FnGpuString,
    pub revision_id: FnGpuString,
    pub sub_system_id: FnGpuString,
    pub sub_system_vendor_id: FnGpuString,
    pub unique_id: unsafe extern "system" fn(this: *mut IADLXGPU, id: *mut i32) -> AdlxResult,
}

/// `IADLXGPUList : IADLXList : IADLXInterface`.
#[repr(C)]
pub(crate) struct IADLXGPUList {
    pub vtbl: *const IADLXGPUListVtbl,
}

#[repr(C)]
pub(crate) struct IADLXGPUListVtbl {
    pub acquire: Slot,
    pub release: unsafe extern "system" fn(this: *mut IADLXGPUList) -> AdlxLong,
    pub query_interface: Slot,
    pub size: unsafe extern "system" fn(this: *mut IADLXGPUList) -> u32,
    pub empty: Slot,
    pub begin: Slot,
    pub end: Slot,
    pub at: Slot,
    pub clear: Slot,
    pub remove_back: Slot,
    pub add_back: Slot,
    pub at_gpu_list: unsafe extern "system" fn(
        this: *mut IADLXGPUList,
        location: u32,
        gpu: *mut *mut IADLXGPU,
    ) -> AdlxResult,
    pub add_back_gpu_list: Slot,
}

/// `IADLXI2C : IADLXInterface`. Addresses are 7-bit addresses shifted left by one.
#[repr(C)]
pub(crate) struct IADLXI2C {
    pub vtbl: *const IADLXI2CVtbl,
}

pub(crate) type FnI2cTransfer = unsafe extern "system" fn(
    this: *mut IADLXI2C,
    line: AdlxI2cLine,
    speed_khz: i32,
    address: i32,
    offset: i32,
    data_size: i32,
    data: *mut u8,
) -> AdlxResult;

#[repr(C)]
pub(crate) struct IADLXI2CVtbl {
    pub acquire: Slot,
    pub release: unsafe extern "system" fn(this: *mut IADLXI2C) -> AdlxLong,
    pub query_interface: Slot,
    pub version: unsafe extern "system" fn(
        this: *mut IADLXI2C,
        major: *mut i32,
        minor: *mut i32,
    ) -> AdlxResult,
    pub is_supported: unsafe extern "system" fn(
        this: *mut IADLXI2C,
        line: AdlxI2cLine,
        address: i32,
        supported: *mut AdlxBool,
    ) -> AdlxResult,
    pub read: FnI2cTransfer,
    pub repeated_start_read: Slot,
    pub write: FnI2cTransfer,
}

/// `IADLXPerformanceMonitoringServices : IADLXInterface`.
#[repr(C)]
pub(crate) struct IADLXPerformanceMonitoringServices {
    pub vtbl: *const IADLXPerformanceMonitoringServicesVtbl,
}

#[repr(C)]
pub(crate) struct IADLXPerformanceMonitoringServicesVtbl {
    pub acquire: Slot,
    pub release:
        unsafe extern "system" fn(this: *mut IADLXPerformanceMonitoringServices) -> AdlxLong,
    pub query_interface: Slot,
    pub get_sampling_interval_range: Slot,
    pub set_sampling_interval: Slot,
    pub get_sampling_interval: Slot,
    pub get_max_performance_metrics_history_size_range: Slot,
    pub set_max_performance_metrics_history_size: Slot,
    pub get_max_performance_metrics_history_size: Slot,
    pub clear_performance_metrics_history: Slot,
    pub get_current_performance_metrics_history_size: Slot,
    pub start_performance_metrics_tracking: Slot,
    pub stop_performance_metrics_tracking: Slot,
    pub get_all_metrics_history: Slot,
    pub get_gpu_metrics_history: Slot,
    pub get_system_metrics_history: Slot,
    pub get_fps_history: Slot,
    pub get_current_all_metrics: Slot,
    pub get_current_gpu_metrics: unsafe extern "system" fn(
        this: *mut IADLXPerformanceMonitoringServices,
        gpu: *mut IADLXGPU,
        metrics: *mut *mut IADLXGPUMetrics,
    ) -> AdlxResult,
    pub get_current_system_metrics: Slot,
    pub get_current_fps: Slot,
    pub get_supported_gpu_metrics: Slot,
    pub get_supported_system_metrics: Slot,
}

/// `IADLXGPUMetrics : IADLXInterface` (the v1.0 slots; later SDKs append more).
#[repr(C)]
pub(crate) struct IADLXGPUMetrics {
    pub vtbl: *const IADLXGPUMetricsVtbl,
}

pub(crate) type FnMetricDouble =
    unsafe extern "system" fn(this: *mut IADLXGPUMetrics, data: *mut f64) -> AdlxResult;
pub(crate) type FnMetricInt =
    unsafe extern "system" fn(this: *mut IADLXGPUMetrics, data: *mut i32) -> AdlxResult;

#[repr(C)]
pub(crate) struct IADLXGPUMetricsVtbl {
    pub acquire: Slot,
    pub release: unsafe extern "system" fn(this: *mut IADLXGPUMetrics) -> AdlxLong,
    pub query_interface: Slot,
    pub time_stamp: Slot,
    pub gpu_usage: FnMetricDouble,
    pub gpu_clock_speed: Slot,
    pub gpu_vram_clock_speed: Slot,
    pub gpu_temperature: FnMetricDouble,
    pub gpu_hotspot_temperature: Slot,
    pub gpu_power: Slot,
    pub gpu_total_board_power: Slot,
    pub gpu_fan_speed: FnMetricInt,
    pub gpu_vram: Slot,
    pub gpu_voltage: Slot,
}
