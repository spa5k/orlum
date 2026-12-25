// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! `orlumd install|uninstall|start|stop` (design D13).

use std::ffi::OsString;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use orlum_core::{Error, Result};
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, LPARAM, WPARAM};
use windows::Win32::Storage::FileSystem::{MOVEFILE_DELAY_UNTIL_REBOOT, MoveFileExW};
use windows::Win32::System::Registry::{
    HKEY, HKEY_LOCAL_MACHINE, HKEY_USERS, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_EXPAND_SZ,
    REG_VALUE_TYPE, RegCloseKey, RegDeleteKeyValueW, RegEnumKeyExW, RegOpenKeyExW,
    RegQueryValueExW, RegSetValueExW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    HWND_BROADCAST, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_SETTINGCHANGE,
};
use windows::core::{PCWSTR, PWSTR};
use windows_service::service::{
    Service, ServiceAccess, ServiceAction, ServiceActionType, ServiceErrorControl,
    ServiceFailureActions, ServiceFailureResetPeriod, ServiceInfo, ServiceStartType, ServiceState,
    ServiceType,
};
use windows_service::service_manager::{ServiceManager, ServiceManagerAccess};

use crate::hooks::{InstallHook, hooks};
use crate::legacy;
use crate::security::{
    SECRET_DIRS, apply_data_dir_acl, apply_secret_dir_acl, is_admin_owned, is_elevated,
};
use crate::ui_install;

/// Windows service name.
pub const SERVICE_NAME: &str = "Orlum";
const SERVICE_DISPLAY_NAME: &str = "Orlum";
const SERVICE_DESCRIPTION: &str = "Orlum RGB lighting controller: owns the lighting hardware and serves the orlum CLI over a local named pipe.";
const DAEMON_EXE: &str = "orlumd.exe";
const CLI_EXE: &str = "orlum.exe";
/// Window-less launcher of `orlum bridge run` (add-sdk-bridges D7); copied when present.
const BRIDGE_EXE: &str = "orlum-bridge.exe";
const WAIT: Duration = Duration::from_secs(10);
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const ENV_KEY: &str = r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment";

const ERROR_ACCESS_DENIED: i32 = 5;
pub(crate) const ERROR_SERVICE_DOES_NOT_EXIST: i32 = 1060;
const ERROR_SERVICE_CANNOT_ACCEPT_CTRL: i32 = 1061;
const ERROR_SERVICE_NOT_ACTIVE: i32 = 1062;
const ERROR_SERVICE_ALREADY_RUNNING: i32 = 1056;

// ---------------------------------------------------------------------------------------------
// Commands

/// `orlumd install [--force]`.
pub fn install(force: bool) -> Result<()> {
    require_elevated()?;

    let manager = manager(ServiceManagerAccess::CONNECT | ServiceManagerAccess::CREATE_SERVICE)?;
    let existing = open_service(&manager, ServiceAccess::ALL_ACCESS)?;
    if existing.is_some() && !force {
        return Err(
            Error::already_exists("the Orlum service is already installed").with_hint(
                "run `orlumd install --force` to upgrade in place, or `orlumd start` to start it",
            ),
        );
    }

    let exe = std::env::current_exe()
        .map_err(|e| Error::internal("cannot locate the running executable").with_source(e))?;
    let src_dir = exe
        .parent()
        .ok_or_else(|| Error::internal("the running executable has no parent folder"))?
        .to_path_buf();
    let src_cli = src_dir.join(CLI_EXE);
    if !src_cli.is_file() {
        return Err(Error::not_found(format!(
            "{CLI_EXE} not found beside {DAEMON_EXE} in {}",
            src_dir.display()
        ))
        .with_hint(format!(
            "run `orlumd install` from the unpacked release folder that contains both {DAEMON_EXE} and {CLI_EXE}"
        )));
    }

    let install_dir = install_dir()?;
    let data_dir = data_dir()?;

    // Upgrade: stop the running service before replacing its binaries.
    if let Some(service) = &existing {
        println!("Stopping the Orlum service for the upgrade...");
        stop_and_wait(service)?;
    }
    // An install under the former name must stop first: both would drive the same hardware.
    let old_service = legacy::open_service(&manager)?;
    if let Some(service) = &old_service {
        println!(
            "Stopping the old {} service; this install replaces it...",
            legacy::LEGACY_SERVICE_NAME
        );
        stop_and_wait(service)?;
    }

    // Steps 2-5 with rollback of what this run created.
    let mut rollback = Rollback::default();
    let mut ui_present = false;
    let result = (|| -> Result<()> {
        copy_binaries(&exe, &src_cli, &install_dir, &mut rollback)?;
        let ui = ui_install::install_ui(&src_dir, &install_dir, force)?;
        rollback.created_ui_dir = ui.created_ui_dir;
        rollback.created_shortcut = ui.created_shortcut;
        ui_present = ui.ui_present;
        let catalog = crate::catalog_install::install_catalog(&src_dir, &install_dir);
        rollback.created_ui_dir |= catalog.created_ui_dir;
        rollback.path_added = path_add(&install_dir)?;
        broadcast_environment_change();
        create_or_migrate_data_dir(&data_dir, &mut rollback)?;
        run_install_hooks(&mut rollback)?;
        Ok(())
    })();
    if let Err(e) = result {
        rollback.undo(&install_dir);
        for service in [&existing, &old_service].into_iter().flatten() {
            let _ = service.start::<&str>(&[]);
        }
        return Err(e);
    }

    // Step 6: register (or update) the service.
    let info = service_info(&install_dir);
    let service = match existing {
        Some(service) => {
            service
                .change_config(&info)
                .map_err(|e| ws_error("cannot update the Orlum service", e))?;
            service
        }
        None => match manager.create_service(&info, ServiceAccess::ALL_ACCESS) {
            Ok(s) => s,
            Err(e) => {
                rollback.undo(&install_dir);
                if let Some(old) = &old_service {
                    let _ = old.start::<&str>(&[]);
                }
                return Err(ws_error("cannot register the Orlum service", e));
            }
        },
    };
    configure_service(&service)?;

    // The new install is in place: remove what is left of the old one.
    legacy::remove_install(old_service, &src_dir, &install_dir);
    legacy::migrate_user_data();

    // Step 7: start and wait for Running.
    start_and_wait(&service, &data_dir)?;
    println!(
        "Orlum service {} and running from {}",
        if force {
            "installed/upgraded"
        } else {
            "installed"
        },
        install_dir.display()
    );
    println!("Open a new terminal to use `orlum` from the PATH.");
    if ui_present {
        println!("Launch the Orlum app from the Start Menu (Orlum).");
    }
    Ok(())
}

/// `orlumd uninstall [--purge]`. With `keep_files` (used by the MSI, which removes the program
/// files itself) a missing service is not an error, so the other steps still run.
pub fn uninstall(purge: bool, keep_files: bool) -> Result<()> {
    require_elevated()?;

    let manager = manager(ServiceManagerAccess::CONNECT)?;
    match open_service(&manager, ServiceAccess::ALL_ACCESS)? {
        Some(service) => {
            stop_and_wait(&service)?;
            service
                .delete()
                .map_err(|e| ws_error("cannot delete the Orlum service", e))?;
            println!("Removed the Orlum service.");
        }
        None if keep_files => println!("The Orlum service is not registered."),
        None => return Err(not_installed()),
    }

    for hook in hooks().iter().rev() {
        if let Err(e) = (hook.uninstall)() {
            eprintln!(
                "warning: uninstall step {:?} failed: {}",
                hook.name,
                e.message()
            );
        }
    }

    ui_install::remove_shortcut();
    remove_run_values();

    let install_dir = install_dir()?;
    match path_remove(&install_dir) {
        Ok(_) => broadcast_environment_change(),
        Err(e) => eprintln!("warning: {}", e.message()),
    }

    if keep_files {
        println!("Kept the program files in {}.", install_dir.display());
    } else if remove_dir_or_schedule(&install_dir) {
        println!(
            "Some files in {} are in use and will be deleted at the next reboot.",
            install_dir.display()
        );
    } else {
        println!("Removed {}.", install_dir.display());
    }

    let data_dir = data_dir()?;
    if purge {
        match std::fs::remove_dir_all(&data_dir) {
            Ok(()) => println!("Deleted the data directory {}.", data_dir.display()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => {
                return Err(Error::internal(format!(
                    "cannot delete the data directory {}: {e}",
                    data_dir.display()
                )));
            }
        }
    } else {
        println!(
            "Kept the data directory {} (use --purge to delete it).",
            data_dir.display()
        );
    }
    Ok(())
}

/// `orlumd start`.
pub fn start() -> Result<()> {
    require_elevated()?;
    let manager = manager(ServiceManagerAccess::CONNECT)?;
    let service = open_service(&manager, ServiceAccess::START | ServiceAccess::QUERY_STATUS)?
        .ok_or_else(not_installed)?;
    if current_state(&service)? == ServiceState::Running {
        println!("The Orlum service is already running.");
        return Ok(());
    }
    start_and_wait(&service, &data_dir()?)?;
    println!("The Orlum service is running.");
    Ok(())
}

/// `orlumd stop`.
pub fn stop() -> Result<()> {
    require_elevated()?;
    let manager = manager(ServiceManagerAccess::CONNECT)?;
    let service = open_service(&manager, ServiceAccess::STOP | ServiceAccess::QUERY_STATUS)?
        .ok_or_else(not_installed)?;
    if current_state(&service)? == ServiceState::Stopped {
        println!("The Orlum service is already stopped.");
        return Ok(());
    }
    stop_and_wait(&service)?;
    println!("The Orlum service is stopped.");
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// Elevation, errors

fn require_elevated() -> Result<()> {
    if is_elevated() {
        Ok(())
    } else {
        Err(
            Error::permission_denied("this command needs administrator rights")
                .with_reason(orlum_core::reason::NOT_ELEVATED)
                .with_hint("rerun it from an elevated (Administrator) terminal"),
        )
    }
}

fn not_installed() -> Error {
    Error::not_found("the Orlum service is not installed")
        .with_hint("install it with `orlumd install` from an elevated terminal")
}

pub(crate) fn ws_error(context: &str, e: windows_service::Error) -> Error {
    match &e {
        windows_service::Error::Winapi(io) if io.raw_os_error() == Some(ERROR_ACCESS_DENIED) => {
            Error::permission_denied(format!("{context}: {e}"))
        }
        _ => Error::internal(format!("{context}: {e}")),
    }
}

pub(crate) fn os_error_of(e: &windows_service::Error) -> Option<i32> {
    match e {
        windows_service::Error::Winapi(io) => io.raw_os_error(),
        _ => None,
    }
}

// ---------------------------------------------------------------------------------------------
// Paths

fn env_dir(var: &str) -> Result<PathBuf> {
    match std::env::var_os(var) {
        Some(v) if !v.is_empty() => Ok(PathBuf::from(v)),
        _ => Err(Error::internal(format!(
            "environment variable {var} is not set"
        ))),
    }
}

/// `%ProgramFiles%\Orlum`.
pub fn install_dir() -> Result<PathBuf> {
    Ok(env_dir("ProgramFiles")?.join("Orlum"))
}

/// `%ProgramData%\Orlum` (the service data directory; `ORLUM_HOME` does not apply to
/// the installed service).
pub fn data_dir() -> Result<PathBuf> {
    Ok(env_dir("ProgramData")?.join("Orlum"))
}

// ---------------------------------------------------------------------------------------------
// SCM

fn manager(access: ServiceManagerAccess) -> Result<ServiceManager> {
    ServiceManager::local_computer(None::<&str>, access)
        .map_err(|e| ws_error("cannot connect to the Service Control Manager", e))
}

fn open_service(manager: &ServiceManager, access: ServiceAccess) -> Result<Option<Service>> {
    match manager.open_service(SERVICE_NAME, access) {
        Ok(s) => Ok(Some(s)),
        Err(e) if os_error_of(&e) == Some(ERROR_SERVICE_DOES_NOT_EXIST) => Ok(None),
        Err(e) => Err(ws_error("cannot open the Orlum service", e)),
    }
}

fn service_info(install_dir: &Path) -> ServiceInfo {
    ServiceInfo {
        name: OsString::from(SERVICE_NAME),
        display_name: OsString::from(SERVICE_DISPLAY_NAME),
        service_type: ServiceType::OWN_PROCESS,
        start_type: ServiceStartType::AutoStart,
        error_control: ServiceErrorControl::Normal,
        executable_path: install_dir.join(DAEMON_EXE),
        launch_arguments: vec![OsString::from("service")],
        dependencies: vec![],
        account_name: None, // LocalSystem
        account_password: None,
    }
}

fn configure_service(service: &Service) -> Result<()> {
    service
        .set_description(SERVICE_DESCRIPTION)
        .map_err(|e| ws_error("cannot set the service description", e))?;
    let restart = ServiceAction {
        action_type: ServiceActionType::Restart,
        delay: Duration::from_secs(5),
    };
    service
        .update_failure_actions(ServiceFailureActions {
            reset_period: ServiceFailureResetPeriod::After(Duration::from_hours(24)),
            reboot_msg: None,
            command: None,
            actions: Some(vec![
                restart.clone(),
                restart,
                ServiceAction {
                    action_type: ServiceActionType::None,
                    delay: Duration::ZERO,
                },
            ]),
        })
        .map_err(|e| ws_error("cannot set the service failure actions", e))
}

fn current_state(service: &Service) -> Result<ServiceState> {
    service
        .query_status()
        .map(|s| s.current_state)
        .map_err(|e| ws_error("cannot query the Orlum service", e))
}

fn wait_for(service: &Service, target: ServiceState) -> Result<bool> {
    let deadline = Instant::now() + WAIT;
    loop {
        let state = current_state(service)?;
        if state == target {
            return Ok(true);
        }
        // A service that stopped again while we wait for Running failed to start.
        if target == ServiceState::Running && state == ServiceState::Stopped {
            return Ok(false);
        }
        if Instant::now() >= deadline {
            return Ok(false);
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

fn start_and_wait(service: &Service, data_dir: &Path) -> Result<()> {
    match service.start::<&str>(&[]) {
        Ok(()) => {}
        Err(e) if os_error_of(&e) == Some(ERROR_SERVICE_ALREADY_RUNNING) => {}
        Err(e) => return Err(ws_error("cannot start the Orlum service", e)),
    }
    if wait_for(service, ServiceState::Running)? {
        Ok(())
    } else {
        Err(
            Error::internal("the Orlum service did not reach Running within 10 s").with_hint(
                format!("see the service log in {}", data_dir.join("logs").display()),
            ),
        )
    }
}

fn stop_and_wait(service: &Service) -> Result<()> {
    if current_state(service)? == ServiceState::Stopped {
        return Ok(());
    }
    match service.stop() {
        Ok(_) => {}
        Err(e)
            if matches!(
                os_error_of(&e),
                Some(ERROR_SERVICE_NOT_ACTIVE | ERROR_SERVICE_CANNOT_ACCEPT_CTRL)
            ) => {}
        Err(e) => return Err(ws_error("cannot stop the Orlum service", e)),
    }
    if wait_for(service, ServiceState::Stopped)? {
        Ok(())
    } else {
        Err(Error::internal(
            "the Orlum service did not stop within 10 s",
        ))
    }
}

// ---------------------------------------------------------------------------------------------
// Files

#[derive(Default)]
struct Rollback {
    created_data_dir: Option<PathBuf>,
    created_install_dir: bool,
    created_ui_dir: bool,
    created_shortcut: Option<PathBuf>,
    copied: Vec<PathBuf>,
    path_added: bool,
    hooks_done: Vec<InstallHook>,
}

impl Rollback {
    fn undo(&mut self, install_dir: &Path) {
        for hook in self.hooks_done.drain(..).rev() {
            if let Err(e) = (hook.uninstall)() {
                eprintln!(
                    "warning: rolling back {:?} failed: {}",
                    hook.name,
                    e.message()
                );
            }
        }
        if let Some(dir) = self.created_data_dir.take() {
            let _ = std::fs::remove_dir_all(dir);
        }
        if self.path_added {
            if let Err(e) = path_remove(install_dir) {
                eprintln!("warning: {}", e.message());
            }
            broadcast_environment_change();
            self.path_added = false;
        }
        if let Some(lnk) = self.created_shortcut.take() {
            let _ = std::fs::remove_file(lnk);
        }
        if self.created_install_dir {
            let _ = std::fs::remove_dir_all(install_dir);
        } else {
            if self.created_ui_dir {
                let _ = std::fs::remove_dir_all(install_dir.join(ui_install::UI_DIR));
                self.created_ui_dir = false;
            }
            for file in self.copied.drain(..) {
                let _ = std::fs::remove_file(file);
            }
        }
    }
}

fn same_dir(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

fn copy_binaries(
    src_daemon: &Path,
    src_cli: &Path,
    install_dir: &Path,
    rollback: &mut Rollback,
) -> Result<()> {
    if !install_dir.exists() {
        std::fs::create_dir_all(install_dir).map_err(|e| {
            Error::internal(format!("cannot create {}", install_dir.display())).with_source(e)
        })?;
        rollback.created_install_dir = true;
    }
    // Running from the installed copy: the binaries are already in place.
    if src_daemon
        .parent()
        .is_some_and(|p| same_dir(p, install_dir))
    {
        return Ok(());
    }
    for (src, name) in [(src_daemon, DAEMON_EXE), (src_cli, CLI_EXE)] {
        let dst = install_dir.join(name);
        // Only files this run creates are rolled back; replaced files (upgrade) stay.
        let existed = dst.exists();
        std::fs::copy(src, &dst).map_err(|e| {
            Error::internal(format!(
                "cannot copy {} to {}",
                src.display(),
                dst.display()
            ))
            .with_source(e)
        })?;
        if !existed {
            rollback.copied.push(dst);
        }
    }
    let src_bridge = src_daemon.with_file_name(BRIDGE_EXE);
    if src_bridge.is_file() {
        let dst = install_dir.join(BRIDGE_EXE);
        let existed = dst.exists();
        std::fs::copy(&src_bridge, &dst).map_err(|e| {
            Error::internal(format!(
                "cannot copy {} to {}",
                src_bridge.display(),
                dst.display()
            ))
            .with_source(e)
        })?;
        if !existed {
            rollback.copied.push(dst);
        }
    } else {
        eprintln!(
            "warning: {BRIDGE_EXE} is not in the release folder; `orlum bridge autostart` will not be available"
        );
    }
    Ok(())
}

fn create_data_dir(data_dir: &Path) -> Result<()> {
    for sub in ["profiles", "logs"] {
        let dir = data_dir.join(sub);
        std::fs::create_dir_all(&dir).map_err(|e| {
            Error::internal(format!("cannot create {}", dir.display())).with_source(e)
        })?;
    }
    // Folders with secrets exist from the start, so they never inherit the Users-readable
    // ACL: `apply_data_dir_acl` resets every child, so they are restricted again after it
    // (also on `install --force`, which runs this for an existing data directory).
    for sub in SECRET_DIRS {
        let dir = data_dir.join(sub);
        std::fs::create_dir_all(&dir).map_err(|e| {
            Error::internal(format!("cannot create {}", dir.display())).with_source(e)
        })?;
    }
    apply_data_dir_acl(data_dir)?;
    for sub in SECRET_DIRS {
        apply_secret_dir_acl(&data_dir.join(sub))?;
    }
    Ok(())
}

/// Create the data directory. When it is new and an install under the former name left one,
/// copy its settings across; the old directory stays.
fn create_or_migrate_data_dir(data_dir: &Path, rollback: &mut Rollback) -> Result<()> {
    let fresh = !data_dir.exists();
    create_data_dir(data_dir)?;
    if !fresh {
        return Ok(());
    }
    rollback.created_data_dir = Some(data_dir.to_path_buf());
    let old = data_dir.with_file_name(legacy::LEGACY_DIR_NAME);
    if !old.is_dir() {
        return Ok(());
    }
    // `%ProgramData%` lets any user create folders: only trust one an elevated install made,
    // or a user could plant settings for the LocalSystem service.
    if !is_admin_owned(&old)? {
        eprintln!(
            "warning: {} is not owned by Administrators; its settings were not copied",
            old.display()
        );
        return Ok(());
    }
    if legacy::copy_data(&old, data_dir)? {
        // Again, so the copied files get the administrator-only access control lists.
        create_data_dir(data_dir)?;
        println!(
            "Copied the settings from {} to {}; the old folder was kept.",
            old.display(),
            data_dir.display()
        );
    }
    Ok(())
}

fn run_install_hooks(rollback: &mut Rollback) -> Result<()> {
    for hook in hooks() {
        (hook.install)().map_err(|e| {
            let hint = e.hint().map(str::to_owned);
            let err = Error::new(
                e.code(),
                format!("install step {:?} failed: {}", hook.name, e.message()),
            );
            match hint {
                Some(h) => err.with_hint(h),
                None => err,
            }
        })?;
        rollback.hooks_done.push(hook);
    }
    Ok(())
}

fn to_wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain(Some(0)).collect()
}

/// Remove `dir`; files that cannot be deleted (in use) are scheduled for deletion at reboot.
/// Returns whether anything was scheduled.
pub(crate) fn remove_dir_or_schedule(dir: &Path) -> bool {
    if !dir.exists() || std::fs::remove_dir_all(dir).is_ok() {
        return false;
    }
    let mut scheduled = false;
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if remove_dir_or_schedule(&path) {
                    scheduled = true;
                }
            } else if std::fs::remove_file(&path).is_err() {
                schedule_delete(&path);
                scheduled = true;
            }
        }
    }
    if std::fs::remove_dir(dir).is_err() {
        // Scheduled after its files, so the folder is empty when it is processed at boot.
        schedule_delete(dir);
        scheduled = true;
    }
    scheduled
}

fn schedule_delete(path: &Path) {
    let w = to_wide(path);
    // SAFETY: `w` is a NUL-terminated path; a null new name with DELAY_UNTIL_REBOOT schedules
    // deletion.
    let result = unsafe {
        MoveFileExW(
            PCWSTR(w.as_ptr()),
            PCWSTR::null(),
            MOVEFILE_DELAY_UNTIL_REBOOT,
        )
    };
    if let Err(e) = result {
        eprintln!(
            "warning: cannot schedule {} for deletion: {e}",
            path.display()
        );
    }
}

// ---------------------------------------------------------------------------------------------
// Machine PATH

/// Closes a registry key on drop.
struct RegKey(HKEY);

impl Drop for RegKey {
    fn drop(&mut self) {
        // SAFETY: the key was opened by RegOpenKeyExW and is closed exactly once.
        let _ = unsafe { RegCloseKey(self.0) };
    }
}

fn wide_str(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

fn open_env_key() -> Result<RegKey> {
    let sub = wide_str(ENV_KEY);
    let mut key = HKEY::default();
    // SAFETY: `sub` is NUL-terminated; `key` is a valid out pointer owned by `RegKey` on success.
    let status = unsafe {
        RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(sub.as_ptr()),
            None,
            KEY_QUERY_VALUE | KEY_SET_VALUE,
            &raw mut key,
        )
    };
    status
        .ok()
        .map_err(|e| Error::internal("cannot open the machine environment key").with_source(e))?;
    Ok(RegKey(key))
}

/// Raw (unexpanded) machine `Path` value and its registry type.
fn read_path(key: &RegKey) -> Result<(String, REG_VALUE_TYPE)> {
    let name = wide_str("Path");
    let mut kind = REG_VALUE_TYPE::default();
    let mut len = 0u32;
    // SAFETY: size query; `name` is NUL-terminated and the out pointers are valid.
    let status = unsafe {
        RegQueryValueExW(
            key.0,
            PCWSTR(name.as_ptr()),
            None,
            Some(&raw mut kind),
            None,
            Some(&raw mut len),
        )
    };
    if status == ERROR_FILE_NOT_FOUND {
        return Ok((String::new(), REG_EXPAND_SZ));
    }
    status
        .ok()
        .map_err(|e| Error::internal("cannot read the machine Path").with_source(e))?;
    let mut buf = vec![0u16; (len as usize).div_ceil(2) + 1];
    let mut len = (buf.len() * 2) as u32;
    // SAFETY: `buf` has `len` writable bytes.
    let status = unsafe {
        RegQueryValueExW(
            key.0,
            PCWSTR(name.as_ptr()),
            None,
            Some(&raw mut kind),
            Some(buf.as_mut_ptr().cast()),
            Some(&raw mut len),
        )
    };
    status
        .ok()
        .map_err(|e| Error::internal("cannot read the machine Path").with_source(e))?;
    let chars = (len as usize / 2).min(buf.len());
    let value = String::from_utf16_lossy(&buf[..chars]);
    Ok((value.trim_end_matches('\0').to_owned(), kind))
}

fn write_path(key: &RegKey, value: &str, kind: REG_VALUE_TYPE) -> Result<()> {
    let name = wide_str("Path");
    let data: Vec<u8> = wide_str(value)
        .into_iter()
        .flat_map(u16::to_le_bytes)
        .collect();
    // SAFETY: `name` is NUL-terminated; `data` is a NUL-terminated UTF-16 string as bytes.
    let status = unsafe { RegSetValueExW(key.0, PCWSTR(name.as_ptr()), None, kind, Some(&data)) };
    status
        .ok()
        .map_err(|e| Error::internal("cannot write the machine Path").with_source(e))
}

fn normalize_entry(entry: &str) -> String {
    entry.trim().trim_end_matches('\\').to_ascii_lowercase()
}

fn is_install_entry(entry: &str, install_dir: &Path) -> bool {
    let e = normalize_entry(entry);
    e == normalize_entry(&install_dir.to_string_lossy())
        || install_dir.file_name().is_some_and(|name| {
            e == normalize_entry(&format!(r"%ProgramFiles%\{}", name.to_string_lossy()))
        })
}

/// Append `install_dir` to the machine `Path` unless present. Returns whether it was added.
fn path_add(install_dir: &Path) -> Result<bool> {
    let key = open_env_key()?;
    let (value, kind) = read_path(&key)?;
    if value.split(';').any(|e| is_install_entry(e, install_dir)) {
        return Ok(false);
    }
    let dir = install_dir.to_string_lossy();
    let new_value = if value.is_empty() {
        dir.into_owned()
    } else if value.ends_with(';') {
        format!("{value}{dir}")
    } else {
        format!("{value};{dir}")
    };
    // Keep REG_EXPAND_SZ so existing %VAR% entries still expand.
    let kind = if kind == REG_EXPAND_SZ || value.is_empty() {
        REG_EXPAND_SZ
    } else {
        kind
    };
    write_path(&key, &new_value, kind)?;
    Ok(true)
}

/// Remove every `install_dir` entry from the machine `Path`. Returns whether it changed.
pub(crate) fn path_remove(install_dir: &Path) -> Result<bool> {
    let key = open_env_key()?;
    let (value, kind) = read_path(&key)?;
    let kept: Vec<&str> = value
        .split(';')
        .filter(|e| !is_install_entry(e, install_dir))
        .collect();
    let new_value = kept.join(";");
    if new_value == value {
        return Ok(false);
    }
    write_path(&key, &new_value, kind)?;
    Ok(true)
}

/// Remove "Start with Windows" of the app and of the SDK bridge for every signed-in user. Windows
/// skips a value whose program is gone, so one left in another account does no harm.
fn remove_run_values() {
    for index in 0.. {
        let mut name = [0_u16; 256];
        let mut len = 256;
        // SAFETY: `name` holds `len` units and both outlive the call; HKEY_USERS is always open.
        let result = unsafe {
            RegEnumKeyExW(
                HKEY_USERS,
                index,
                Some(PWSTR(name.as_mut_ptr())),
                &raw mut len,
                None,
                None,
                None,
                None,
            )
        };
        if result.is_err() {
            return; // no more users
        }
        let sid = String::from_utf16_lossy(name.get(..len as usize).unwrap_or_default());
        let key = wide_str(&format!(r"{sid}\{RUN_KEY}"));
        for value in ["Orlum", "Orlum Bridge"] {
            let value = wide_str(value);
            // SAFETY: both strings are NUL-terminated and outlive the call. A missing value is fine.
            let result = unsafe {
                RegDeleteKeyValueW(HKEY_USERS, PCWSTR(key.as_ptr()), PCWSTR(value.as_ptr()))
            };
            if result.is_ok() {
                tracing::info!(user = %sid, "removed the Start with Windows entry");
            }
        }
    }
}

pub(crate) fn broadcast_environment_change() {
    let env = wide_str("Environment");
    // SAFETY: `env` is a NUL-terminated string that outlives the (timeout-bounded) call.
    unsafe {
        SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            WPARAM(0),
            LPARAM(env.as_ptr() as isize),
            SMTO_ABORTIFHUNG,
            5000,
            None,
        );
    }
}
