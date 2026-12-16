// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! NVIDIA GPU readings through the NVIDIA Management Library (add-device-capabilities D10).
//! When the experimental `nvapi_illum` driver is enabled, the same device also carries the
//! board partner (`model`) and the GPU's illumination zones from NVAPI (`nvapi.rs`,
//! add-broad-device-support D8). On Gigabyte boards with the experimental `gigabyte_gpu`
//! driver enabled, it carries the RGB Fusion 2 zones driven over NVAPI I2C instead
//! (`gigabyte_gpu.rs`); NVAPI illumination zones win when the card reports any.
//!
//! `nvml.dll` ships with the NVIDIA display driver in System32. It is loaded at run time with
//! `LOAD_LIBRARY_SEARCH_SYSTEM32` (never from the working or program directory); nothing
//! NVIDIA-owned is redistributed and no NVIDIA header or code is copied. Only query functions
//! are called: no clocks, power limits, fan speeds or any other setting is ever changed.
//! Function names and struct layouts follow NVIDIA's public NVML API reference.

use std::ffi::{CStr, c_char, c_int, c_uint, c_void};
use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use orlum_core::property::ids;
use orlum_core::{
    DeviceId, DeviceInfo, DeviceKind, Error, ModeSettings, ParamValue, PropertyGroup, PropertySpec,
    PropertyUnit, Result,
};
use windows::Win32::Foundation::{FreeLibrary, HMODULE};
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows::core::{PCSTR, PCWSTR, w};

use super::{GpuPolicy, gigabyte_gpu, nvapi};
use crate::gpu_i2c::PciIdentity;
use crate::gpu_i2c::gigabyte::{self, Controller};
use crate::{Device, Frame, check_frame_len};

type NvmlReturn = c_int;
type NvmlDevice = *mut c_void;

const NVML_SUCCESS: NvmlReturn = 0;
const NVML_TEMPERATURE_GPU: c_uint = 0;
const NAME_BUFFER: usize = 96;

#[repr(C)]
#[derive(Default)]
struct Utilization {
    gpu: c_uint,
    memory: c_uint,
}

#[repr(C)]
#[derive(Default)]
struct Memory {
    total: u64,
    free: u64,
    used: u64,
}

#[repr(C)]
struct PciInfo {
    bus_id_legacy: [c_char; 16],
    domain: c_uint,
    bus: c_uint,
    device: c_uint,
    pci_device_id: c_uint,
    pci_sub_system_id: c_uint,
    bus_id: [c_char; 32],
}

impl PciInfo {
    /// Vendor, device and subsystem ids (`pciDeviceId` and `pciSubSystemId` both hold the
    /// device id in the high 16 bits and the vendor id in the low 16 bits).
    fn identity(&self) -> PciIdentity {
        PciIdentity::from_words(self.pci_device_id, self.pci_sub_system_id)
    }
}

#[repr(C)]
#[derive(Default)]
struct FanSpeedInfo {
    version: c_uint,
    fan: c_uint,
    speed: c_uint,
}

/// `NVML_STRUCT_VERSION(FanSpeedInfo, 1)`: struct size with the version in the top byte.
const FAN_SPEED_INFO_V1: c_uint = (size_of::<FanSpeedInfo>() as c_uint) | (1 << 24);

type FnVoid = unsafe extern "C" fn() -> NvmlReturn;
type FnCount = unsafe extern "C" fn(*mut c_uint) -> NvmlReturn;
type FnHandle = unsafe extern "C" fn(c_uint, *mut NvmlDevice) -> NvmlReturn;
type FnName = unsafe extern "C" fn(NvmlDevice, *mut c_char, c_uint) -> NvmlReturn;
type FnTemp = unsafe extern "C" fn(NvmlDevice, c_uint, *mut c_uint) -> NvmlReturn;
type FnUtil = unsafe extern "C" fn(NvmlDevice, *mut Utilization) -> NvmlReturn;
type FnMem = unsafe extern "C" fn(NvmlDevice, *mut Memory) -> NvmlReturn;
type FnPci = unsafe extern "C" fn(NvmlDevice, *mut PciInfo) -> NvmlReturn;
type FnNumFans = unsafe extern "C" fn(NvmlDevice, *mut c_uint) -> NvmlReturn;
type FnFanSpeed = unsafe extern "C" fn(NvmlDevice, c_uint, *mut c_uint) -> NvmlReturn;
type FnFanRpm = unsafe extern "C" fn(NvmlDevice, *mut FanSpeedInfo) -> NvmlReturn;
type FnVersion = unsafe extern "C" fn(*mut c_char, c_uint) -> NvmlReturn;

/// The loaded library and the query entry points Orlum uses.
pub(super) struct Nvml {
    module: HMODULE,
    shutdown: FnVoid,
    count: FnCount,
    handle: FnHandle,
    name: FnName,
    temperature: FnTemp,
    utilization: FnUtil,
    memory: FnMem,
    pci: FnPci,
    num_fans: Option<FnNumFans>,
    fan_speed: Option<FnFanSpeed>,
    fan_rpm: Option<FnFanRpm>,
    driver_version: Option<FnVersion>,
}

// SAFETY: NVML is documented as thread-safe; the struct holds only a module handle and plain
// function pointers into that module, which stays loaded until `Drop`.
unsafe impl Send for Nvml {}
// SAFETY: as above; every call goes through NVML's own synchronization.
unsafe impl Sync for Nvml {}

impl fmt::Debug for Nvml {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Nvml").finish_non_exhaustive()
    }
}

fn nvml_err(what: &str, code: NvmlReturn) -> Error {
    Error::device_io(format!("{what} failed (NVML error {code})"))
}

/// Look up an export. `T` must be the export's exact function pointer type.
///
/// # Safety
/// `module` must be a loaded module and `T` a function pointer type matching the export.
pub(super) unsafe fn sym<T: Copy>(module: HMODULE, name: &CStr) -> Option<T> {
    // SAFETY: `module` is loaded (caller contract) and `name` is NUL-terminated.
    let f = unsafe { GetProcAddress(module, PCSTR(name.as_ptr().cast())) }?;
    debug_assert_eq!(size_of::<T>(), size_of_val(&f));
    // SAFETY: `f` is a non-null function pointer and the caller guarantees `T` is the
    // export's function pointer type (same size as a code pointer).
    Some(unsafe { std::mem::transmute_copy::<_, T>(&f) })
}

impl Nvml {
    /// Load `nvml.dll` from System32 and initialise it.
    pub(super) fn load() -> Result<Self> {
        Self::load_named(w!("nvml.dll"))
    }

    /// Load the named System32 library as NVML. `name` must be a NUL-terminated wide string
    /// (a `w!` literal); only tests pass anything other than `nvml.dll`.
    fn load_named(name: PCWSTR) -> Result<Self> {
        // SAFETY: the name is a NUL-terminated literal; the search is restricted to System32.
        let module = unsafe { LoadLibraryExW(name, None, LOAD_LIBRARY_SEARCH_SYSTEM32) }
            .map_err(|e| Error::unsupported("nvml.dll is not available").with_source(e))?;
        // SAFETY: `module` is loaded and `nvmlInit_v2` takes no arguments.
        let init: Option<FnVoid> = unsafe { sym(module, c"nvmlInit_v2") };
        let (Some(init), Some(lib)) = (init, Self::resolve(module)) else {
            // SAFETY: `module` was loaded above and nothing from it is in use. No `Nvml`
            // exists yet, so its `Drop` (which calls shutdown) does not run.
            let _ = unsafe { FreeLibrary(module) };
            return Err(Error::unsupported("nvml.dll lacks a required function"));
        };
        // SAFETY: calling the resolved init entry point with no arguments, as documented.
        let rc = unsafe { init() };
        if rc != NVML_SUCCESS {
            // Init failed, so shutdown must not run: skip `Drop` and free the module only.
            std::mem::forget(lib);
            // SAFETY: `module` was loaded above and nothing from it is in use.
            let _ = unsafe { FreeLibrary(module) };
            return Err(nvml_err("nvmlInit_v2", rc));
        }
        Ok(lib)
    }

    fn resolve(m: HMODULE) -> Option<Self> {
        // SAFETY: `m` is loaded and each target type matches the documented NVML signature
        // of the symbol looked up.
        unsafe {
            Some(Self {
                module: m,
                shutdown: sym(m, c"nvmlShutdown")?,
                count: sym(m, c"nvmlDeviceGetCount_v2")?,
                handle: sym(m, c"nvmlDeviceGetHandleByIndex_v2")?,
                name: sym(m, c"nvmlDeviceGetName")?,
                temperature: sym(m, c"nvmlDeviceGetTemperature")?,
                utilization: sym(m, c"nvmlDeviceGetUtilizationRates")?,
                memory: sym(m, c"nvmlDeviceGetMemoryInfo")?,
                pci: sym(m, c"nvmlDeviceGetPciInfo_v3")?,
                num_fans: sym(m, c"nvmlDeviceGetNumFans"),
                fan_speed: sym(m, c"nvmlDeviceGetFanSpeed_v2"),
                fan_rpm: sym(m, c"nvmlDeviceGetFanSpeedRPM"),
                driver_version: sym(m, c"nvmlSystemGetDriverVersion"),
            })
        }
    }

    fn device(&self, index: u32) -> Result<NvmlDevice> {
        let mut dev: NvmlDevice = std::ptr::null_mut();
        // SAFETY: `dev` is a valid out pointer for the call.
        let rc = unsafe { (self.handle)(index, &raw mut dev) };
        if rc != NVML_SUCCESS {
            return Err(nvml_err("nvmlDeviceGetHandleByIndex_v2", rc));
        }
        Ok(dev)
    }

    /// `(index, PCI identity)` for every GPU.
    pub(super) fn gpus(&self) -> Result<Vec<(u32, PciIdentity)>> {
        let mut n: c_uint = 0;
        // SAFETY: `n` is a valid out pointer.
        let rc = unsafe { (self.count)(&raw mut n) };
        if rc != NVML_SUCCESS {
            return Err(nvml_err("nvmlDeviceGetCount_v2", rc));
        }
        let mut out = Vec::new();
        for i in 0..n {
            let dev = self.device(i)?;
            let pci = self.pci_info(dev)?;
            out.push((i, pci.identity()));
        }
        Ok(out)
    }

    fn pci_info(&self, dev: NvmlDevice) -> Result<PciInfo> {
        let mut pci = PciInfo {
            bus_id_legacy: [0; 16],
            domain: 0,
            bus: 0,
            device: 0,
            pci_device_id: 0,
            pci_sub_system_id: 0,
            bus_id: [0; 32],
        };
        // SAFETY: `dev` came from NVML and `pci` is a writable struct of the documented layout.
        let rc = unsafe { (self.pci)(dev, &raw mut pci) };
        if rc != NVML_SUCCESS {
            return Err(nvml_err("nvmlDeviceGetPciInfo_v3", rc));
        }
        Ok(pci)
    }

    fn name(&self, dev: NvmlDevice) -> Option<String> {
        let mut buf = [0 as c_char; NAME_BUFFER];
        // SAFETY: `buf` is writable for NAME_BUFFER bytes, which is passed as its length.
        let rc = unsafe { (self.name)(dev, buf.as_mut_ptr(), NAME_BUFFER as c_uint) };
        (rc == NVML_SUCCESS).then(|| c_buf(&buf))
    }

    fn driver_version(&self) -> Option<String> {
        let f = self.driver_version?;
        let mut buf = [0 as c_char; 80];
        // SAFETY: `buf` is writable for 80 bytes, which is passed as its length.
        let rc = unsafe { f(buf.as_mut_ptr(), 80) };
        (rc == NVML_SUCCESS).then(|| c_buf(&buf))
    }

    fn temperature(&self, dev: NvmlDevice) -> Result<f64> {
        let mut t: c_uint = 0;
        // SAFETY: `t` is a valid out pointer.
        let rc = unsafe { (self.temperature)(dev, NVML_TEMPERATURE_GPU, &raw mut t) };
        if rc != NVML_SUCCESS {
            return Err(nvml_err("nvmlDeviceGetTemperature", rc));
        }
        Ok(f64::from(t))
    }

    fn gpu_load(&self, dev: NvmlDevice) -> Result<f64> {
        let mut u = Utilization::default();
        // SAFETY: `u` is a writable struct of the documented layout.
        let rc = unsafe { (self.utilization)(dev, &raw mut u) };
        if rc != NVML_SUCCESS {
            return Err(nvml_err("nvmlDeviceGetUtilizationRates", rc));
        }
        let _ = u.memory;
        Ok(f64::from(u.gpu.min(100)))
    }

    fn memory_used(&self, dev: NvmlDevice) -> Result<f64> {
        let mut m = Memory::default();
        // SAFETY: `m` is a writable struct of the documented layout.
        let rc = unsafe { (self.memory)(dev, &raw mut m) };
        if rc != NVML_SUCCESS || m.total == 0 {
            return Err(nvml_err("nvmlDeviceGetMemoryInfo", rc));
        }
        let _ = m.free;
        Ok(((m.used as f64 / m.total as f64) * 1000.0).round() / 10.0)
    }

    fn num_fans(&self, dev: NvmlDevice) -> u32 {
        let Some(f) = self.num_fans else {
            return 0;
        };
        let mut n: c_uint = 0;
        // SAFETY: `n` is a valid out pointer.
        let rc = unsafe { f(dev, &raw mut n) };
        if rc == NVML_SUCCESS { n.min(8) } else { 0 }
    }

    fn fan_duty(&self, dev: NvmlDevice, fan: u32) -> Result<f64> {
        let f = self
            .fan_speed
            .ok_or_else(|| Error::unsupported("nvmlDeviceGetFanSpeed_v2 is not available"))?;
        let mut s: c_uint = 0;
        // SAFETY: `s` is a valid out pointer.
        let rc = unsafe { f(dev, fan, &raw mut s) };
        if rc != NVML_SUCCESS {
            return Err(nvml_err("nvmlDeviceGetFanSpeed_v2", rc));
        }
        Ok(f64::from(s.min(100)))
    }

    fn fan_rpm(&self, dev: NvmlDevice, fan: u32) -> Result<f64> {
        let f = self
            .fan_rpm
            .ok_or_else(|| Error::unsupported("nvmlDeviceGetFanSpeedRPM is not available"))?;
        let mut info = FanSpeedInfo {
            version: FAN_SPEED_INFO_V1,
            fan,
            speed: 0,
        };
        // SAFETY: `info` is a writable, versioned struct of the documented layout.
        let rc = unsafe { f(dev, &raw mut info) };
        if rc != NVML_SUCCESS {
            return Err(nvml_err("nvmlDeviceGetFanSpeedRPM", rc));
        }
        Ok(f64::from(info.speed))
    }
}

impl Drop for Nvml {
    fn drop(&mut self) {
        // SAFETY: init succeeded for every constructed `Nvml` (see `load`); shutdown is called
        // once, then the module is released after its last use.
        unsafe {
            let _ = (self.shutdown)();
            let _ = FreeLibrary(self.module);
        }
    }
}

pub(super) fn c_buf(buf: &[c_char]) -> String {
    let bytes: Vec<u8> = buf
        .iter()
        .take_while(|&&c| c != 0)
        .map(|&c| c as u8)
        .collect();
    String::from_utf8_lossy(&bytes).trim().to_owned()
}

/// Who drives a GPU's lights.
enum GpuLighting {
    /// Sensors only.
    None,
    /// NVAPI illumination zones (`nvapi_illum`).
    Illumination(nvapi::Illumination),
    /// Gigabyte RGB Fusion 2 over NVAPI I2C (`gigabyte_gpu`).
    Gigabyte(Box<Controller>),
}

impl GpuLighting {
    fn driver(&self) -> &'static str {
        match self {
            Self::Gigabyte(_) => gigabyte::DRIVER,
            _ => nvapi::DRIVER,
        }
    }
}

/// One NVIDIA GPU: read-only, volatile sensor properties, plus lighting zones from NVAPI
/// illumination (`nvapi_illum`) or Gigabyte RGB Fusion 2 (`gigabyte_gpu`) when enabled.
pub(super) struct GpuDevice {
    lib: Arc<Nvml>,
    dev: NvmlDevice,
    info: DeviceInfo,
    interval: Duration,
    lighting: GpuLighting,
    /// Status hint (a switched-off lighting driver, an unknown layout, a failed handshake).
    hint: Option<String>,
    /// The lighting driver that is switched off for this card, when nothing lights it.
    switched_off: Option<&'static str>,
}

// SAFETY: `dev` is an opaque NVML handle that NVML allows to be used from any thread; the
// library it belongs to is kept alive by `lib`.
unsafe impl Send for GpuDevice {}

impl GpuDevice {
    pub(super) fn open(
        lib: Arc<Nvml>,
        id: DeviceId,
        index: u32,
        interval: Duration,
        nvapi: Option<Arc<nvapi::NvApi>>,
        policy: &GpuPolicy,
    ) -> Result<Self> {
        let dev = lib.device(index)?;
        let name = lib
            .name(dev)
            .unwrap_or_else(|| format!("NVIDIA GPU {index}"));
        let pci = lib.pci_info(dev).ok();
        let location = pci
            .as_ref()
            .map_or_else(|| id.to_string(), |p| format!("PCI {}", c_buf(&p.bus_id)));
        // NVAPI is only passed in when `nvapi_illum` or `gigabyte_gpu` may use it; it is
        // matched by PCI bus. Illumination zones are queried only for `nvapi_illum`.
        let mut board = match (&nvapi, &pci) {
            (Some(api), Some(p)) => nvapi::probe_board(api, p.bus, &id, policy.illum),
            _ => nvapi::Board::default(),
        };
        // Precedence: NVAPI illumination zones when the card reports any (only queried with
        // `nvapi_illum` allowed); otherwise `gigabyte_gpu` on Gigabyte boards.
        let (gpu_lighting, hint) = match board.illumination.take() {
            Some(illum) => (GpuLighting::Illumination(illum), None),
            None => {
                let nvapi_gpu = nvapi
                    .as_ref()
                    .zip(board.gpu)
                    .map(|(api, (gpu, index))| (api, gpu, index));
                let a = gigabyte_gpu::attach(
                    &policy.gigabyte,
                    pci.as_ref().map(PciInfo::identity),
                    nvapi_gpu,
                    &id,
                );
                match a.controller {
                    Some(c) => (GpuLighting::Gigabyte(Box::new(c)), a.hint),
                    None => (GpuLighting::None, a.hint),
                }
            }
        };
        let switched_off = match &gpu_lighting {
            GpuLighting::None => policy.switched_off(pci.as_ref().map(PciInfo::identity)),
            _ => None,
        };
        let lighting = match &gpu_lighting {
            GpuLighting::Gigabyte(c) => {
                let d = c.description();
                nvapi::Lighting {
                    zones: d.zones.clone(),
                    modes: d.modes.clone(),
                    caps: d.caps,
                    min_frame_interval: d.min_frame_interval,
                }
            }
            GpuLighting::Illumination(i) => nvapi::lighting(i.zones())?,
            GpuLighting::None => nvapi::lighting(&[])?,
        };

        // Publish only the readings this card answers (system-sensors spec).
        let mut properties = Vec::new();
        if lib.temperature(dev).is_ok() {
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
        if lib.gpu_load(dev).is_ok() {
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
        if lib.memory_used(dev).is_ok() {
            properties.push(
                PropertySpec::number(
                    &ids::load("gpu_memory"),
                    PropertyGroup::Sensors,
                    "Graphics memory use",
                    0.0,
                    100.0,
                )
                .with_unit(PropertyUnit::Percent)
                .volatile(),
            );
        }
        let fans = lib.num_fans(dev);
        for fan in 0..fans {
            let n = fan + 1;
            if lib.fan_duty(dev, fan).is_ok() {
                // Read-only in this change (design D8: fan control waits for add-fan-control).
                properties.push(
                    PropertySpec::number(
                        &ids::fan_duty(n),
                        PropertyGroup::Fans,
                        &format!("Fan {n} speed"),
                        0.0,
                        100.0,
                    )
                    .with_unit(PropertyUnit::Percent)
                    .volatile(),
                );
            }
            if lib.fan_rpm(dev, fan).is_ok() {
                properties.push(
                    PropertySpec::number(
                        &ids::fan_rpm(n),
                        PropertyGroup::Fans,
                        &format!("Fan {n}"),
                        0.0,
                        10000.0,
                    )
                    .with_unit(PropertyUnit::Rpm)
                    .volatile(),
                );
            }
        }

        let info = DeviceInfo::new(id, DeviceKind::Gpu, "NVIDIA", name, location)
            .with_zones(lighting.zones)
            .with_modes(lighting.modes)
            .with_caps(lighting.caps)
            .with_min_frame_interval(lighting.min_frame_interval)
            // The board partner tells the catalog which card this is; NVML knows it even
            // when NVAPI was not asked.
            .with_model(board.model.or_else(|| {
                pci.as_ref()
                    .map(|p| nvapi::partner_model(p.pci_sub_system_id))
            }))
            .with_firmware_version(lib.driver_version().map(|v| format!("driver {v}")))
            .with_properties(properties);
        info.validate()?;
        Ok(Self {
            lib,
            dev,
            info,
            interval,
            lighting: gpu_lighting,
            hint,
            switched_off,
        })
    }

    fn read(&self, id: &str) -> Option<Result<f64>> {
        let fan = |rest: &str, suffix: &str| -> Option<u32> {
            rest.strip_prefix("fan.")?
                .strip_suffix(suffix)?
                .parse::<u32>()
                .ok()?
                .checked_sub(1)
        };
        Some(match id {
            "temp.gpu" => self.lib.temperature(self.dev),
            "load.gpu" => self.lib.gpu_load(self.dev),
            "load.gpu_memory" => self.lib.memory_used(self.dev),
            _ => {
                if let Some(f) = fan(id, ".duty") {
                    self.lib.fan_duty(self.dev, f)
                } else {
                    self.lib.fan_rpm(self.dev, fan(id, ".rpm")?)
                }
            }
        })
    }
}

impl Device for GpuDevice {
    fn experimental(&self) -> bool {
        !matches!(self.lighting, GpuLighting::None)
    }

    fn lighting_driver(&self) -> Option<(&'static str, bool)> {
        match &self.lighting {
            GpuLighting::None => self.switched_off.map(|name| (name, false)),
            lit => Some((lit.driver(), true)),
        }
    }

    fn info(&self) -> &DeviceInfo {
        &self.info
    }

    fn set_mode(&mut self, index: usize, settings: &ModeSettings) -> Result<()> {
        let mode = self.info.modes.get(index).ok_or_else(|| {
            Error::not_found(format!(
                "mode index {index} not found on device '{}'",
                self.info.id
            ))
        });
        let driver = self.lighting.driver();
        match &mut self.lighting {
            GpuLighting::None => Err(super::read_only(&self.info.id)),
            // Only "Direct": frames are written as manual zone colours.
            GpuLighting::Illumination(_) => mode?.params.validate(settings),
            GpuLighting::Gigabyte(c) => {
                mode?;
                c.set_mode(index, settings).inspect_err(|e| {
                    tracing::debug!(
                        device_id = %self.info.id,
                        bus = "os",
                        driver,
                        error = %e,
                        "GPU lighting mode write failed"
                    );
                })
            }
        }
    }

    fn write_frame(&mut self, frame: Frame<'_>) -> Result<()> {
        if matches!(self.lighting, GpuLighting::None) {
            return Err(super::read_only(&self.info.id));
        }
        check_frame_len(&self.info, &frame)?;
        let Frame::Rgb(colors) = frame else {
            return Err(Error::invalid_params("GPU lighting takes RGB frames"));
        };
        let driver = self.lighting.driver();
        let result = match &mut self.lighting {
            GpuLighting::None => Ok(()),
            GpuLighting::Illumination(illum) => illum.write(colors),
            GpuLighting::Gigabyte(c) => c.write_frame(colors),
        };
        result.inspect_err(|e| {
            tracing::debug!(
                device_id = %self.info.id,
                bus = "os",
                driver,
                error = %e,
                "GPU lighting write failed"
            );
        })
    }

    fn status_hint(&self) -> Option<String> {
        self.hint.clone()
    }

    fn read_properties(&mut self, ids: &[&str]) -> Result<Vec<(String, ParamValue)>> {
        let mut out = Vec::with_capacity(ids.len());
        let mut failure = None;
        for &id in ids {
            match self.read(id) {
                Some(Ok(v)) => out.push((id.to_owned(), ParamValue::Number(v))),
                Some(Err(e)) => {
                    tracing::debug!(
                        device_id = %self.info.id,
                        bus = "os",
                        driver = "nvml",
                        property = id,
                        error = %e,
                        "sensor read failed"
                    );
                    failure = Some(e);
                }
                None => {}
            }
        }
        // Nothing at all answered: a failed read, not just a sensor this card lacks.
        match failure {
            Some(e) if out.is_empty() => Err(e),
            _ => Ok(out),
        }
    }

    fn property_poll_interval(&self) -> Option<Duration> {
        Some(self.interval)
    }

    fn close(&mut self) -> Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use orlum_core::ErrorCode;

    use super::*;

    /// A missing library is reported as `unsupported`, never a panic (task 5.3).
    #[test]
    fn missing_library_is_unsupported() {
        let err = Nvml::load_named(w!("orlum-no-such-library.dll")).unwrap_err();
        assert_eq!(err.code(), ErrorCode::Unsupported);
    }

    /// A System32 library without the NVML exports is rejected before anything is called.
    #[test]
    fn library_without_nvml_exports_is_unsupported() {
        let err = Nvml::load_named(w!("version.dll")).unwrap_err();
        assert_eq!(err.code(), ErrorCode::Unsupported);
    }
}
