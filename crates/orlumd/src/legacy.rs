// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Upgrade from an install made under the product's former name. This module is the only place
//! the old name stays in code; `orlumd install` runs it.
//!
//! The old service is stopped before the new one starts (both would drive the same hardware),
//! its data is copied (never moved), and its service, shortcut, firewall rule, `PATH` entry,
//! program folder and per-user startup values are removed once the new install is in place.

use std::path::{Path, PathBuf};

use orlum_core::{Error, Result};
use orlum_drivers::sdk::host_os;
use windows_service::service::{Service, ServiceAccess};
use windows_service::service_manager::ServiceManager;

use crate::install::{
    ERROR_SERVICE_DOES_NOT_EXIST, broadcast_environment_change, os_error_of, path_remove,
    remove_dir_or_schedule, ws_error,
};
use crate::ui_install;

/// Windows service name of the old install.
pub(crate) const LEGACY_SERVICE_NAME: &str = "Lightsmith";
/// Folder name of the old install under `%ProgramFiles%`, `%ProgramData%` and `%LOCALAPPDATA%`.
pub(crate) const LEGACY_DIR_NAME: &str = "Lightsmith";
/// All-users Start Menu shortcut of the old install.
const LEGACY_SHORTCUT_NAME: &str = "Lightsmith.lnk";
/// Inbound mDNS firewall rule of the old install.
const LEGACY_FIREWALL_RULE_NAME: &str = "Lightsmith (mDNS)";
/// Per-user Run value of the old app's "start at sign-in" setting.
const LEGACY_UI_RUN_VALUE: &str = "Lightsmith";
/// Per-user Run value of the old `lightsmith-bridge` launcher.
const LEGACY_BRIDGE_RUN_VALUE: &str = "Lightsmith Bridge";
/// Per-user Run value of the new app (`AutostartService.ValueName` in the Windows app).
const UI_RUN_VALUE: &str = "Orlum";

/// What a data directory migration copies: settings, state, profiles, secrets, user-installed
/// modules and packs, and the app's settings. Logs and caches stay behind.
const DATA_ENTRIES: &[&str] = &[
    "config.toml",
    "state.toml",
    "profiles",
    "hue",
    "pawnio",
    "protocols",
    "assets",
    "ui",
];

/// The old service, if it is registered.
pub(crate) fn open_service(manager: &ServiceManager) -> Result<Option<Service>> {
    match manager.open_service(LEGACY_SERVICE_NAME, ServiceAccess::ALL_ACCESS) {
        Ok(s) => Ok(Some(s)),
        Err(e) if os_error_of(&e) == Some(ERROR_SERVICE_DOES_NOT_EXIST) => Ok(None),
        Err(e) => Err(ws_error("cannot open the old service", e)),
    }
}

/// Copy the settings of the old data directory `from` into `to`. Files already present in `to`
/// are kept, and links are not followed. `from` is left untouched. Returns whether anything was
/// copied.
pub(crate) fn copy_data(from: &Path, to: &Path) -> Result<bool> {
    if !is_real_dir(from) {
        return Ok(false);
    }
    let mut copied = false;
    for name in DATA_ENTRIES {
        copied |= copy_entry(&from.join(name), &to.join(name)).map_err(|e| {
            Error::internal(format!(
                "cannot copy {} from {} to {}",
                name,
                from.display(),
                to.display()
            ))
            .with_source(e)
        })?;
    }
    Ok(copied)
}

fn is_real_dir(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.is_dir())
}

fn copy_entry(from: &Path, to: &Path) -> std::io::Result<bool> {
    let meta = match std::fs::symlink_metadata(from) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e),
    };
    if meta.is_dir() {
        std::fs::create_dir_all(to)?;
        let mut copied = false;
        for entry in std::fs::read_dir(from)? {
            let entry = entry?;
            copied |= copy_entry(&entry.path(), &to.join(entry.file_name()))?;
        }
        Ok(copied)
    } else if meta.is_file() && !to.exists() {
        std::fs::copy(from, to)?;
        Ok(true)
    } else {
        Ok(false)
    }
}

/// Copy the old per-user data directory (`%LOCALAPPDATA%`) of the installing user, unless the
/// new one already exists. Only warns: the service does not depend on it.
pub(crate) fn migrate_user_data() {
    let Some(local) = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()) else {
        return;
    };
    let local = PathBuf::from(local);
    let to = local.join("Orlum");
    if to.exists() {
        return;
    }
    let from = local.join(LEGACY_DIR_NAME);
    match copy_data(&from, &to) {
        Ok(true) => println!(
            "Copied your settings from {} to {}.",
            from.display(),
            to.display()
        ),
        Ok(false) => {}
        Err(e) => eprintln!("warning: {}", e.message()),
    }
}

/// Remove everything the old install registered, best effort. Its data directories are kept.
/// `src_dir` is the folder the installer runs from, which is never deleted.
pub(crate) fn remove_install(service: Option<Service>, src_dir: &Path, new_install_dir: &Path) {
    if let Some(service) = service {
        match service.delete() {
            Ok(()) => println!("Removed the old {LEGACY_SERVICE_NAME} service."),
            Err(e) => eprintln!(
                "warning: cannot delete the old {LEGACY_SERVICE_NAME} service: {e}; run `sc delete {LEGACY_SERVICE_NAME}` from an elevated terminal"
            ),
        }
    }
    ui_install::remove_shortcut_named(LEGACY_SHORTCUT_NAME);
    if let Err(e) = orlum_drivers::net::firewall::remove_rule(LEGACY_FIREWALL_RULE_NAME) {
        eprintln!(
            "warning: cannot remove the old firewall rule: {}",
            e.message()
        );
    }

    let Some(old_dir) = new_install_dir.parent().map(|p| p.join(LEGACY_DIR_NAME)) else {
        return;
    };
    match path_remove(&old_dir) {
        Ok(true) => broadcast_environment_change(),
        Ok(false) => {}
        Err(e) => eprintln!("warning: {}", e.message()),
    }
    if old_dir.exists() && !src_dir.starts_with(&old_dir) {
        if remove_dir_or_schedule(&old_dir) {
            println!(
                "Some files in {} are in use and will be deleted at the next reboot.",
                old_dir.display()
            );
        } else {
            println!("Removed {}.", old_dir.display());
        }
    }

    migrate_run_values(new_install_dir);
}

/// Per-user startup values of the installing user: the app's "start at sign-in" setting moves to
/// the new app; the bridge launcher's value is removed.
fn migrate_run_values(new_install_dir: &Path) {
    let result = (|| -> Result<()> {
        if host_os::run_value_get(LEGACY_UI_RUN_VALUE)?.is_some() {
            let exe = new_install_dir
                .join(ui_install::UI_DIR)
                .join(ui_install::UI_EXE);
            if exe.is_file() && host_os::run_value_get(UI_RUN_VALUE)?.is_none() {
                host_os::run_value_set(UI_RUN_VALUE, &format!("\"{}\" --tray", exe.display()))?;
            }
            host_os::run_value_delete(LEGACY_UI_RUN_VALUE)?;
        }
        if host_os::run_value_delete(LEGACY_BRIDGE_RUN_VALUE)? {
            println!(
                "Removed the old bridge autostart; run `orlum bridge autostart enable` to turn it on again."
            );
        }
        Ok(())
    })();
    if let Err(e) = result {
        eprintln!(
            "warning: cannot update the old startup entries: {}",
            e.message()
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copy_data_copies_settings_and_keeps_the_source() {
        let root =
            std::env::temp_dir().join(format!("orlum-legacy-copy-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (from, to) = (root.join("old"), root.join("new"));
        for dir in ["profiles", "hue", "pawnio", "logs"] {
            std::fs::create_dir_all(from.join(dir)).unwrap();
        }
        for file in [
            "config.toml",
            "state.toml",
            "profiles/night.toml",
            "hue/bridge.toml",
            "logs/old.log",
        ] {
            std::fs::write(from.join(file), file).unwrap();
        }
        std::fs::create_dir_all(&to).unwrap();
        std::fs::write(to.join("state.toml"), "newer").unwrap();

        assert!(copy_data(&from, &to).unwrap());
        for file in ["config.toml", "profiles/night.toml", "hue/bridge.toml"] {
            assert_eq!(std::fs::read_to_string(to.join(file)).unwrap(), file);
            assert!(from.join(file).is_file());
        }
        assert_eq!(
            std::fs::read_to_string(to.join("state.toml")).unwrap(),
            "newer"
        );
        assert!(!to.join("logs").exists());
        assert!(!copy_data(&root.join("missing"), &to).unwrap());
        std::fs::remove_dir_all(&root).unwrap();
    }
}
