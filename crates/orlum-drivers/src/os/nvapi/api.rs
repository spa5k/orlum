// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
// Ported from NVIDIA NVAPI SDK: nvapi.h, nvapi_lite_common.h, nvapi_interface.h @ 51e5aae4bc40c3ccd3fb7d4dfd94256e7bfc496e (upstream MIT)
// Copyright (c) 2019-2026 NVIDIA CORPORATION & AFFILIATES. All rights reserved.
//! The loaded `nvapi64.dll`: entry points resolved by id and the safe wrappers around them.

use std::ffi::{c_char, c_void};
use std::fmt;
use std::sync::Mutex;

use orlum_core::{Error, Result};
use windows::Win32::Foundation::{FreeLibrary, HMODULE};
use windows::Win32::System::LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows::core::w;

use super::ffi::*;
use super::i2c;

/// Opaque physical GPU handle.
#[derive(Debug, Clone, Copy)]
pub(in crate::os) struct GpuHandle(pub(super) NvPhysicalGpuHandle);

// SAFETY: the handle is an opaque token that is only passed back to NVAPI, always under
// `NvApi::calls`; NVAPI handles are process-wide and not tied to a thread.
unsafe impl Send for GpuHandle {}
// SAFETY: as above; the handle is never dereferenced by Orlum.
unsafe impl Sync for GpuHandle {}

/// PCI identifiers of a GPU (`NvAPI_GPU_GetPCIIdentifiers`).
#[derive(Debug, Clone, Copy)]
pub(in crate::os) struct PciIds {
    /// Device id (high 16 bits) and vendor id (low 16 bits).
    pub device_id: u32,
    /// Subsystem device id (high 16 bits) and subsystem vendor id (low 16 bits).
    pub subsystem_id: u32,
    pub revision_id: u32,
    pub ext_device_id: u32,
}

/// The loaded library and the entry points Orlum uses.
pub(in crate::os) struct NvApi {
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
    pub(super) i2c_write: Option<i2c::FnI2cEx>,
    pub(super) i2c_read: Option<i2c::FnI2cEx>,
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

pub(super) fn nvapi_err(what: &str, code: NvStatus) -> Error {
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
    pub(in crate::os) fn load() -> Result<Self> {
        // SAFETY: the name is a NUL-terminated literal; the search is restricted to System32.
        let module =
            unsafe { LoadLibraryExW(w!("nvapi64.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) }
                .map_err(|e| Error::unsupported("nvapi64.dll is not available").with_source(e))?;
        // SAFETY: `module` is loaded; `nvapi_QueryInterface` takes a u32 id and returns a
        // pointer.
        let query: Option<FnQueryInterface> =
            unsafe { crate::os::nvml::sym(module, c"nvapi_QueryInterface") };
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

    pub(super) fn lock(&self) -> std::sync::MutexGuard<'_, ()> {
        self.calls
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Physical GPU handles.
    pub(in crate::os) fn gpus(&self) -> Result<Vec<GpuHandle>> {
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
    pub(in crate::os) fn bus_id(&self, gpu: GpuHandle) -> Result<u32> {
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
    pub(in crate::os) fn gpu_on_bus(&self, bus: u32) -> Result<Option<(GpuHandle, usize)>> {
        for (index, gpu) in self.gpus()?.into_iter().enumerate() {
            if self.bus_id(gpu).ok() == Some(bus) {
                return Ok(Some((gpu, index)));
            }
        }
        Ok(None)
    }

    pub(in crate::os) fn pci_identifiers(&self, gpu: GpuHandle) -> Result<PciIds> {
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

    pub(in crate::os) fn full_name(&self, gpu: GpuHandle) -> Option<String> {
        let f = self.full_name?;
        let mut buf = [0 as c_char; NVAPI_SHORT_STRING_MAX];
        let _g = self.lock();
        // SAFETY: `buf` is an NvAPI_ShortString (64 bytes) as the prototype requires.
        let rc = unsafe { f(gpu.0, buf.as_mut_ptr()) };
        (rc == NVAPI_OK).then(|| crate::os::nvml::c_buf(&buf))
    }

    pub(in crate::os) fn illum_devices_info(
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

    pub(in crate::os) fn illum_zones_info(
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
    pub(in crate::os) fn illum_zones_control(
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
    pub(super) fn set_illum_zones_control(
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
