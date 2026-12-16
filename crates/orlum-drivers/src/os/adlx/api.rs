// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! The loaded `amdadlx64.dll`: the system interface, GPUs, metrics and the I2C interface.

use std::ffi::{CStr, c_char};
use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard};

use orlum_core::{Error, Result};
use windows::Win32::Foundation::{FreeLibrary, HMODULE};
use windows::Win32::System::LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows::core::{PCWSTR, w};

use super::tables::*;
use super::*;
use crate::gpu_i2c::PciIds;
use crate::i2c::{self as bus, I2cBus};
use crate::os::nvml::sym;

pub(super) fn adlx_err(what: &str, code: AdlxResult) -> Error {
    Error::device_io(format!("{what} failed (ADLX result {code})"))
}

/// The loaded library, the system interface and the services Orlum uses.
pub(in crate::os) struct Adlx {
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
pub(super) unsafe fn c_string(p: *const c_char) -> Option<String> {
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
    pub(in crate::os) fn load() -> Result<Self> {
        Self::load_named(w!("amdadlx64.dll"))
    }

    /// Load the named System32 library as ADLX. `name` must be a NUL-terminated wide string
    /// (a `w!` literal); only tests pass anything other than `amdadlx64.dll`.
    pub(super) fn load_named(name: PCWSTR) -> Result<Self> {
        // SAFETY: the name is a NUL-terminated literal; the search is restricted to System32.
        let module = unsafe { LoadLibraryExW(name, None, LOAD_LIBRARY_SEARCH_SYSTEM32) }
            .map_err(|e| Error::unsupported("amdadlx64.dll is not available").with_source(e))?;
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
    pub(in crate::os) fn gpus(self: &Arc<Self>) -> Result<Vec<Arc<AdlxGpu>>> {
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
pub(in crate::os) struct GpuInfo {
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
pub(super) unsafe fn read_gpu_info(gpu: *mut IADLXGPU, index: u32) -> GpuInfo {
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
pub(in crate::os) struct AdlxGpu {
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
pub(in crate::os) struct Metrics {
    pub load: Option<f64>,
    pub temperature: Option<f64>,
    pub fan_rpm: Option<f64>,
}

impl AdlxGpu {
    /// The GPU's I2C interface on `line`.
    pub(in crate::os) fn i2c(self: &Arc<Self>, line: AdlxI2cLine) -> Result<AdlxI2c> {
        let ptr = {
            let _g = self.api.lock();
            let mut i2c: *mut IADLXI2C = std::ptr::null_mut();
            // SAFETY: `system` and `self.ptr` are live; `i2c` is a valid out pointer. The
            // returned interface is acquired for us and released by `AdlxI2c::drop`.
            let rc = unsafe {
                ((*(*self.api.system).vtbl).get_i2c)(self.api.system, self.ptr, &raw mut i2c)
            };
            if !succeeded(rc) || i2c.is_null() {
                return Err(adlx_err("IADLXSystem::GetI2C", rc)
                    .with_reason(orlum_core::reason::UNSUPPORTED));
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
    pub(in crate::os) fn metrics(&self) -> Result<Metrics> {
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
pub(in crate::os) struct AdlxI2c {
    gpu: Arc<AdlxGpu>,
    ptr: *mut IADLXI2C,
    line: AdlxI2cLine,
}

// SAFETY: `ptr` is an owned ADLX interface reference used only under the call lock; the
// library and the GPU stay alive through `gpu`.
unsafe impl Send for AdlxI2c {}

impl AdlxI2c {
    /// `IADLXI2C::Version`.
    pub(in crate::os) fn version(&self) -> Result<(i32, i32)> {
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
    pub(in crate::os) fn is_supported(&self, addr: u8) -> Result<bool> {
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
            Err(adlx_err("IADLXI2C::Read", rc).with_reason(orlum_core::reason::NACK))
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
