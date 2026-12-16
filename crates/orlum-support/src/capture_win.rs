// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Windows helpers for `support capture check` and `support capture start`: elevation check,
//! USBPcap/Wireshark detection, and USB root hub lookup. Never installs any software.

use std::path::PathBuf;

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Security::{
    CheckTokenMembership, CreateWellKnownSid, GetTokenInformation, PSID, TOKEN_ELEVATION,
    TOKEN_QUERY, TokenElevation, WinBuiltinAdministratorsSid,
};
use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, KEY_READ, RegCloseKey, RegOpenKeyExW};
use windows::Win32::System::Services::{
    CloseServiceHandle, OpenSCManagerW, OpenServiceW, SC_MANAGER_CONNECT, SERVICE_QUERY_STATUS,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::core::{BOOL, PCWSTR, w};

use crate::enumerate_win::find_root_hub_instance_id;

/// Returns `true` if the current process token is elevated and a member of Administrators.
pub(crate) fn is_elevated() -> bool {
    let mut token = HANDLE::default();
    // SAFETY: GetCurrentProcess returns a pseudo handle; `token` is a valid out pointer.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut token) }.is_err() {
        return false;
    }

    let mut elev = TOKEN_ELEVATION::default();
    let mut ret_len = 0u32;
    let size = size_of::<TOKEN_ELEVATION>() as u32;
    // SAFETY: `token` is valid; `elev` is sized to `TOKEN_ELEVATION`.
    let ok = unsafe {
        GetTokenInformation(
            token,
            TokenElevation,
            Some((&raw mut elev).cast()),
            size,
            &raw mut ret_len,
        )
    }
    .is_ok();
    // SAFETY: `token` was opened by OpenProcessToken and is closed once.
    let _ = unsafe { CloseHandle(token) };

    if !ok || elev.TokenIsElevated == 0 {
        return false;
    }

    let mut sid_buf = [0u64; 9];
    let mut sid_size = (sid_buf.len() * 8) as u32;
    let sid = PSID(sid_buf.as_mut_ptr().cast());
    // SAFETY: `sid` points to 72 writable bytes (>= SECURITY_MAX_SID_SIZE).
    if unsafe {
        CreateWellKnownSid(
            WinBuiltinAdministratorsSid,
            None,
            Some(sid),
            &raw mut sid_size,
        )
    }
    .is_err()
    {
        return false;
    }
    let mut member = BOOL(0);
    // SAFETY: `sid` is a valid SID; `None` checks the effective process token.
    unsafe { CheckTokenMembership(None, sid, &raw mut member) }.is_ok() && member.as_bool()
}

/// Check read-only whether the `USBPcap` kernel driver service is registered on this machine.
pub(crate) fn usbpcap_service_installed() -> bool {
    // Try SCM first (read-only connect + query status).
    // SAFETY: null machine/database selects the local SCM with read-only connect access.
    if let Ok(scm) = unsafe { OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), SC_MANAGER_CONNECT) } {
        // SAFETY: `scm` is valid and the service name is a static NUL-terminated wide string.
        let svc = unsafe { OpenServiceW(scm, w!("USBPcap"), SERVICE_QUERY_STATUS) };
        let found = match svc {
            Ok(h) => {
                // SAFETY: `h` came from OpenServiceW.
                let _ = unsafe { CloseServiceHandle(h) };
                true
            }
            Err(_) => false,
        };
        // SAFETY: `scm` came from OpenSCManagerW.
        let _ = unsafe { CloseServiceHandle(scm) };
        if found {
            return true;
        }
    }

    // Fallback: read-only registry check for HKLM\SYSTEM\CurrentControlSet\Services\USBPcap.
    let mut key = windows::Win32::System::Registry::HKEY::default();
    // SAFETY: static NUL-terminated subkey, read-only access.
    let status = unsafe {
        RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            w!("SYSTEM\\CurrentControlSet\\Services\\USBPcap"),
            Some(0),
            KEY_READ,
            &raw mut key,
        )
    };
    if status.is_ok() {
        // SAFETY: `key` came from RegOpenKeyExW.
        let _ = unsafe { RegCloseKey(key) };
        true
    } else {
        false
    }
}

/// Locate an installed capture helper binary without modifying anything on disk.
pub(crate) fn find_program(exe: &str, extra_dirs: &[&str]) -> Option<String> {
    for base_env in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Some(base) = std::env::var_os(base_env) {
            for sub in extra_dirs {
                let candidate = PathBuf::from(&base).join(sub).join(exe);
                if candidate.is_file() {
                    return Some(candidate.display().to_string());
                }
            }
        }
    }
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let candidate = dir.join(exe);
            if candidate.is_file() {
                return Some(candidate.display().to_string());
            }
        }
    }
    None
}

/// Identify the USB root hub devnode instance id and best-guess USBPcap filter device path
/// (e.g. `\\.\USBPcap1`) for a device's physical instance id.
pub(crate) fn detect_root_hub(instance_id: &str) -> (Option<String>, Option<String>) {
    let hub = find_root_hub_instance_id(instance_id);
    let filter = hub.as_deref().map(usbpcap_filter_for_hub);
    (hub, filter)
}

fn usbpcap_filter_for_hub(hub_instance_id: &str) -> String {
    // Check USBPcap's Enum registry key if present to match root hub index -> USBPcap<N>.
    // Otherwise default to `\\.\USBPcap1` and let the user override with `--device`.
    let upper = hub_instance_id.to_ascii_uppercase();
    for idx in 1..=16u32 {
        let val_name = format!("{}", idx - 1);
        if let Some(enum_val) = read_usbpcap_enum_value(&val_name)
            && enum_val.to_ascii_uppercase().contains(&upper)
        {
            return format!(r"\\.\USBPcap{idx}");
        }
    }
    r"\\.\USBPcap1".to_owned()
}

fn read_usbpcap_enum_value(value_name: &str) -> Option<String> {
    use windows::Win32::System::Registry::{RRF_RT_REG_SZ, RegGetValueW};
    let name_w: Vec<u16> = value_name.encode_utf16().chain(Some(0)).collect();
    let mut buf = [0u16; 256];
    let mut size = u32::try_from(size_of_val(&buf)).unwrap_or(0);
    // SAFETY: static subkey, NUL-terminated value name, valid writable buffer.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!("SYSTEM\\CurrentControlSet\\Services\\USBPcap\\Enum"),
            PCWSTR(name_w.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&raw mut size),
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
