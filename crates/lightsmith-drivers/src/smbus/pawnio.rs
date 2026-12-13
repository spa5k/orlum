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
//!   program>\pawnio\` and the configured folders (the engine adds `<data_root>\pawnio\`),
//!   and loaded only when their SHA-256 is on [`super::backend::KNOWN_MODULES`].
//! - Every transfer, every group of transfers and every PIIX4 port select holds the
//!   system-wide SMBus mutex `Global\Access_SMBUS.HTP.Method` (shared with HWiNFO, OpenRGB
//!   and vendor tools). A timeout is an error; nothing is sent without the mutex.
//! - PIIX4 port 1 (the auxiliary controller) is bound only with `[smbus] piix4_aux_port`.
//!
//! The transfer logic (write policy, grouping, port audit) is in [`super::backend`]; the
//! argument layouts are in [`super::xfer`].

use std::ffi::{CStr, c_char, c_void};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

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

use super::backend::{
    self, KnownModule, LockOutcome, ModuleBus, ModuleExec, PortAudit, SystemLock,
};
use super::guard::WritePolicy;
use super::host::{Host, HostInfo, host_allowed};
use super::xfer::{self, BlockLayout};
use super::{Backend, PAWNIO_URL, REASON_PAWNIO_MISSING, REASON_PAWNIO_MODULES_MISSING};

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

/// A module file found on disk (read and hashed, never loaded by [`status`]).
#[derive(Debug, Clone)]
pub struct ModuleFile {
    pub name: String,
    pub path: PathBuf,
    /// SHA-256 (lowercase hex), or the read error.
    pub sha256: std::result::Result<String, String>,
    /// The allow-list entry, when the hash is a verified build.
    pub known: Option<&'static KnownModule>,
}

/// What is installed and found, without loading anything (for the probe example and hints).
#[derive(Debug, Clone, Default)]
pub struct PawnIoStatus {
    /// Folder holding `PawnIOLib.dll`.
    pub install_dir: Option<PathBuf>,
    /// `DisplayVersion` of the PawnIO uninstall entry.
    pub version: Option<String>,
    /// Module files found, by name.
    pub modules: Vec<ModuleFile>,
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

/// Inspect the PawnIO installation (files and registry only; module files are read and
/// hashed, nothing is loaded or opened).
pub fn status(extra_module_dirs: &[PathBuf]) -> PawnIoStatus {
    let install_dir = install_dirs()
        .into_iter()
        .find(|d| d.join("PawnIOLib.dll").is_file());
    let dirs = module_dirs(extra_module_dirs);
    let modules = [MODULE_I801, MODULE_PIIX4]
        .iter()
        .filter_map(|name| {
            let path = dirs.iter().map(|d| d.join(name)).find(|p| p.is_file())?;
            let sha256 = read_module(&path)
                .map(|b| backend::sha256_hex(&b))
                .map_err(|e| e.to_string());
            let known = sha256
                .as_ref()
                .ok()
                .and_then(|h| backend::known_module(name, h));
            Some(ModuleFile {
                name: (*name).to_owned(),
                path,
                sha256,
                known,
            })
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

// SAFETY: the executor handle is a process-wide PawnIO handle usable from any thread; every
// use is serialised by the `Host` mutex that owns the bus (`&mut self` in `ModuleExec`).
unsafe impl Send for Executor {}

impl ModuleExec for Executor {
    fn execute(&mut self, name: &CStr, input: &[u64], out: &mut [u64]) -> Result<usize> {
        Executor::execute(self, name, input, out)
    }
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

// SAFETY: a mutex handle is a process-wide kernel handle usable from any thread. Ownership
// is per thread: `ModuleBus` acquires and releases it within one call or one `grouped`
// operation, both on the calling thread.
unsafe impl Send for SmbusMutex {}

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
}

impl SystemLock for SmbusMutex {
    /// Wait up to [`MUTEX_TIMEOUT_MS`]. A timeout is an error and nothing is sent.
    fn acquire(&self) -> Result<LockOutcome> {
        // SAFETY: `self.0` is a valid mutex handle owned by this struct.
        let wait = unsafe { WaitForSingleObject(self.0, MUTEX_TIMEOUT_MS) };
        if wait == WAIT_OBJECT_0 {
            Ok(LockOutcome::Acquired)
        } else if wait == WAIT_ABANDONED {
            Ok(LockOutcome::Abandoned)
        } else {
            Err(Error::device_io(
                "the SMBus is busy (another program holds Global\\Access_SMBUS.HTP.Method); nothing was sent",
            )
            .with_reason("busy"))
        }
    }

    fn release(&self) -> Result<()> {
        // SAFETY: called only by the thread that acquired the mutex (see `ModuleBus`).
        unsafe { ReleaseMutex(self.0) }
            .map_err(|e| Error::internal(format!("ReleaseMutex failed: {e}")))
    }
}

impl Drop for SmbusMutex {
    fn drop(&mut self) {
        // SAFETY: the handle was created by `CreateMutexW` and is closed exactly once.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// An SMBus host bound through a PawnIO module.
type PawnIoBus = ModuleBus<Executor, SmbusMutex>;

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

/// Open one module instance and identify its host. No bus traffic: `ioctl_identity` and
/// `ioctl_write_protection` (I801) read PCI configuration / module state only,
/// `ioctl_set_sleep_mode` changes the module's polling.
fn bind(
    lib: &Arc<Lib>,
    blob: &[u8],
    module: &KnownModule,
    piix4_port: Option<u8>,
) -> Result<(PawnIoBus, Arc<WritePolicy>, Arc<PortAudit>)> {
    let exec = Executor::open(lib, blob)?;
    let mut out = [0u64; 3];
    exec.execute(c"ioctl_identity", &[0], &mut out)?;
    let id = xfer::unpack_identity(&out);
    let write_protection = if module.layout == BlockLayout::I801 {
        let mut wp = [0u64; 1];
        exec.execute(c"ioctl_write_protection", &[0], &mut wp)
            .ok()
            .map(|_| wp[0] != 0)
    } else {
        None
    };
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
        write_protection,
    };
    let policy = Arc::new(WritePolicy::new());
    let audit = Arc::new(PortAudit::default());
    let bus = ModuleBus::new(
        exec,
        SmbusMutex::open()?,
        info,
        module.layout,
        piix4_port,
        Arc::clone(&policy),
        Arc::clone(&audit),
    );
    Ok((bus, policy, audit))
}

/// The PawnIO [`Backend`].
pub struct PawnIoBackend {
    extra_module_dirs: Vec<PathBuf>,
    piix4_aux_port: bool,
    loaded_version: Mutex<Option<u32>>,
}

impl PawnIoBackend {
    /// `piix4_aux_port`: also bind PIIX4 port 1 (`[smbus] piix4_aux_port`).
    pub fn new(extra_module_dirs: Vec<PathBuf>, piix4_aux_port: bool) -> Self {
        Self {
            extra_module_dirs,
            piix4_aux_port,
            loaded_version: Mutex::new(None),
        }
    }

    /// `pawnio_version` of the loaded `PawnIOLib.dll`, after [`Backend::hosts`].
    pub fn loaded_version(&self) -> Option<u32> {
        *self
            .loaded_version
            .lock()
            .unwrap_or_else(|e| e.into_inner())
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
        // Verify every module file before PawnIO is loaded at all.
        let mut verified = Vec::new();
        let mut refused = None;
        for m in &st.modules {
            let blob = match read_module(&m.path) {
                Ok(b) => b,
                Err(e) => {
                    tracing::warn!(bus = super::BUS, driver = "pawnio", module = %m.name, error = %e, "module not usable");
                    continue;
                }
            };
            match backend::verify_module(&m.name, &blob) {
                Ok(known) => verified.push((m.name.clone(), blob, known)),
                Err(e) => refused = Some(e),
            }
        }
        if verified.is_empty() {
            return Err(refused.unwrap_or_else(|| {
                Error::unsupported("no PawnIO SMBus module could be read")
                    .with_reason(REASON_PAWNIO_MODULES_MISSING)
            }));
        }
        let lib = Arc::new(Lib::load(&dir)?);
        let version = lib.version()?;
        *self
            .loaded_version
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(version);
        tracing::info!(bus = super::BUS, driver = "pawnio", version = format_args!("0x{version:08x}"), dir = %dir.display(), "PawnIO loaded");

        let mut hosts = Vec::new();
        for (name, blob, known) in &verified {
            let ports: Vec<Option<u8>> = if name == MODULE_PIIX4 {
                if self.piix4_aux_port {
                    vec![Some(0), Some(1)]
                } else {
                    vec![Some(0)]
                }
            } else {
                vec![None]
            };
            for port in ports {
                match bind(&lib, blob, known, port) {
                    Ok((b, policy, audit)) => {
                        let info = b.info().clone();
                        if host_allowed(info.pci_vendor, info.pci_device).is_none() {
                            tracing::info!(bus = super::BUS, driver = "pawnio", host = %info.label(), "SMBus host not on the allow-list; closed");
                            continue;
                        }
                        hosts.push(
                            Host::new(info, Box::new(b))
                                .with_policy(policy)
                                .with_port_audit(audit),
                        );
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
