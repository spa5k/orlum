// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Win32 parts of conflict detection: process/service snapshots, the interactive-user SID
//! and the Dynamic Lighting registry values (design D9/D10). Read-only.

use std::collections::BTreeSet;
use std::ffi::c_void;

use windows::Win32::Foundation::{
    CloseHandle, ERROR_MORE_DATA, ERROR_SUCCESS, HANDLE, HLOCAL, LocalFree, WAIT_OBJECT_0,
};
use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows::Win32::Security::{GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Registry::{
    HKEY, HKEY_LOCAL_MACHINE, HKEY_USERS, KEY_NOTIFY, REG_NOTIFY_CHANGE_LAST_SET,
    REG_ROUTINE_FLAGS, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegCloseKey, RegGetValueW,
    RegNotifyChangeKeyValue, RegOpenKeyExW,
};
use windows::Win32::System::RemoteDesktop::{WTSGetActiveConsoleSessionId, WTSQueryUserToken};
use windows::Win32::System::Services::{
    CloseServiceHandle, ENUM_SERVICE_STATUS_PROCESSW, EnumServicesStatusExW, OpenSCManagerW,
    SC_ENUM_PROCESS_INFO, SC_MANAGER_ENUMERATE_SERVICE, SERVICE_ACTIVE, SERVICE_WIN32,
};
use windows::Win32::System::Threading::{
    CreateEventW, GetCurrentProcess, OpenProcessToken, WaitForSingleObject,
};
use windows::core::{PCWSTR, PWSTR};

/// Closes a kernel handle on drop.
struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: the handle was returned by a successful Win32 call and is closed once.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Closes a registry key on drop.
pub(crate) struct Key(HKEY);

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: the key was opened by `RegOpenKeyExW` and is closed once.
        let _ = unsafe { RegCloseKey(self.0) };
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Lowercased image names of every running process (all sessions).
pub(crate) fn process_names() -> orlum_core::Result<BTreeSet<String>> {
    // SAFETY: plain snapshot call; the returned handle is owned by `Handle`.
    let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }
        .map_err(|e| orlum_core::Error::internal("process snapshot failed").with_source(e))?;
    let snap = Handle(snap);
    let mut names = BTreeSet::new();
    let mut entry = PROCESSENTRY32W {
        dwSize: u32::try_from(size_of::<PROCESSENTRY32W>()).unwrap_or(0),
        ..Default::default()
    };
    // SAFETY: `entry` is a valid, correctly sized PROCESSENTRY32W for the snapshot walk.
    let mut ok = unsafe { Process32FirstW(snap.0, &raw mut entry) }.is_ok();
    while ok {
        let len = entry
            .szExeFile
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(entry.szExeFile.len());
        names.insert(String::from_utf16_lossy(&entry.szExeFile[..len]).to_lowercase());
        // SAFETY: as above.
        ok = unsafe { Process32NextW(snap.0, &raw mut entry) }.is_ok();
    }
    Ok(names)
}

/// Lowercased names of every running Win32 service.
pub(crate) fn active_services() -> orlum_core::Result<BTreeSet<String>> {
    // SAFETY: opens the local SCM with enumerate access only.
    let scm =
        unsafe { OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), SC_MANAGER_ENUMERATE_SERVICE) }
            .map_err(|e| {
                orlum_core::Error::internal("cannot open the service manager").with_source(e)
            })?;
    let mut names = BTreeSet::new();
    // u64 backing keeps the entry array suitably aligned.
    let mut buf: Vec<u64> = vec![0; 8 * 1024];
    let mut resume = 0u32;
    let result = loop {
        let mut needed = 0u32;
        let mut count = 0u32;
        let bytes = buf.len() * 8;
        // SAFETY: the byte view covers exactly `buf`, which outlives the call.
        let view = unsafe { std::slice::from_raw_parts_mut(buf.as_mut_ptr().cast::<u8>(), bytes) };
        // SAFETY: valid SCM handle, buffer and out-pointers for the duration of the call.
        let r = unsafe {
            EnumServicesStatusExW(
                scm,
                SC_ENUM_PROCESS_INFO,
                SERVICE_WIN32,
                SERVICE_ACTIVE,
                Some(view),
                &raw mut needed,
                &raw mut count,
                Some(&raw mut resume),
                PCWSTR::null(),
            )
        };
        let entries = buf.as_ptr().cast::<ENUM_SERVICE_STATUS_PROCESSW>();
        for i in 0..count as usize {
            // SAFETY: the call wrote `count` entries at the start of `buf`; their string
            // pointers point into the same buffer.
            let name = unsafe { (*entries.add(i)).lpServiceName.to_string() };
            if let Ok(n) = name {
                names.insert(n.to_lowercase());
            }
        }
        match r {
            Ok(()) => break Ok(()),
            Err(e) if e.code() == ERROR_MORE_DATA.to_hresult() => {
                let want = (needed as usize).div_ceil(8);
                if want > buf.len() {
                    buf = vec![0; want];
                }
            }
            Err(e) => {
                break Err(orlum_core::Error::internal("service enumeration failed").with_source(e));
            }
        }
    };
    // SAFETY: closes the SCM handle opened above.
    let _ = unsafe { CloseServiceHandle(scm) };
    result.map(|()| names)
}

fn token_sid(token: HANDLE) -> Option<String> {
    let mut len = 0u32;
    // SAFETY: size query with no buffer.
    let _ = unsafe { GetTokenInformation(token, TokenUser, None, 0, &raw mut len) };
    if len == 0 {
        return None;
    }
    let mut buf: Vec<u64> = vec![0; (len as usize).div_ceil(8)];
    // SAFETY: `buf` holds at least `len` bytes and is aligned for TOKEN_USER.
    unsafe {
        GetTokenInformation(
            token,
            TokenUser,
            Some(buf.as_mut_ptr().cast::<c_void>()),
            len,
            &raw mut len,
        )
    }
    .ok()?;
    // SAFETY: the call filled `buf` with a TOKEN_USER whose SID points into `buf`.
    let sid = unsafe { (*buf.as_ptr().cast::<TOKEN_USER>()).User.Sid };
    let mut s = PWSTR::null();
    // SAFETY: valid SID; on success `s` is a LocalAlloc'd string freed below.
    unsafe { ConvertSidToStringSidW(sid, &raw mut s) }.ok()?;
    // SAFETY: `s` is a valid NUL-terminated string from the call above.
    let out = unsafe { s.to_string() }.ok();
    // SAFETY: frees the string allocated by ConvertSidToStringSidW.
    let _ = unsafe { LocalFree(Some(HLOCAL(s.0.cast()))) };
    out
}

/// SID of the user signed in at the active console session (service mode).
pub(crate) fn console_user_sid() -> Option<String> {
    // SAFETY: no arguments.
    let session = unsafe { WTSGetActiveConsoleSessionId() };
    if session == u32::MAX {
        return None;
    }
    let mut token = HANDLE::default();
    // SAFETY: valid out-pointer; LocalSystem holds SE_TCB_NAME. Fails when nobody is signed in.
    unsafe { WTSQueryUserToken(session, &raw mut token) }.ok()?;
    let token = Handle(token);
    token_sid(token.0)
}

/// SID of the current process token (`run` / standalone mode).
pub(crate) fn current_user_sid() -> Option<String> {
    let mut token = HANDLE::default();
    // SAFETY: pseudo-handle of the current process and a valid out-pointer.
    unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut token) }.ok()?;
    let token = Handle(token);
    token_sid(token.0)
}

/// Read a value via `RegGetValueW`; `Err(code)` when missing or unreadable.
fn reg_get(
    root: HKEY,
    subkey: &str,
    value: &str,
    flags: REG_ROUTINE_FLAGS,
    data: &mut [u8],
) -> Result<u32, u32> {
    let sub = wide(subkey);
    let val = wide(value);
    let mut size = u32::try_from(data.len()).unwrap_or(u32::MAX);
    // SAFETY: NUL-terminated strings and a data buffer of `size` bytes, valid for the call.
    let rc = unsafe {
        RegGetValueW(
            root,
            PCWSTR(sub.as_ptr()),
            PCWSTR(val.as_ptr()),
            flags,
            None,
            Some(data.as_mut_ptr().cast::<c_void>()),
            Some(&raw mut size),
        )
    };
    if rc == ERROR_SUCCESS {
        Ok(size)
    } else {
        Err(rc.0)
    }
}

/// A DWORD under `HKEY_USERS\<subkey>`.
pub(crate) fn hku_dword(subkey: &str, value: &str) -> Result<u32, u32> {
    let mut data = [0u8; 4];
    reg_get(HKEY_USERS, subkey, value, RRF_RT_REG_DWORD, &mut data)?;
    Ok(u32::from_le_bytes(data))
}

/// Windows build number (`CurrentBuildNumber`), if readable.
pub(crate) fn os_build() -> Option<u32> {
    let mut data = [0u8; 64];
    let size = reg_get(
        HKEY_LOCAL_MACHINE,
        r"SOFTWARE\Microsoft\Windows NT\CurrentVersion",
        "CurrentBuildNumber",
        RRF_RT_REG_SZ,
        &mut data,
    )
    .ok()?;
    let units: Vec<u16> = data[..(size as usize).min(data.len())]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes(*c))
        .take_while(|&c| c != 0)
        .collect();
    String::from_utf16_lossy(&units).trim().parse().ok()
}

/// A registry key armed for change notification.
pub(crate) struct Watch {
    _key: Key,
    event: Handle,
}

impl Watch {
    /// Open `HKEY_USERS\<subkey>` and arm a subtree value-change notification.
    pub(crate) fn open(subkey: &str) -> Option<Self> {
        let sub = wide(subkey);
        let mut key = HKEY::default();
        // SAFETY: NUL-terminated subkey and a valid out-pointer; notify access only.
        let rc = unsafe {
            RegOpenKeyExW(
                HKEY_USERS,
                PCWSTR(sub.as_ptr()),
                None,
                KEY_NOTIFY,
                &raw mut key,
            )
        };
        if rc != ERROR_SUCCESS {
            return None;
        }
        let key = Key(key);
        // SAFETY: anonymous auto-reset event with default security.
        let event = unsafe { CreateEventW(None, false, false, PCWSTR::null()) }.ok()?;
        let watch = Self {
            _key: key,
            event: Handle(event),
        };
        watch.arm().then_some(watch)
    }

    fn arm(&self) -> bool {
        // SAFETY: the key and event stay open for the lifetime of `self`.
        let rc = unsafe {
            RegNotifyChangeKeyValue(
                self._key.0,
                true,
                REG_NOTIFY_CHANGE_LAST_SET,
                Some(self.event.0),
                true,
            )
        };
        rc == ERROR_SUCCESS
    }

    /// Wait up to `ms`; `true` when the key changed (the watch is re-armed).
    pub(crate) fn wait(&self, ms: u32) -> bool {
        // SAFETY: valid event handle owned by `self`.
        let r = unsafe { WaitForSingleObject(self.event.0, ms) };
        if r == WAIT_OBJECT_0 {
            self.arm();
            true
        } else {
            false
        }
    }
}
