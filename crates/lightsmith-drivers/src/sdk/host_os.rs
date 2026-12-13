// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! Windows helpers of the bridge host (`lightsmith bridge run`): a kill-on-close job object
//! for the worker, the elevation probe and the per-user Run value of the autostart entry.
//! The CLI crate forbids `unsafe`, so the few Win32 calls live here.

use std::os::windows::io::AsRawHandle;

use lightsmith_core::{Error, Result};
use windows::Win32::Foundation::{CloseHandle, ERROR_FILE_NOT_FOUND, HANDLE, WIN32_ERROR};
use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
    SetInformationJobObject,
};
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::core::PCWSTR;

/// A job object that terminates every process in it when the last handle closes (the
/// supervisor exiting or crashing kills its worker).
pub struct KillOnCloseJob(HANDLE);

// SAFETY: a job handle is a kernel handle usable from any thread; it is closed once on drop.
unsafe impl Send for KillOnCloseJob {}
// SAFETY: the handle is only passed to thread-safe kernel calls.
unsafe impl Sync for KillOnCloseJob {}

impl KillOnCloseJob {
    pub fn new() -> Result<Self> {
        // SAFETY: an anonymous job with default security.
        let job = unsafe { CreateJobObjectW(None, PCWSTR::null()) }
            .map_err(|e| Error::internal(format!("cannot create a job object: {e}")))?;
        let job = Self(job);
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        // SAFETY: `info` is a valid, correctly sized structure for this information class.
        unsafe {
            SetInformationJobObject(
                job.0,
                JobObjectExtendedLimitInformation,
                (&info as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
        }
        .map_err(|e| Error::internal(format!("cannot configure the job object: {e}")))?;
        Ok(job)
    }

    /// Put a child process into the job.
    pub fn assign(&self, child: &std::process::Child) -> Result<()> {
        // SAFETY: both handles are valid for the call; `child` owns its process handle.
        unsafe { AssignProcessToJobObject(self.0, HANDLE(child.as_raw_handle())) }
            .map_err(|e| Error::internal(format!("cannot assign the worker to the job: {e}")))
    }
}

impl Drop for KillOnCloseJob {
    fn drop(&mut self) {
        // SAFETY: the handle came from CreateJobObjectW and is closed exactly once.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Whether the current process token is elevated.
pub fn is_elevated() -> bool {
    let mut token = HANDLE::default();
    // SAFETY: GetCurrentProcess returns a pseudo handle; `token` is a valid out pointer.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }.is_err() {
        return false;
    }
    let mut elevation = TOKEN_ELEVATION::default();
    let mut len = 0u32;
    // SAFETY: `elevation` is a writable TOKEN_ELEVATION of exactly the given size.
    let ok = unsafe {
        GetTokenInformation(
            token,
            TokenElevation,
            Some((&mut elevation as *mut TOKEN_ELEVATION).cast()),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut len,
        )
    }
    .is_ok();
    // SAFETY: the token handle was opened above and is closed exactly once.
    let _ = unsafe { CloseHandle(token) };
    ok && elevation.TokenIsElevated != 0
}

/// The per-user Run key.
pub const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

fn reg_error(what: &str, e: WIN32_ERROR) -> Error {
    Error::internal(format!(
        "cannot {what} HKCU\\{RUN_KEY}: {}",
        windows::core::Error::from_hresult(e.to_hresult())
    ))
}

/// Read a string value of the current user's Run key; `None` when it does not exist.
pub fn run_value_get(name: &str) -> Result<Option<String>> {
    let key = wide(RUN_KEY);
    let value = wide(name);
    let mut size = 0u32;
    // SAFETY: size query; both names are NUL-terminated and outlive the call.
    let rc = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(key.as_ptr()),
            PCWSTR(value.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            None,
            Some(&mut size),
        )
    };
    if rc == ERROR_FILE_NOT_FOUND {
        return Ok(None);
    }
    if rc.is_err() {
        return Err(reg_error("read", rc));
    }
    let mut buf = vec![0u16; (size as usize).div_ceil(2).max(1)];
    let mut bytes = (buf.len() * 2) as u32;
    // SAFETY: `buf` has room for `bytes` bytes; names as above.
    let rc = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(key.as_ptr()),
            PCWSTR(value.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
    };
    if rc == ERROR_FILE_NOT_FOUND {
        return Ok(None);
    }
    if rc.is_err() {
        return Err(reg_error("read", rc));
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Ok(Some(String::from_utf16_lossy(&buf[..len])))
}

/// Write a string value of the current user's Run key.
pub fn run_value_set(name: &str, data: &str) -> Result<()> {
    let key = wide(RUN_KEY);
    let value = wide(name);
    let data = wide(data);
    // SAFETY: all buffers are NUL-terminated and outlive the call; the size covers `data`
    // including its terminator.
    let rc = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            PCWSTR(key.as_ptr()),
            PCWSTR(value.as_ptr()),
            REG_SZ.0,
            Some(data.as_ptr().cast()),
            (data.len() * 2) as u32,
        )
    };
    if rc.is_err() {
        return Err(reg_error("write", rc));
    }
    Ok(())
}

/// Delete a value of the current user's Run key. Returns `false` when it did not exist.
pub fn run_value_delete(name: &str) -> Result<bool> {
    let key = wide(RUN_KEY);
    let value = wide(name);
    // SAFETY: both names are NUL-terminated and outlive the call.
    let rc = unsafe {
        RegDeleteKeyValueW(
            HKEY_CURRENT_USER,
            PCWSTR(key.as_ptr()),
            PCWSTR(value.as_ptr()),
        )
    };
    if rc == ERROR_FILE_NOT_FOUND {
        return Ok(false);
    }
    if rc.is_err() {
        return Err(reg_error("change", rc));
    }
    Ok(true)
}
