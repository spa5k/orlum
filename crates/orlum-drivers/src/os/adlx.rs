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

use std::ffi::{CStr, c_char};
use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use orlum_core::property::ids;
use orlum_core::{
    DeviceId, DeviceInfo, DeviceKind, Error, ModeSettings, ParamValue, PropertyGroup, PropertySpec,
    PropertyUnit, Result,
};
use windows::Win32::Foundation::{FreeLibrary, HMODULE};
use windows::Win32::System::LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows::core::{PCWSTR, w};

use self::ffi::*;
use super::nvml::sym;
use crate::gpu_i2c::{self, CardMatch, GpuI2cDriver, GpuLighting, PciIds};
use crate::i2c::{self as bus, I2cBus, I2cOp, ReadOnly};
use crate::{Device, DriverGate, Frame, Stability, check_frame_len};

/// Driver name used with the `[drivers]` gate.
pub(super) const DRIVER: &str = "adlx";

/// I2C clock used for every transfer (kHz), the value AMD's ADL I2C users pass.
pub const I2C_SPEED_KHZ: i32 = 100;

/// Largest single transfer Orlum sends through ADLX (an Orlum limit; the SDK
/// documents none).
pub const MAX_TRANSFER: usize = 128;

/// Declarations matching AMD's ADLX SDK headers for 64-bit Windows. Names follow the headers
/// in snake case. `__stdcall` and `__cdecl` are the same convention on x64; methods use
/// `extern "system"` (`ADLX_STD_CALL`) and exports `extern "C"` (`ADLX_CDECL_CALL`). Vtable
/// slots Orlum never calls are `Slot` placeholders so every used slot stays at its
/// header position; the tests check each slot offset.
#[allow(non_camel_case_types, clippy::upper_case_acronyms, dead_code)]
pub mod ffi {
    use std::ffi::{c_char, c_long, c_void};

    /// `ADLX_RESULT` (a C enum: `int`).
    pub type AdlxResult = i32;
    pub const ADLX_OK: AdlxResult = 0;
    pub const ADLX_ALREADY_ENABLED: AdlxResult = 1;
    pub const ADLX_ALREADY_INITIALIZED: AdlxResult = 2;
    pub const ADLX_FAIL: AdlxResult = 3;
    pub const ADLX_INVALID_ARGS: AdlxResult = 4;
    pub const ADLX_BAD_VER: AdlxResult = 5;
    pub const ADLX_UNKNOWN_INTERFACE: AdlxResult = 6;
    pub const ADLX_TERMINATED: AdlxResult = 7;
    pub const ADLX_ADL_INIT_ERROR: AdlxResult = 8;
    pub const ADLX_NOT_FOUND: AdlxResult = 9;
    pub const ADLX_INVALID_OBJECT: AdlxResult = 10;
    pub const ADLX_ORPHAN_OBJECTS: AdlxResult = 11;
    pub const ADLX_NOT_SUPPORTED: AdlxResult = 12;
    pub const ADLX_PENDING_OPERATION: AdlxResult = 13;
    pub const ADLX_GPU_INACTIVE: AdlxResult = 14;
    pub const ADLX_GPU_IN_USE: AdlxResult = 15;
    pub const ADLX_TIMEOUT_OPERATION: AdlxResult = 16;
    pub const ADLX_NOT_ACTIVE: AdlxResult = 17;
    pub const ADLX_RESET_NEEDED: AdlxResult = 18;

    /// `ADLX_SUCCEEDED(x)`.
    pub const fn succeeded(r: AdlxResult) -> bool {
        matches!(r, ADLX_OK | ADLX_ALREADY_ENABLED | ADLX_ALREADY_INITIALIZED)
    }

    /// `adlx_bool` in C (`adlx_uint8`).
    pub type AdlxBool = u8;
    /// `adlx_long` (`long`, 32 bits on Windows).
    pub type AdlxLong = c_long;

    /// `ADLX_I2C_LINE` (a C enum: `int`).
    pub type AdlxI2cLine = i32;
    pub const I2C_LINE_OEM: AdlxI2cLine = 1;
    pub const I2C_LINE_OD_CONTROL: AdlxI2cLine = 2;
    pub const I2C_LINE_OEM2: AdlxI2cLine = 3;
    pub const I2C_LINE_OEM3: AdlxI2cLine = 4;
    pub const I2C_LINE_OEM4: AdlxI2cLine = 5;
    pub const I2C_LINE_OEM5: AdlxI2cLine = 6;
    pub const I2C_LINE_OEM6: AdlxI2cLine = 7;

    /// `ADLX_MAKE_FULL_VER`.
    pub const fn make_full_ver(major: u64, minor: u64, release: u64, build: u64) -> u64 {
        (major << 48) | (minor << 32) | (release << 16) | build
    }
    /// The SDK version Orlum declares to `ADLXInitialize`: tag `v1.0` (1.0.5.30), the
    /// oldest SDK whose layouts of every interface used here match the current headers.
    pub const ADLX_VERSION_USED: u64 = make_full_ver(1, 0, 5, 30);

    /// A vtable slot Orlum never calls (one code pointer).
    pub type Slot = *const c_void;

    pub type FnQueryFullVersion = unsafe extern "C" fn(full_version: *mut u64) -> AdlxResult;
    pub type FnQueryVersion = unsafe extern "C" fn(version: *mut *const c_char) -> AdlxResult;
    pub type FnInitialize =
        unsafe extern "C" fn(version: u64, system: *mut *mut IADLXSystem) -> AdlxResult;
    pub type FnTerminate = unsafe extern "C" fn() -> AdlxResult;

    /// `IADLXSystem` (not reference counted; valid until `ADLXTerminate`).
    #[repr(C)]
    pub struct IADLXSystem {
        pub vtbl: *const IADLXSystemVtbl,
    }

    #[repr(C)]
    pub struct IADLXSystemVtbl {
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
    pub struct IADLXGPU {
        pub vtbl: *const IADLXGPUVtbl,
    }

    pub type FnGpuString =
        unsafe extern "system" fn(this: *mut IADLXGPU, value: *mut *const c_char) -> AdlxResult;

    #[repr(C)]
    pub struct IADLXGPUVtbl {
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
    pub struct IADLXGPUList {
        pub vtbl: *const IADLXGPUListVtbl,
    }

    #[repr(C)]
    pub struct IADLXGPUListVtbl {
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
    pub struct IADLXI2C {
        pub vtbl: *const IADLXI2CVtbl,
    }

    pub type FnI2cTransfer = unsafe extern "system" fn(
        this: *mut IADLXI2C,
        line: AdlxI2cLine,
        speed_khz: i32,
        address: i32,
        offset: i32,
        data_size: i32,
        data: *mut u8,
    ) -> AdlxResult;

    #[repr(C)]
    pub struct IADLXI2CVtbl {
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
    pub struct IADLXPerformanceMonitoringServices {
        pub vtbl: *const IADLXPerformanceMonitoringServicesVtbl,
    }

    #[repr(C)]
    pub struct IADLXPerformanceMonitoringServicesVtbl {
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
    pub struct IADLXGPUMetrics {
        pub vtbl: *const IADLXGPUMetricsVtbl,
    }

    pub type FnMetricDouble =
        unsafe extern "system" fn(this: *mut IADLXGPUMetrics, data: *mut f64) -> AdlxResult;
    pub type FnMetricInt =
        unsafe extern "system" fn(this: *mut IADLXGPUMetrics, data: *mut i32) -> AdlxResult;

    #[repr(C)]
    pub struct IADLXGPUMetricsVtbl {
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
}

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

/// The lighting driver for a card, if its table lists the card and the gate allows it. Pure:
/// no bus access.
pub(super) fn lighting_for(
    pci: &PciIds,
    gate: &DriverGate,
) -> std::result::Result<Option<(&'static GpuI2cDriver, CardMatch)>, &'static str> {
    match gpu_i2c::claim(pci) {
        Some((d, m)) if gate.allows_named(d.name, d.stability) => Ok(Some((d, m))),
        Some((d, _)) => Err(d.name),
        None => Ok(None),
    }
}

fn adlx_err(what: &str, code: AdlxResult) -> Error {
    Error::device_io(format!("{what} failed (ADLX result {code})"))
}

/// `"0x1002"`, `"1002"` → `0x1002`. At most four hex digits.
fn parse_hex16(s: &str) -> Option<u16> {
    let s = s.trim();
    let s = s
        .strip_prefix("0x")
        .or_else(|| s.strip_prefix("0X"))
        .unwrap_or(s);
    if s.is_empty() || s.len() > 4 {
        return None;
    }
    u16::from_str_radix(s, 16).ok()
}

/// PCI ids from a Windows hardware id such as
/// `PCI\VEN_1002&DEV_7550&SUBSYS_E4891DA2&REV_C0` (`SUBSYS_` is subsystem device, then
/// subsystem vendor).
fn ids_from_hardware_id(pnp: &str) -> (Option<u16>, Option<u16>, Option<u16>, Option<u16>) {
    let up = pnp.to_ascii_uppercase();
    let field = |key: &str, skip: usize| -> Option<u16> {
        let at = up.find(key)? + key.len() + skip;
        up.get(at..at + 4)
            .and_then(|h| u16::from_str_radix(h, 16).ok())
    };
    (
        field("VEN_", 0),
        field("DEV_", 0),
        field("SUBSYS_", 4),
        field("SUBSYS_", 0),
    )
}

/// The hardware-id part of a PnP string (up to the instance path), for display.
fn hardware_id(pnp: &str) -> String {
    pnp.split('\\').take(2).collect::<Vec<_>>().join("\\")
}

/// Merge the id getters with the PnP fallback; `None` without vendor and device.
fn merge_ids(
    getters: [Option<u16>; 4],
    pnp: (Option<u16>, Option<u16>, Option<u16>, Option<u16>),
) -> Option<PciIds> {
    Some(PciIds {
        vendor: getters[0].or(pnp.0)?,
        device: getters[1].or(pnp.1)?,
        subsystem_vendor: getters[2].or(pnp.2).unwrap_or(0),
        subsystem_device: getters[3].or(pnp.3).unwrap_or(0),
    })
}

/// The loaded library, the system interface and the services Orlum uses.
pub(super) struct Adlx {
    module: HMODULE,
    system: *mut IADLXSystem,
    terminate: FnTerminate,
    /// Owned reference, or null when the driver offers no performance monitoring.
    perf: *mut IADLXPerformanceMonitoringServices,
    /// ADLX does not document thread safety for these calls, so every call is serialised.
    calls: Mutex<()>,
    /// `ADLXQueryFullVersion`, when exported.
    pub full_version: Option<u64>,
    /// `ADLXQueryVersion`, when exported.
    pub version: Option<String>,
}

// SAFETY: the struct holds a module handle, the ADLX system pointer (valid until
// `ADLXTerminate` in `Drop`), one owned interface pointer and plain function pointers into the
// module. Every call through them is serialised by `calls`.
unsafe impl Send for Adlx {}
// SAFETY: as above.
unsafe impl Sync for Adlx {}

impl fmt::Debug for Adlx {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Adlx")
            .field("version", &self.version)
            .finish_non_exhaustive()
    }
}

/// Copy a C string ADLX returned (valid while its interface is alive).
///
/// # Safety
/// `p` must be null or point to a NUL-terminated string.
unsafe fn c_string(p: *const c_char) -> Option<String> {
    if p.is_null() {
        return None;
    }
    // SAFETY: non-null and NUL-terminated (caller contract).
    let s = unsafe { CStr::from_ptr(p) }
        .to_string_lossy()
        .trim()
        .to_owned();
    (!s.is_empty()).then_some(s)
}

impl Adlx {
    /// Load `amdadlx64.dll` from System32 and initialise ADLX.
    pub(super) fn load() -> Result<Self> {
        Self::load_named(w!("amdadlx64.dll"))
    }

    /// Load the named System32 library as ADLX. `name` must be a NUL-terminated wide string
    /// (a `w!` literal); only tests pass anything other than `amdadlx64.dll`.
    fn load_named(name: PCWSTR) -> Result<Self> {
        // SAFETY: the name is a NUL-terminated literal; the search is restricted to System32.
        let module = unsafe { LoadLibraryExW(name, None, LOAD_LIBRARY_SEARCH_SYSTEM32) }
            .map_err(|e| Error::unsupported(format!("amdadlx64.dll is not available: {e}")))?;
        // SAFETY: `module` is loaded and each target type is the export's prototype in ADLX.h.
        let (init, terminate, full, ver) = unsafe {
            (
                sym::<FnInitialize>(module, c"ADLXInitialize"),
                sym::<FnTerminate>(module, c"ADLXTerminate"),
                sym::<FnQueryFullVersion>(module, c"ADLXQueryFullVersion"),
                sym::<FnQueryVersion>(module, c"ADLXQueryVersion"),
            )
        };
        let (Some(init), Some(terminate)) = (init, terminate) else {
            // SAFETY: `module` was loaded above and nothing from it is in use.
            let _ = unsafe { FreeLibrary(module) };
            return Err(Error::unsupported(
                "amdadlx64.dll lacks ADLXInitialize or ADLXTerminate",
            ));
        };
        let full_version = full.and_then(|f| {
            let mut v = 0u64;
            // SAFETY: `v` is a valid out pointer.
            succeeded(unsafe { f(&raw mut v) }).then_some(v)
        });
        let version = ver.and_then(|f| {
            let mut p: *const c_char = std::ptr::null();
            // SAFETY: `p` is a valid out pointer; the string is static in the library.
            succeeded(unsafe { f(&raw mut p) })
                .then(|| unsafe { c_string(p) })
                .flatten()
        });
        let mut system: *mut IADLXSystem = std::ptr::null_mut();
        // SAFETY: documented prototype; `system` is a valid out pointer.
        let rc = unsafe { init(ADLX_VERSION_USED, &raw mut system) };
        if !succeeded(rc) || system.is_null() {
            if succeeded(rc) {
                // SAFETY: init succeeded, so terminate is owed exactly once.
                let _ = unsafe { terminate() };
            }
            // SAFETY: nothing from the module is in use any more.
            let _ = unsafe { FreeLibrary(module) };
            return Err(adlx_err("ADLXInitialize", rc));
        }
        let mut perf: *mut IADLXPerformanceMonitoringServices = std::ptr::null_mut();
        // SAFETY: `system` is the live system interface; slot 9 is
        // GetPerformanceMonitoringServices; `perf` is a valid out pointer.
        let rc = unsafe {
            ((*(*system).vtbl).get_performance_monitoring_services)(system, &raw mut perf)
        };
        if !succeeded(rc) {
            perf = std::ptr::null_mut();
        }
        Ok(Self {
            module,
            system,
            terminate,
            perf,
            calls: Mutex::new(()),
            full_version,
            version,
        })
    }

    fn lock(&self) -> MutexGuard<'_, ()> {
        self.calls
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Every GPU ADLX reports (AMD and others), in list order.
    pub(super) fn gpus(self: &Arc<Self>) -> Result<Vec<Arc<AdlxGpu>>> {
        let raw = {
            let _g = self.lock();
            let mut list: *mut IADLXGPUList = std::ptr::null_mut();
            // SAFETY: `system` is live until Drop; `list` is a valid out pointer.
            let rc = unsafe { ((*(*self.system).vtbl).get_gpus)(self.system, &raw mut list) };
            if !succeeded(rc) || list.is_null() {
                return Err(adlx_err("IADLXSystem::GetGPUs", rc));
            }
            // SAFETY: `list` is a live, owned list interface.
            let n = unsafe { ((*(*list).vtbl).size)(list) };
            let mut raw = Vec::new();
            for i in 0..n.min(64) {
                let mut gpu: *mut IADLXGPU = std::ptr::null_mut();
                // SAFETY: `i < Size()`; `gpu` is a valid out pointer; the returned interface
                // is acquired for us and released by `AdlxGpu::drop`.
                let rc = unsafe { ((*(*list).vtbl).at_gpu_list)(list, i, &raw mut gpu) };
                if succeeded(rc) && !gpu.is_null() {
                    // SAFETY: `gpu` is live and owned.
                    let info = unsafe { read_gpu_info(gpu, i) };
                    raw.push((gpu, info));
                }
            }
            // SAFETY: the list was returned acquired; released exactly once here.
            unsafe { ((*(*list).vtbl).release)(list) };
            raw
        };
        // Wrapped after the lock is released: dropping an `AdlxGpu` takes the lock.
        Ok(raw
            .into_iter()
            .map(|(ptr, info)| {
                Arc::new(AdlxGpu {
                    api: Arc::clone(self),
                    ptr,
                    info,
                })
            })
            .collect())
    }
}

impl Drop for Adlx {
    fn drop(&mut self) {
        let _g = self.lock();
        // SAFETY: every `AdlxGpu`/`AdlxI2c` holds an `Arc<Adlx>`, so all other interfaces are
        // released by now. `perf` is owned and released once; terminate is called once for the
        // successful initialise. The module is released only when terminate reports no
        // outstanding objects, so nothing can point into a freed module.
        unsafe {
            if !self.perf.is_null() {
                ((*(*self.perf).vtbl).release)(self.perf);
            }
            if (self.terminate)() == ADLX_OK {
                let _ = FreeLibrary(self.module);
            }
        }
    }
}

/// Identity of one GPU, copied out of ADLX.
#[derive(Debug, Clone)]
pub(super) struct GpuInfo {
    /// Position in ADLX's GPU list (the `gpu<n>` of the device id).
    pub index: u32,
    pub name: Option<String>,
    pub pci: Option<PciIds>,
    pub unique_id: Option<i32>,
    pub vbios_version: Option<String>,
    /// `PCI\VEN_…&DEV_…&SUBSYS_…&REV_…` (without the instance path).
    pub hardware_id: Option<String>,
}

/// Read a GPU's identity.
///
/// # Safety
/// `gpu` must be a live `IADLXGPU`, and the caller must hold the ADLX call lock.
unsafe fn read_gpu_info(gpu: *mut IADLXGPU, index: u32) -> GpuInfo {
    // SAFETY: `gpu` is live (caller contract); the vtable has the header layout.
    let vt = unsafe { &*(*gpu).vtbl };
    let get = |f: FnGpuString| -> Option<String> {
        let mut p: *const c_char = std::ptr::null();
        // SAFETY: `p` is a valid out pointer; the string lives as long as `gpu`, and it is
        // copied before this function returns.
        let rc = unsafe { f(gpu, &raw mut p) };
        // SAFETY: on success ADLX returns a NUL-terminated string or null.
        succeeded(rc).then(|| unsafe { c_string(p) }).flatten()
    };
    let pnp = get(vt.pnp_string);
    let getters = [
        get(vt.vendor_id).as_deref().and_then(parse_hex16),
        get(vt.device_id).as_deref().and_then(parse_hex16),
        get(vt.sub_system_vendor_id)
            .as_deref()
            .and_then(parse_hex16),
        get(vt.sub_system_id).as_deref().and_then(parse_hex16),
    ];
    let from_pnp = pnp
        .as_deref()
        .map_or((None, None, None, None), ids_from_hardware_id);
    let mut unique = 0i32;
    // SAFETY: `unique` is a valid out pointer.
    let unique_id = succeeded(unsafe { (vt.unique_id)(gpu, &raw mut unique) }).then_some(unique);
    let (mut part, mut version, mut date) = (std::ptr::null(), std::ptr::null(), std::ptr::null());
    // SAFETY: three valid out pointers; strings copied immediately.
    let rc = unsafe { (vt.bios_info)(gpu, &raw mut part, &raw mut version, &raw mut date) };
    // SAFETY: on success ADLX returns NUL-terminated strings or null.
    let vbios_version = succeeded(rc)
        .then(|| unsafe { c_string(version) })
        .flatten();
    GpuInfo {
        index,
        name: get(vt.name),
        pci: merge_ids(getters, from_pnp),
        unique_id,
        vbios_version,
        hardware_id: pnp.as_deref().map(hardware_id),
    }
}

/// One owned `IADLXGPU` reference.
pub(super) struct AdlxGpu {
    api: Arc<Adlx>,
    ptr: *mut IADLXGPU,
    pub info: GpuInfo,
}

// SAFETY: `ptr` is an owned ADLX interface reference, used only under `api.calls`; ADLX
// objects are not tied to a thread. The library stays loaded while `api` is alive.
unsafe impl Send for AdlxGpu {}
// SAFETY: as above; every use goes through the call lock.
unsafe impl Sync for AdlxGpu {}

impl fmt::Debug for AdlxGpu {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AdlxGpu")
            .field("info", &self.info)
            .finish_non_exhaustive()
    }
}

/// One sample of the read-only GPU metrics.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Metrics {
    pub load: Option<f64>,
    pub temperature: Option<f64>,
    pub fan_rpm: Option<f64>,
}

impl AdlxGpu {
    /// The GPU's I2C interface on `line`.
    pub(super) fn i2c(self: &Arc<Self>, line: AdlxI2cLine) -> Result<AdlxI2c> {
        let ptr = {
            let _g = self.api.lock();
            let mut i2c: *mut IADLXI2C = std::ptr::null_mut();
            // SAFETY: `system` and `self.ptr` are live; `i2c` is a valid out pointer. The
            // returned interface is acquired for us and released by `AdlxI2c::drop`.
            let rc = unsafe {
                ((*(*self.api.system).vtbl).get_i2c)(self.api.system, self.ptr, &raw mut i2c)
            };
            if !succeeded(rc) || i2c.is_null() {
                return Err(adlx_err("IADLXSystem::GetI2C", rc).with_reason("unsupported"));
            }
            i2c
        };
        Ok(AdlxI2c {
            gpu: Arc::clone(self),
            ptr,
            line,
        })
    }

    /// Current temperature, load and fan speed. Values the card does not report are `None`.
    pub(super) fn metrics(&self) -> Result<Metrics> {
        let _g = self.api.lock();
        let perf = self.api.perf;
        if perf.is_null() {
            return Err(Error::unsupported(
                "ADLX performance monitoring is not available",
            ));
        }
        let mut m: *mut IADLXGPUMetrics = std::ptr::null_mut();
        // SAFETY: `perf` and `self.ptr` are live; `m` is a valid out pointer. The returned
        // interface is acquired for us and released below.
        let rc = unsafe { ((*(*perf).vtbl).get_current_gpu_metrics)(perf, self.ptr, &raw mut m) };
        if !succeeded(rc) || m.is_null() {
            return Err(adlx_err(
                "IADLXPerformanceMonitoringServices::GetCurrentGPUMetrics",
                rc,
            ));
        }
        // SAFETY: `m` is a live metrics interface with the header layout.
        let vt = unsafe { &*(*m).vtbl };
        let double = |f: FnMetricDouble| {
            let mut v = 0f64;
            // SAFETY: `v` is a valid out pointer.
            (succeeded(unsafe { f(m, &raw mut v) }) && v.is_finite()).then_some(v)
        };
        let mut fan = 0i32;
        // SAFETY: `fan` is a valid out pointer.
        let fan_ok = succeeded(unsafe { (vt.gpu_fan_speed)(m, &raw mut fan) });
        let out = Metrics {
            load: double(vt.gpu_usage).map(|v| v.clamp(0.0, 100.0)),
            temperature: double(vt.gpu_temperature),
            fan_rpm: (fan_ok && fan >= 0).then_some(f64::from(fan)),
        };
        // SAFETY: released exactly once.
        unsafe { (vt.release)(m) };
        Ok(out)
    }
}

impl Drop for AdlxGpu {
    fn drop(&mut self) {
        let _g = self.api.lock();
        // SAFETY: the reference was returned acquired by `At_GPUList`; released once, before
        // `api` (and with it ADLXTerminate) can drop.
        unsafe { ((*(*self.ptr).vtbl).release)(self.ptr) };
    }
}

/// A GPU's I2C interface on one line, as an [`I2cBus`].
///
/// Transfers mirror the `ADL2_Display_WriteAndReadI2C` usage that OpenRGB's AMD ADL bus has
/// shipped since 2020 (ADLX's `IADLXI2C` takes the same line/speed/address/offset/size
/// fields): reads put the register in `offset`; writes send `offset = 0` with the register as
/// the first data byte. See docs/protocols/amd-adlx.md for what is unverified.
pub(super) struct AdlxI2c {
    gpu: Arc<AdlxGpu>,
    ptr: *mut IADLXI2C,
    line: AdlxI2cLine,
}

// SAFETY: `ptr` is an owned ADLX interface reference used only under the call lock; the
// library and the GPU stay alive through `gpu`.
unsafe impl Send for AdlxI2c {}

impl AdlxI2c {
    /// `IADLXI2C::Version`.
    pub(super) fn version(&self) -> Result<(i32, i32)> {
        let _g = self.gpu.api.lock();
        let (mut major, mut minor) = (0, 0);
        // SAFETY: `ptr` is live; two valid out pointers.
        let rc = unsafe { ((*(*self.ptr).vtbl).version)(self.ptr, &raw mut major, &raw mut minor) };
        if succeeded(rc) {
            Ok((major, minor))
        } else {
            Err(adlx_err("IADLXI2C::Version", rc))
        }
    }

    /// `IADLXI2C::IsSupported` for a 7-bit address on this line. A query of the display
    /// driver; nothing is sent on the bus.
    pub(super) fn is_supported(&self, addr: u8) -> Result<bool> {
        bus::check_addr(addr)?;
        let _g = self.gpu.api.lock();
        let mut ok: AdlxBool = 0;
        // SAFETY: `ptr` is live; `ok` is a valid out pointer.
        let rc = unsafe {
            ((*(*self.ptr).vtbl).is_supported)(
                self.ptr,
                self.line,
                i32::from(addr) << 1,
                &raw mut ok,
            )
        };
        if succeeded(rc) {
            Ok(ok != 0)
        } else {
            Err(adlx_err("IADLXI2C::IsSupported", rc))
        }
    }

    fn read(&self, addr: u8, offset: u8, buf: &mut [u8]) -> Result<()> {
        bus::check_addr(addr)?;
        if buf.is_empty() || buf.len() > MAX_TRANSFER {
            return Err(Error::internal(format!(
                "ADLX I2C read of {} bytes is outside 1..={MAX_TRANSFER}",
                buf.len()
            )));
        }
        let _g = self.gpu.api.lock();
        // SAFETY: `ptr` is live; `buf` is writable for `buf.len()` bytes, which is passed as
        // the data size.
        let rc = unsafe {
            ((*(*self.ptr).vtbl).read)(
                self.ptr,
                self.line,
                I2C_SPEED_KHZ,
                i32::from(addr) << 1,
                i32::from(offset),
                buf.len() as i32,
                buf.as_mut_ptr(),
            )
        };
        if succeeded(rc) {
            Ok(())
        } else {
            Err(adlx_err("IADLXI2C::Read", rc).with_reason("nack"))
        }
    }

    fn write(&self, addr: u8, data: &[u8]) -> Result<()> {
        bus::check_addr(addr)?;
        if data.is_empty() || data.len() > MAX_TRANSFER {
            return Err(Error::internal(format!(
                "ADLX I2C write of {} bytes is outside 1..={MAX_TRANSFER}",
                data.len()
            )));
        }
        // ADLX takes a mutable pointer; give it a private copy.
        let mut copy = data.to_vec();
        let _g = self.gpu.api.lock();
        // SAFETY: `ptr` is live; `copy` holds `copy.len()` bytes, which is passed as the data
        // size.
        let rc = unsafe {
            ((*(*self.ptr).vtbl).write)(
                self.ptr,
                self.line,
                I2C_SPEED_KHZ,
                i32::from(addr) << 1,
                0,
                copy.len() as i32,
                copy.as_mut_ptr(),
            )
        };
        if succeeded(rc) {
            Ok(())
        } else {
            Err(adlx_err("IADLXI2C::Write", rc))
        }
    }
}

impl Drop for AdlxI2c {
    fn drop(&mut self) {
        let _g = self.gpu.api.lock();
        // SAFETY: the reference was returned acquired by GetI2C; released once, while the
        // GPU and the library are still alive.
        unsafe { ((*(*self.ptr).vtbl).release)(self.ptr) };
    }
}

/// Human-readable name of an `ADLX_I2C_LINE`.
pub fn line_name(line: AdlxI2cLine) -> &'static str {
    match line {
        I2C_LINE_OEM => "OEM",
        I2C_LINE_OD_CONTROL => "OD control",
        I2C_LINE_OEM2 => "OEM2",
        I2C_LINE_OEM3 => "OEM3",
        I2C_LINE_OEM4 => "OEM4",
        I2C_LINE_OEM5 => "OEM5",
        I2C_LINE_OEM6 => "OEM6",
        _ => "unknown",
    }
}

impl I2cBus for AdlxI2c {
    fn label(&self) -> String {
        format!(
            "ADLX gpu{} line {}",
            self.gpu.info.index,
            line_name(self.line)
        )
    }
    fn read_byte(&mut self, addr: u8) -> Result<u8> {
        let mut b = [0u8];
        self.read(addr, 0, &mut b)?;
        Ok(b[0])
    }
    fn read_byte_data(&mut self, addr: u8, command: u8) -> Result<u8> {
        let mut b = [0u8];
        self.read(addr, command, &mut b)?;
        Ok(b[0])
    }
    fn read_word_data(&mut self, addr: u8, command: u8) -> Result<u16> {
        let mut b = [0u8; 2];
        self.read(addr, command, &mut b)?;
        Ok(u16::from_le_bytes(b))
    }
    fn write_byte(&mut self, addr: u8, value: u8) -> Result<()> {
        self.write(addr, &[value])
    }
    fn write_byte_data(&mut self, addr: u8, command: u8, value: u8) -> Result<()> {
        self.write(addr, &[command, value])
    }
    fn write_word_data(&mut self, addr: u8, command: u8, value: u16) -> Result<()> {
        let [lo, hi] = value.to_le_bytes();
        self.write(addr, &[command, lo, hi])
    }
    fn write_block_data(&mut self, addr: u8, command: u8, data: &[u8]) -> Result<()> {
        if data.len() > bus::SMBUS_BLOCK_MAX {
            return Err(Error::internal("SMBus block longer than 32 bytes"));
        }
        let mut packet = Vec::with_capacity(data.len() + 2);
        packet.push(command);
        packet.push(data.len() as u8);
        packet.extend_from_slice(data);
        self.write(addr, &packet)
    }
    fn i2c_write(&mut self, addr: u8, data: &[u8]) -> Result<()> {
        self.write(addr, data)
    }
    fn i2c_read(&mut self, addr: u8, buf: &mut [u8]) -> Result<()> {
        self.read(addr, 0, buf)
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
}

impl AmdGpuDevice {
    pub(super) fn open(
        gpu: Arc<AdlxGpu>,
        id: DeviceId,
        interval: Duration,
        claim: Option<LightingClaim>,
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

        let info = DeviceInfo {
            id,
            kind: DeviceKind::Gpu,
            vendor: "AMD".to_owned(),
            name: gpu
                .info
                .name
                .clone()
                .unwrap_or_else(|| format!("AMD GPU {index}")),
            location: format!("ADLX GPU {index}"),
            serial: None,
            zones: layout.as_ref().map_or_default(|l| l.zones.clone()),
            modes: layout.as_ref().map_or_default(|l| l.modes.clone()),
            caps: layout.as_ref().map_or_default(|l| l.caps),
            min_frame_interval: layout
                .as_ref()
                .map_or(Duration::from_secs(1), |l| l.min_frame_interval),
            keepalive_interval: None,
            model,
            firmware_version: gpu
                .info
                .vbios_version
                .as_ref()
                .map(|v| format!("VBIOS {v}")),
            properties,
        };
        info.validate()?;
        Ok(Self {
            gpu,
            info,
            interval,
            lighting,
        })
    }
}

impl Device for AmdGpuDevice {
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

/// Read-only report of one GPU for `examples/adlx-probe.rs`.
#[derive(Debug, Clone)]
pub struct AdlxGpuReport {
    pub index: u32,
    pub name: Option<String>,
    /// `(vendor, device, subsystem vendor, subsystem device)`.
    pub pci: Option<(u16, u16, u16, u16)>,
    pub unique_id: Option<i32>,
    pub hardware_id: Option<String>,
    pub vbios_version: Option<String>,
    /// The `model` the GPU device would get.
    pub model: Option<String>,
    /// `IADLXI2C::Version`, or why the I2C interface is unavailable.
    pub i2c: std::result::Result<(i32, i32), String>,
    /// The lighting driver and board the card's PCI ids match, with its documented address
    /// and `IsSupported` for it on the OEM line.
    pub lighting: Option<(String, String, u8, std::result::Result<bool, String>)>,
    /// The optional read: what was sent and what came back.
    pub read: Option<ProbeRead>,
}

/// One explicit read requested with `--read <line> <addr>`.
#[derive(Debug, Clone)]
pub struct ProbeRead {
    pub driver: String,
    /// Every transaction sent, in order (reads only, through `ReadOnly`).
    pub sent: Vec<I2cOp>,
    pub result: std::result::Result<(), String>,
}

/// Library-level report for `examples/adlx-probe.rs`.
#[derive(Debug, Clone)]
pub struct AdlxReport {
    pub version: Option<String>,
    pub full_version: Option<u64>,
    pub gpus: Vec<AdlxGpuReport>,
}

/// Load ADLX and describe every GPU. Calls only queries, except that with
/// `read = Some((line, addr))` it runs the documented read-only identification of the
/// lighting driver whose table lists the card and whose addresses include `addr`, through
/// [`ReadOnly`] (never a write). GPUs whose driver does not document `addr` get no read.
pub fn probe(read: Option<(AdlxI2cLine, u8)>) -> Result<AdlxReport> {
    let api = Arc::new(Adlx::load()?);
    let gpus = api.gpus()?;
    let mut out = Vec::new();
    for gpu in &gpus {
        let info = &gpu.info;
        let claim = info.pci.as_ref().and_then(gpu_i2c::claim);
        let i2c = gpu.i2c(I2C_LINE_OEM);
        let i2c_version = match &i2c {
            Ok(b) => b.version().map_err(|e| e.to_string()),
            Err(e) => Err(e.to_string()),
        };
        let lighting = claim.map(|(d, m)| {
            let supported = match &i2c {
                Ok(b) => b.is_supported(m.address).map_err(|e| e.to_string()),
                Err(e) => Err(e.to_string()),
            };
            (d.name.to_owned(), m.board.to_owned(), m.address, supported)
        });
        drop(i2c);
        let read = match (read, claim) {
            (Some((line, addr)), Some((d, m)))
                if d.addresses.contains(&addr) && m.address == addr =>
            {
                Some(match gpu.i2c(line) {
                    Ok(mut bus) => {
                        let mut rec = gpu_i2c::Recorder::new(&mut bus);
                        let result =
                            (d.identify)(&mut ReadOnly(&mut rec), &m).map_err(|e| e.to_string());
                        ProbeRead {
                            driver: d.name.to_owned(),
                            sent: rec.ops().to_vec(),
                            result,
                        }
                    }
                    Err(e) => ProbeRead {
                        driver: d.name.to_owned(),
                        sent: Vec::new(),
                        result: Err(e.to_string()),
                    },
                })
            }
            _ => None,
        };
        out.push(AdlxGpuReport {
            index: info.index,
            name: info.name.clone(),
            pci: info
                .pci
                .map(|p| (p.vendor, p.device, p.subsystem_vendor, p.subsystem_device)),
            unique_id: info.unique_id,
            hardware_id: info.hardware_id.clone(),
            vbios_version: info.vbios_version.clone(),
            model: info.pci.map(|p| {
                super::nvapi::partner_model(
                    (u32::from(p.subsystem_device) << 16) | u32::from(p.subsystem_vendor),
                )
            }),
            i2c: i2c_version,
            lighting,
            read,
        });
    }
    drop(gpus);
    Ok(AdlxReport {
        version: api.version.clone(),
        full_version: api.full_version,
        gpus: out,
    })
}

/// Parse an ADLX I2C line for the probe: `1`..`7` or `oem`, `od`, `oem2`..`oem6`.
pub fn parse_line(s: &str) -> Option<AdlxI2cLine> {
    let s = s.trim().to_ascii_lowercase();
    let line = match s.as_str() {
        "oem" => I2C_LINE_OEM,
        "od" | "od_control" => I2C_LINE_OD_CONTROL,
        "oem2" => I2C_LINE_OEM2,
        "oem3" => I2C_LINE_OEM3,
        "oem4" => I2C_LINE_OEM4,
        "oem5" => I2C_LINE_OEM5,
        "oem6" => I2C_LINE_OEM6,
        n => n.parse::<i32>().ok()?,
    };
    (I2C_LINE_OEM..=I2C_LINE_OEM6)
        .contains(&line)
        .then_some(line)
}

#[cfg(test)]
mod tests {
    use std::mem::{offset_of, size_of};

    use orlum_core::ErrorCode;

    use super::*;

    const P: usize = size_of::<usize>();

    #[test]
    fn result_and_line_values_match_the_header() {
        assert_eq!(ADLX_TERMINATED, 7);
        assert_eq!(ADLX_ORPHAN_OBJECTS, 11);
        assert_eq!(ADLX_NOT_SUPPORTED, 12);
        assert_eq!(ADLX_RESET_NEEDED, 18);
        assert!(succeeded(ADLX_ALREADY_INITIALIZED) && !succeeded(ADLX_FAIL));
        assert_eq!(
            [
                I2C_LINE_OEM,
                I2C_LINE_OD_CONTROL,
                I2C_LINE_OEM2,
                I2C_LINE_OEM6
            ],
            [1, 2, 3, 7]
        );
        assert_eq!(ADLX_VERSION_USED, 0x0001_0000_0005_001e);
    }

    #[test]
    fn interface_objects_are_one_vtable_pointer() {
        assert_eq!(size_of::<IADLXSystem>(), P);
        assert_eq!(size_of::<IADLXGPU>(), P);
        assert_eq!(size_of::<IADLXGPUList>(), P);
        assert_eq!(size_of::<IADLXI2C>(), P);
        assert_eq!(size_of::<IADLXPerformanceMonitoringServices>(), P);
        assert_eq!(size_of::<IADLXGPUMetrics>(), P);
        assert_eq!(size_of::<AdlxBool>(), 1);
        assert_eq!(size_of::<AdlxLong>(), 4);
    }

    /// Slot positions and counts from the C vtables in the SDK headers (ISystem.h,
    /// II2C.h, IPerformanceMonitoring.h).
    #[test]
    fn vtable_slots_match_the_header() {
        assert_eq!(size_of::<IADLXSystemVtbl>(), 12 * P);
        assert_eq!(offset_of!(IADLXSystemVtbl, get_gpus), P);
        assert_eq!(offset_of!(IADLXSystemVtbl, query_interface), 2 * P);
        assert_eq!(
            offset_of!(IADLXSystemVtbl, get_performance_monitoring_services),
            9 * P
        );
        assert_eq!(offset_of!(IADLXSystemVtbl, get_i2c), 11 * P);

        assert_eq!(size_of::<IADLXGPUVtbl>(), 19 * P);
        assert_eq!(offset_of!(IADLXGPUVtbl, release), P);
        assert_eq!(offset_of!(IADLXGPUVtbl, vendor_id), 3 * P);
        assert_eq!(offset_of!(IADLXGPUVtbl, name), 7 * P);
        assert_eq!(offset_of!(IADLXGPUVtbl, pnp_string), 9 * P);
        assert_eq!(offset_of!(IADLXGPUVtbl, bios_info), 13 * P);
        assert_eq!(offset_of!(IADLXGPUVtbl, device_id), 14 * P);
        assert_eq!(offset_of!(IADLXGPUVtbl, revision_id), 15 * P);
        assert_eq!(offset_of!(IADLXGPUVtbl, sub_system_id), 16 * P);
        assert_eq!(offset_of!(IADLXGPUVtbl, sub_system_vendor_id), 17 * P);
        assert_eq!(offset_of!(IADLXGPUVtbl, unique_id), 18 * P);

        assert_eq!(size_of::<IADLXGPUListVtbl>(), 13 * P);
        assert_eq!(offset_of!(IADLXGPUListVtbl, release), P);
        assert_eq!(offset_of!(IADLXGPUListVtbl, size), 3 * P);
        assert_eq!(offset_of!(IADLXGPUListVtbl, at_gpu_list), 11 * P);

        assert_eq!(size_of::<IADLXI2CVtbl>(), 8 * P);
        assert_eq!(offset_of!(IADLXI2CVtbl, release), P);
        assert_eq!(offset_of!(IADLXI2CVtbl, version), 3 * P);
        assert_eq!(offset_of!(IADLXI2CVtbl, is_supported), 4 * P);
        assert_eq!(offset_of!(IADLXI2CVtbl, read), 5 * P);
        assert_eq!(offset_of!(IADLXI2CVtbl, repeated_start_read), 6 * P);
        assert_eq!(offset_of!(IADLXI2CVtbl, write), 7 * P);

        assert_eq!(size_of::<IADLXPerformanceMonitoringServicesVtbl>(), 23 * P);
        assert_eq!(
            offset_of!(IADLXPerformanceMonitoringServicesVtbl, release),
            P
        );
        assert_eq!(
            offset_of!(
                IADLXPerformanceMonitoringServicesVtbl,
                get_current_gpu_metrics
            ),
            18 * P
        );

        assert_eq!(size_of::<IADLXGPUMetricsVtbl>(), 14 * P);
        assert_eq!(offset_of!(IADLXGPUMetricsVtbl, release), P);
        assert_eq!(offset_of!(IADLXGPUMetricsVtbl, gpu_usage), 4 * P);
        assert_eq!(offset_of!(IADLXGPUMetricsVtbl, gpu_temperature), 7 * P);
        assert_eq!(offset_of!(IADLXGPUMetricsVtbl, gpu_fan_speed), 11 * P);
    }

    #[test]
    fn id_parsing() {
        assert_eq!(parse_hex16("0x1002"), Some(0x1002));
        assert_eq!(parse_hex16(" 7550 "), Some(0x7550));
        assert_eq!(parse_hex16("E4891DA2"), None);
        assert_eq!(parse_hex16(""), None);
        let pnp = r"PCI\VEN_1002&DEV_7550&SUBSYS_E4891DA2&REV_C0\6&ABCDEF&0&00000019";
        assert_eq!(
            ids_from_hardware_id(pnp),
            (Some(0x1002), Some(0x7550), Some(0x1da2), Some(0xe489))
        );
        assert_eq!(
            hardware_id(pnp),
            r"PCI\VEN_1002&DEV_7550&SUBSYS_E4891DA2&REV_C0"
        );
        // Getters win; the hardware id fills gaps; vendor and device are required.
        let merged = merge_ids(
            [Some(0x1002), Some(0x7550), None, None],
            ids_from_hardware_id(pnp),
        )
        .unwrap();
        assert_eq!(
            (merged.subsystem_vendor, merged.subsystem_device),
            (0x1da2, 0xe489)
        );
        assert!(merge_ids([None; 4], (None, Some(1), None, None)).is_none());
    }

    #[test]
    fn line_parsing() {
        assert_eq!(parse_line("oem"), Some(I2C_LINE_OEM));
        assert_eq!(parse_line("1"), Some(I2C_LINE_OEM));
        assert_eq!(parse_line("7"), Some(I2C_LINE_OEM6));
        assert_eq!(parse_line("0"), None);
        assert_eq!(parse_line("8"), None);
    }

    #[test]
    fn library_needs_the_setting_and_the_gate() {
        let enable = |names: &[&str]| DriverGate {
            enable: names.iter().map(|s| (*s).to_owned()).collect(),
            ..DriverGate::default()
        };
        // Default gate: nothing ADLX-based is allowed, so amdadlx64.dll is never loaded.
        assert!(!allowed(true, &DriverGate::default()));
        assert!(allowed(true, &enable(&["adlx"])));
        assert!(allowed(true, &enable(&["sapphire_nitro_glow"])));
        assert!(allowed(true, &DriverGate::allow_all()));
        assert!(!allowed(false, &DriverGate::allow_all()));
        let disabled = DriverGate {
            disable: ["adlx".to_owned()].into(),
            ..DriverGate::allow_all()
        };
        assert!(!allowed(true, &disabled));
    }

    #[test]
    fn lighting_claim_honours_the_gate() {
        let nitro = PciIds {
            vendor: 0x1002,
            device: 0x744c,
            subsystem_vendor: 0x1da2,
            subsystem_device: 0xe471,
        };
        // Switched off: the driver is named but nothing is claimed (and no I2C call follows).
        assert_eq!(
            lighting_for(&nitro, &DriverGate::default()).unwrap_err(),
            "sapphire_nitro_glow"
        );
        let on = DriverGate {
            enable: ["sapphire_nitro_glow".to_owned()].into(),
            ..DriverGate::default()
        };
        let (d, m) = lighting_for(&nitro, &on).unwrap().unwrap();
        assert_eq!((d.name, m.address), ("sapphire_nitro_glow", 0x28));
        let plain = PciIds {
            subsystem_vendor: 0x1043,
            ..nitro
        };
        assert!(lighting_for(&plain, &on).unwrap().is_none());
    }

    /// A missing library is `unsupported`, never a panic.
    #[test]
    fn missing_library_is_unsupported() {
        let err = Adlx::load_named(w!("orlum-no-such-library.dll")).unwrap_err();
        assert_eq!(err.code(), ErrorCode::Unsupported);
    }

    /// A System32 library without the ADLX exports is rejected before anything is called.
    #[test]
    fn library_without_adlx_exports_is_unsupported() {
        let err = Adlx::load_named(w!("version.dll")).unwrap_err();
        assert_eq!(err.code(), ErrorCode::Unsupported);
    }
}
