// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! PawnIO SMBus backend (Windows only).
//!
//! PawnIO (https://pawnio.eu, GPL-2.0-or-later with an IOCTL/LGPL exception) is a signed
//! kernel driver that runs small sandboxed modules. Lightsmith never installs it and never
//! downloads anything:
//!
//! - `PawnIOLib.dll` is loaded at run time by absolute path from the PawnIO install folder
//!   (registry `HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\PawnIO`
//!   `InstallLocation`, else `%ProgramFiles%\PawnIO`), never through the DLL search path or
//!   the current directory. Only the function names and signatures of the PawnIO SDK are
//!   used (`pawnio_version`, `pawnio_open`, `pawnio_load`, `pawnio_execute`, `pawnio_close`).
//! - The SMBus modules (`SmbusI801.bin`, `SmbusPIIX4.bin`, from the PawnIO.Modules release,
//!   LGPL-2.1) are not part of Lightsmith. They are read from `<folder of the running
//!   program>\pawnio\` and the configured folders (the engine adds `<data_root>\pawnio\`).
//! - Every transfer and every PIIX4 port select holds the system-wide SMBus mutex
//!   `Global\Access_SMBUS.HTP.Method` (shared with HWiNFO, OpenRGB and vendor tools). A
//!   timeout is an error; nothing is sent without the mutex.
//!
//! The argument layouts are in [`super::xfer`].

use std::ffi::{CStr, c_char, c_void};
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use lightsmith_core::{Error, Result};
use windows::Win32::Foundation::{
    CloseHandle, FreeLibrary, HANDLE, HMODULE, WAIT_ABANDONED, WAIT_OBJECT_0,
};
use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
use windows::Win32::System::Threading::{
    CreateMutexW, GetCurrentProcess, OpenProcessToken, ReleaseMutex, WaitForSingleObject,
};
use windows::core::{PCSTR, PCWSTR, w};

use super::host::{Host, HostInfo, host_allowed};
use super::xfer::{self, XFER_IN, XFER_OUT, Xfer};
use super::{Backend, PAWNIO_URL, REASON_PAWNIO_MISSING, REASON_PAWNIO_MODULES_MISSING};
use crate::i2c::{I2cBus, check_addr};

/// Module file of the Intel PCH SMBus host (`i2c-i801` equivalent).
pub const MODULE_I801: &str = "SmbusI801.bin";
/// Module file of the AMD FCH SMBus host (`i2c-piix4` equivalent, ports 0 and 1).
pub const MODULE_PIIX4: &str = "SmbusPIIX4.bin";
/// The system-wide SMBus arbitration mutex.
const SMBUS_MUTEX: PCWSTR = w!("Global\\Access_SMBUS.HTP.Method");
/// How long a transfer waits for the SMBus mutex before giving up (no blind writes).
const MUTEX_TIMEOUT_MS: u32 = 500;
/// Largest module blob accepted.
const MAX_MODULE_SIZE: u64 = 1 << 20;
/// `ioctl_set_sleep_mode` value "always sleep" (the module's power-friendly polling mode).
const SLEEP_MODE_ALWAYS_SLEEP: u64 = 2;

const UNINSTALL_KEY: PCWSTR = w!("SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\PawnIO");

type FnVersion = unsafe extern "system" fn(*mut u32) -> i32;
type FnOpen = unsafe extern "system" fn(*mut *mut c_void) -> i32;
type FnLoad = unsafe extern "system" fn(*mut c_void, *const u8, usize) -> i32;
type FnExecute = unsafe extern "system" fn(
    *mut c_void,
    *const c_char,
    *const u64,
    usize,
    *mut u64,
    usize,
    *mut usize,
) -> i32;
type FnClose = unsafe extern "system" fn(*mut c_void) -> i32;

fn missing(message: impl Into<String>, hint: impl Into<String>) -> Error {
    Error::unsupported(message)
        .with_reason(REASON_PAWNIO_MISSING)
        .with_hint(hint)
}

fn install_hint() -> String {
    format!(
        "SMBus lighting needs PawnIO. Install it from {PAWNIO_URL} (Lightsmith never installs it), then restart Lightsmith. It works only in the Lightsmith service or an elevated (Administrator) process."
    )
}

/// Read a string value of the PawnIO uninstall key.
fn uninstall_value(name: PCWSTR) -> Option<String> {
    let mut buf = [0u16; 512];
    let mut size = u32::try_from(std::mem::size_of_val(&buf)).unwrap_or(0);
    // SAFETY: `buf` is a writable buffer of `size` bytes; key and value names are
    // NUL-terminated; RegGetValueW writes at most `size` bytes and updates `size`.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            UNINSTALL_KEY,
            name,
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    if status.is_err() {
        return None;
    }
    let chars = (size as usize / 2).min(buf.len());
    let s = String::from_utf16_lossy(&buf[..chars]);
    let s = s.trim_end_matches('\0').trim().to_owned();
    (!s.is_empty()).then_some(s)
}

/// Folders that may hold `PawnIOLib.dll`, in order: the registered install location, then
/// `%ProgramFiles%\PawnIO`. Only absolute paths.
fn install_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(loc) = uninstall_value(w!("InstallLocation")) {
        dirs.push(PathBuf::from(loc.trim_matches('"')));
    }
    if let Some(pf) = std::env::var_os("ProgramFiles") {
        dirs.push(PathBuf::from(pf).join("PawnIO"));
    }
    dirs.retain(|d| d.is_absolute());
    dirs
}

/// Whether this process runs elevated (or as LocalSystem).
pub fn is_elevated() -> bool {
    let mut token = HANDLE::default();
    // SAFETY: the pseudo handle of the current process is always valid; `token` is a valid
    // out pointer.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }.is_err() {
        return false;
    }
    let mut elevation = TOKEN_ELEVATION::default();
    let mut len = 0u32;
    // SAFETY: `elevation` is a writable TOKEN_ELEVATION and the length matches its size.
    let ok = unsafe {
        GetTokenInformation(
            token,
            TokenElevation,
            Some((&raw mut elevation).cast::<c_void>()),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut len,
        )
    }
    .is_ok();
    // SAFETY: `token` was opened above and is closed exactly once.
    let _ = unsafe { CloseHandle(token) };
    ok && elevation.TokenIsElevated != 0
}

/// What is installed and found, without loading anything (for the probe example and hints).
#[derive(Debug, Clone, Default)]
pub struct PawnIoStatus {
    /// Folder holding `PawnIOLib.dll`.
    pub install_dir: Option<PathBuf>,
    /// `DisplayVersion` of the PawnIO uninstall entry.
    pub version: Option<String>,
    /// Module files found, by name.
    pub modules: Vec<(String, PathBuf)>,
    /// Folders searched for module files.
    pub module_dirs: Vec<PathBuf>,
    pub elevated: bool,
}

/// Module search folders: `<exe folder>\pawnio\`, then `extra`.
pub fn module_dirs(extra: &[PathBuf]) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        dirs.push(dir.join("pawnio"));
    }
    dirs.extend(extra.iter().cloned());
    dirs.retain(|d| d.is_absolute());
    dirs
}

/// Inspect the PawnIO installation (files and registry only; nothing is loaded or opened).
pub fn status(extra_module_dirs: &[PathBuf]) -> PawnIoStatus {
    let install_dir = install_dirs()
        .into_iter()
        .find(|d| d.join("PawnIOLib.dll").is_file());
    let dirs = module_dirs(extra_module_dirs);
    let modules = [MODULE_I801, MODULE_PIIX4]
        .iter()
        .filter_map(|name| {
            dirs.iter()
                .map(|d| d.join(name))
                .find(|p| p.is_file())
                .map(|p| ((*name).to_owned(), p))
        })
        .collect();
    PawnIoStatus {
        install_dir,
        version: uninstall_value(w!("DisplayVersion")),
        modules,
        module_dirs: dirs,
        elevated: is_elevated(),
    }
}

/// The loaded `PawnIOLib.dll`.
struct Lib {
    module: HMODULE,
    version: FnVersion,
    open: FnOpen,
    load: FnLoad,
    execute: FnExecute,
    close: FnClose,
}

// SAFETY: the struct holds a module handle and plain function pointers into that module,
// which stays loaded until `Drop`. PawnIOLib calls are independent per executor handle.
unsafe impl Send for Lib {}
// SAFETY: as above; no interior state is shared between calls.
unsafe impl Sync for Lib {}

impl Drop for Lib {
    fn drop(&mut self) {
        // SAFETY: `module` was loaded by `Lib::load`; every executor holds an `Arc<Lib>`, so
        // nothing from the module is in use any more.
        let _ = unsafe { FreeLibrary(self.module) };
    }
}

/// Look up an export. `T` must be the export's exact function pointer type.
///
/// # Safety
/// `module` must be a loaded module and `T` a function pointer type matching the export.
unsafe fn sym<T: Copy>(module: HMODULE, name: &CStr) -> Option<T> {
    // SAFETY: `module` is loaded (caller contract) and `name` is NUL-terminated.
    let f = unsafe { GetProcAddress(module, PCSTR(name.as_ptr().cast())) }?;
    debug_assert_eq!(std::mem::size_of::<T>(), std::mem::size_of_val(&f));
    // SAFETY: `f` is a non-null function pointer and the caller guarantees `T` is the
    // export's function pointer type (same size as a code pointer).
    Some(unsafe { std::mem::transmute_copy::<_, T>(&f) })
}

impl Lib {
    fn load(dir: &Path) -> Result<Lib> {
        let path = dir.join("PawnIOLib.dll");
        let wide: Vec<u16> = path.as_os_str().encode_wide_nul();
        // SAFETY: `wide` is a NUL-terminated absolute path; dependencies resolve only from the
        // DLL's own folder and System32.
        let module = unsafe {
            LoadLibraryExW(
                PCWSTR(wide.as_ptr()),
                None,
                LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32,
            )
        }
        .map_err(|e| {
            missing(
                format!("cannot load {}: {e}", path.display()),
                install_hint(),
            )
        })?;
        // SAFETY: `module` is loaded and each target type matches the PawnIOLib signature of
        // the symbol looked up.
        let lib = unsafe {
            (|| {
                Some(Lib {
                    module,
                    version: sym(module, c"pawnio_version")?,
                    open: sym(module, c"pawnio_open")?,
                    load: sym(module, c"pawnio_load")?,
                    execute: sym(module, c"pawnio_execute")?,
                    close: sym(module, c"pawnio_close")?,
                })
            })()
        };
        lib.ok_or_else(|| {
            // SAFETY: `module` was loaded above and nothing from it is in use.
            let _ = unsafe { FreeLibrary(module) };
            missing(
                format!("{} lacks a required function", path.display()),
                install_hint(),
            )
        })
    }

    fn version(&self) -> Result<u32> {
        let mut v = 0u32;
        // SAFETY: `v` is a valid out pointer.
        let hr = unsafe { (self.version)(&mut v) };
        if hr < 0 {
            return Err(missing(
                format!("pawnio_version failed (0x{hr:08x}); the PawnIO driver is not running"),
                install_hint(),
            ));
        }
        Ok(v)
    }
}

trait EncodeWideNul {
    fn encode_wide_nul(&self) -> Vec<u16>;
}

impl EncodeWideNul for std::ffi::OsStr {
    fn encode_wide_nul(&self) -> Vec<u16> {
        use std::os::windows::ffi::OsStrExt;
        self.encode_wide().chain(std::iter::once(0)).collect()
    }
}

/// One PawnIO executor with a module loaded.
struct Executor {
    lib: Arc<Lib>,
    handle: *mut c_void,
}

impl Executor {
    fn open(lib: &Arc<Lib>, blob: &[u8]) -> Result<Executor> {
        let mut handle: *mut c_void = std::ptr::null_mut();
        // SAFETY: `handle` is a valid out pointer.
        let hr = unsafe { (lib.open)(&mut handle) };
        if hr < 0 || handle.is_null() {
            return Err(missing(
                format!("pawnio_open failed (0x{hr:08x})"),
                install_hint(),
            ));
        }
        let exec = Executor {
            lib: Arc::clone(lib),
            handle,
        };
        // SAFETY: `handle` is open; `blob` is a readable buffer of `blob.len()` bytes.
        let hr = unsafe { (lib.load)(exec.handle, blob.as_ptr(), blob.len()) };
        if hr < 0 {
            // Usually "not supported": the module's host controller is not in this machine.
            return Err(Error::unsupported(format!(
                "PawnIO module did not load (0x{hr:08x})"
            )));
        }
        Ok(exec)
    }

    fn execute(&self, name: &CStr, input: &[u64], out: &mut [u64]) -> Result<usize> {
        let mut returned = 0usize;
        // SAFETY: `handle` is open with a module loaded; `name` is NUL-terminated; `input`
        // and `out` are valid for their lengths; `returned` is a valid out pointer.
        let hr = unsafe {
            (self.lib.execute)(
                self.handle,
                name.as_ptr(),
                input.as_ptr(),
                input.len(),
                out.as_mut_ptr(),
                out.len(),
                &mut returned,
            )
        };
        if hr < 0 {
            return Err(Error::device_io(format!(
                "PawnIO {} failed (0x{hr:08x})",
                name.to_string_lossy()
            )));
        }
        Ok(returned)
    }
}

impl Drop for Executor {
    fn drop(&mut self) {
        // SAFETY: `handle` was opened by `pawnio_open` and is closed exactly once.
        let _ = unsafe { (self.lib.close)(self.handle) };
    }
}

/// The system-wide SMBus mutex.
struct SmbusMutex(HANDLE);

impl SmbusMutex {
    fn open() -> Result<SmbusMutex> {
        // SAFETY: the name is a NUL-terminated literal; default security attributes.
        let h = unsafe { CreateMutexW(None, false, SMBUS_MUTEX) }.map_err(|e| {
            Error::permission_denied(format!(
                "cannot open the SMBus mutex Global\\Access_SMBUS.HTP.Method: {e}"
            ))
        })?;
        Ok(SmbusMutex(h))
    }

    /// Run `f` holding the mutex. A timeout is an error and `f` does not run.
    fn with<T>(&self, f: impl FnOnce() -> Result<T>) -> Result<T> {
        // SAFETY: `self.0` is a valid mutex handle owned by this struct.
        let wait = unsafe { WaitForSingleObject(self.0, MUTEX_TIMEOUT_MS) };
        if wait != WAIT_OBJECT_0 && wait != WAIT_ABANDONED {
            return Err(Error::device_io(
                "the SMBus is busy (another program holds Global\\Access_SMBUS.HTP.Method); nothing was sent",
            )
            .with_reason("busy"));
        }
        let r = f();
        // SAFETY: this thread owns the mutex (acquired above).
        let _ = unsafe { ReleaseMutex(self.0) };
        r
    }
}

impl Drop for SmbusMutex {
    fn drop(&mut self) {
        // SAFETY: the handle was created by `CreateMutexW` and is closed exactly once.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// An SMBus host bound through a PawnIO module.
pub struct PawnIoBus {
    exec: Executor,
    mutex: SmbusMutex,
    info: HostInfo,
    /// `Some(port)` for PIIX4 hosts: the port is selected (and the primary port restored)
    /// under the mutex around every transfer.
    piix4_port: Option<u8>,
}

// SAFETY: the PawnIO executor handle and the mutex handle are process-wide handles usable
// from any thread. `Host` serialises every use of a `PawnIoBus` behind its own mutex, and
// the SMBus mutex is acquired and released on the same thread inside one call.
unsafe impl Send for PawnIoBus {}

impl fmt::Debug for PawnIoBus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PawnIoBus")
            .field("info", &self.info)
            .finish()
    }
}

impl PawnIoBus {
    fn port_sel(&self, port: i64) -> Result<i64> {
        let mut out = [0u64; 1];
        self.exec
            .execute(c"ioctl_piix4_port_sel", &[port as u64], &mut out)?;
        Ok(out[0] as i64)
    }

    fn transfer(&self, addr: u8, x: &Xfer<'_>) -> Result<[u64; XFER_OUT]> {
        check_addr(addr)?;
        let input: [u64; XFER_IN] = xfer::pack(addr, x)?;
        self.mutex.with(|| {
            let restore = match self.piix4_port {
                Some(port) => {
                    let old = self.port_sel(i64::from(port))?;
                    // Port 1 is a separate register block; only the primary port index is
                    // shared hardware state that other software may rely on.
                    (port == 0 && old != 0).then_some(old)
                }
                None => None,
            };
            let mut out = [0u64; XFER_OUT];
            let r = self.exec.execute(c"ioctl_smbus_xfer", &input, &mut out);
            if let Some(old) = restore {
                let _ = self.port_sel(old);
            }
            r.map(|_| out)
        })
    }
}

impl I2cBus for PawnIoBus {
    fn label(&self) -> String {
        format!("PawnIO {}", self.info.label())
    }
    fn read_byte(&mut self, addr: u8) -> Result<u8> {
        Ok(self.transfer(addr, &Xfer::ReadByte)?[0] as u8)
    }
    fn read_byte_data(&mut self, addr: u8, command: u8) -> Result<u8> {
        Ok(self.transfer(addr, &Xfer::ReadByteData(command))?[0] as u8)
    }
    fn read_word_data(&mut self, addr: u8, command: u8) -> Result<u16> {
        Ok(self.transfer(addr, &Xfer::ReadWordData(command))?[0] as u16)
    }
    fn read_block_data(&mut self, addr: u8, command: u8) -> Result<Vec<u8>> {
        xfer::unpack_block(&self.transfer(addr, &Xfer::ReadBlockData(command))?)
    }
    fn write_byte(&mut self, addr: u8, value: u8) -> Result<()> {
        self.transfer(addr, &Xfer::WriteByte(value)).map(drop)
    }
    fn write_byte_data(&mut self, addr: u8, command: u8, value: u8) -> Result<()> {
        self.transfer(addr, &Xfer::WriteByteData(command, value))
            .map(drop)
    }
    fn write_word_data(&mut self, addr: u8, command: u8, value: u16) -> Result<()> {
        self.transfer(addr, &Xfer::WriteWordData(command, value))
            .map(drop)
    }
    fn write_block_data(&mut self, addr: u8, command: u8, data: &[u8]) -> Result<()> {
        self.transfer(addr, &Xfer::WriteBlockData(command, data))
            .map(drop)
    }
}

/// Load a module blob, refusing anything implausibly large.
fn read_module(path: &Path) -> Result<Vec<u8>> {
    let len = std::fs::metadata(path)
        .map_err(|e| Error::unsupported(format!("cannot read {}: {e}", path.display())))?
        .len();
    if len == 0 || len > MAX_MODULE_SIZE {
        return Err(Error::unsupported(format!(
            "{} has an unexpected size ({len} bytes)",
            path.display()
        )));
    }
    std::fs::read(path)
        .map_err(|e| Error::unsupported(format!("cannot read {}: {e}", path.display())))
}

/// Open one module instance and identify its host. No bus traffic: `ioctl_identity` reads
/// PCI configuration space only, `ioctl_set_sleep_mode` changes the module's polling.
fn bind(lib: &Arc<Lib>, blob: &[u8], piix4_port: Option<u8>) -> Result<PawnIoBus> {
    let exec = Executor::open(lib, blob)?;
    let mut out = [0u64; 3];
    exec.execute(c"ioctl_identity", &[0], &mut out)?;
    let id = xfer::unpack_identity(&out);
    let mut sleep_out = [0u64; 1];
    let _ = exec.execute(
        c"ioctl_set_sleep_mode",
        &[SLEEP_MODE_ALWAYS_SLEEP],
        &mut sleep_out[..0],
    );
    let info = HostInfo {
        driver: id.name,
        port: piix4_port.unwrap_or(0),
        pci_vendor: id.pci_vendor,
        pci_device: id.pci_device,
        pci_subsys_vendor: id.pci_subsys_vendor,
        pci_subsys_device: id.pci_subsys_device,
    };
    Ok(PawnIoBus {
        exec,
        mutex: SmbusMutex::open()?,
        info,
        piix4_port,
    })
}

/// The PawnIO [`Backend`].
pub struct PawnIoBackend {
    extra_module_dirs: Vec<PathBuf>,
}

impl PawnIoBackend {
    pub fn new(extra_module_dirs: Vec<PathBuf>) -> Self {
        Self { extra_module_dirs }
    }
}

impl Backend for PawnIoBackend {
    fn hosts(&self) -> Result<Vec<Host>> {
        let st = status(&self.extra_module_dirs);
        let Some(dir) = st.install_dir.clone() else {
            return Err(missing("PawnIO is not installed", install_hint()));
        };
        if st.modules.is_empty() {
            let searched: Vec<String> = st
                .module_dirs
                .iter()
                .map(|d| d.display().to_string())
                .collect();
            return Err(Error::unsupported("the PawnIO SMBus modules were not found")
                .with_reason(REASON_PAWNIO_MODULES_MISSING)
                .with_hint(format!(
                    "Copy {MODULE_PIIX4} (AMD) and/or {MODULE_I801} (Intel) from the PawnIO.Modules release (https://github.com/namazso/PawnIO.Modules/releases) into one of: {}. Lightsmith does not download them.",
                    searched.join("; ")
                )));
        }
        if !st.elevated {
            return Err(missing(
                "PawnIO needs Administrator rights",
                "Run SMBus lighting from the Lightsmith service (or an elevated `lightsmithd run`). Nothing was sent on the bus.",
            ));
        }
        let lib = Arc::new(Lib::load(&dir)?);
        let version = lib.version()?;
        tracing::info!(bus = super::BUS, driver = "pawnio", version = format_args!("0x{version:08x}"), dir = %dir.display(), "PawnIO loaded");

        let mut hosts = Vec::new();
        for (name, path) in &st.modules {
            let blob = match read_module(path) {
                Ok(b) => b,
                Err(e) => {
                    tracing::warn!(bus = super::BUS, driver = "pawnio", module = %name, error = %e, "module not usable");
                    continue;
                }
            };
            let ports: &[Option<u8>] = if name == MODULE_PIIX4 {
                &[Some(0), Some(1)]
            } else {
                &[None]
            };
            for &port in ports {
                match bind(&lib, &blob, port) {
                    Ok(b) => {
                        if host_allowed(b.info.pci_vendor, b.info.pci_device).is_none() {
                            tracing::info!(bus = super::BUS, driver = "pawnio", host = %b.info.label(), "SMBus host not on the allow-list; closed");
                            continue;
                        }
                        let info = b.info.clone();
                        hosts.push(Host::new(info, Box::new(b)));
                    }
                    Err(e) => {
                        tracing::debug!(bus = super::BUS, driver = "pawnio", module = %name, error = %e, "module did not bind");
                    }
                }
            }
        }
        Ok(hosts)
    }
}
