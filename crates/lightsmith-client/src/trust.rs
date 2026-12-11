// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! Client-side verification of the pipe server's identity (design D14).
//!
//! The server must run as the client's own user or as LocalSystem. A standard user cannot open
//! a SYSTEM process's token, so in that case the server pid must equal the pid of the running
//! `Lightsmith` service whose configured account is LocalSystem.

use std::os::windows::io::RawHandle;

use lightsmith_core::{Error, Result};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows::Win32::Security::{
    EqualSid, GetTokenInformation, IsWellKnownSid, PSID, TOKEN_QUERY, TOKEN_USER, TokenUser,
    WinLocalSystemSid,
};
use windows::Win32::System::Pipes::GetNamedPipeServerProcessId;
use windows::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::core::PWSTR;

use crate::scm::{self, ServiceState};

/// Verify the process serving `pipe` is trusted. Fails with `permission_denied` and reason
/// `untrusted_server` otherwise, including when the check cannot be completed.
pub fn verify_pipe_server(pipe: RawHandle, instance: Option<&str>) -> Result<()> {
    let pid = server_pid(pipe)?;

    match process_user(pid) {
        Some(server) => {
            if server.is_local_system() {
                return Ok(());
            }
            let me = current_user().map_err(|e| {
                untrusted(format!(
                    "cannot read the current user's token to verify the daemon: {e}"
                ))
            })?;
            if server.equals(&me) {
                return Ok(());
            }
            let account = server
                .sid_string()
                .unwrap_or_else(|| "an unknown account".into());
            Err(untrusted(format!(
                "the process serving the Lightsmith pipe (pid {pid}) runs as {account}, which is neither LocalSystem nor the current user"
            ))
            .with_hint(format!(
                "another program is impersonating the Lightsmith daemon as {account}; stop it and start the service with `lightsmithd start` from an elevated prompt"
            )))
        }
        None => {
            // Token unreadable: accept only the SCM's Lightsmith service running as LocalSystem.
            if instance.is_some() {
                return Err(untrusted(format!(
                    "cannot verify the account of the test-instance daemon (pid {pid})"
                )));
            }
            match scm::query_service() {
                ServiceState::Running { pid: service_pid } if service_pid == pid => {
                    match scm::service_account() {
                        Some(account) if scm::is_local_system_account(&account) => Ok(()),
                        Some(account) => Err(untrusted(format!(
                            "the Lightsmith service runs as {account}, not LocalSystem"
                        ))),
                        None => Err(untrusted(
                            "cannot read the Lightsmith service configuration to verify its account",
                        )),
                    }
                }
                _ => Err(untrusted(format!(
                    "the process serving the Lightsmith pipe (pid {pid}) is not the Lightsmith service and its account cannot be verified"
                ))),
            }
        }
    }
}

fn untrusted(message: impl Into<String>) -> Error {
    Error::permission_denied(message).with_reason("untrusted_server")
}

fn server_pid(pipe: RawHandle) -> Result<u32> {
    let mut pid = 0u32;
    // SAFETY: `pipe` is a pipe handle owned by the caller and valid for the call; `pid` is a
    // valid out pointer.
    unsafe { GetNamedPipeServerProcessId(HANDLE(pipe), &mut pid) }
        .map_err(|e| untrusted(format!("cannot identify the pipe server process: {e}")))?;
    Ok(pid)
}

/// Closes a Win32 handle on drop.
struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: the handle was opened by this module and is closed exactly once.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// A copy of a `TOKEN_USER` structure (with its trailing SID).
struct TokenUserBuf {
    // u64 storage keeps the buffer pointer-aligned for TOKEN_USER.
    buf: Vec<u64>,
}

impl TokenUserBuf {
    fn sid(&self) -> PSID {
        // SAFETY: `buf` holds a TOKEN_USER written by GetTokenInformation and is suitably
        // aligned; its `User.Sid` points inside `buf`.
        unsafe { (*(self.buf.as_ptr() as *const TOKEN_USER)).User.Sid }
    }

    fn is_local_system(&self) -> bool {
        // SAFETY: `sid()` is a valid SID kept alive by `self`.
        unsafe { IsWellKnownSid(self.sid(), WinLocalSystemSid) }.as_bool()
    }

    fn equals(&self, other: &TokenUserBuf) -> bool {
        // SAFETY: both SIDs are valid and kept alive by their buffers.
        unsafe { EqualSid(self.sid(), other.sid()) }.is_ok()
    }

    fn sid_string(&self) -> Option<String> {
        let mut out = PWSTR::null();
        // SAFETY: `sid()` is valid; `out` receives a LocalAlloc'd string freed below.
        unsafe {
            ConvertSidToStringSidW(self.sid(), &mut out).ok()?;
            let s = out.to_string().ok();
            LocalFree(Some(HLOCAL(out.0.cast())));
            s
        }
    }
}

fn token_user(token: &Handle) -> windows::core::Result<TokenUserBuf> {
    let mut len = 0u32;
    // SAFETY: size query with no buffer; `len` is a valid out pointer. The call fails with
    // ERROR_INSUFFICIENT_BUFFER, which is expected.
    let _ = unsafe { GetTokenInformation(token.0, TokenUser, None, 0, &mut len) };
    let mut buf = vec![0u64; (len as usize).div_ceil(8).max(1)];
    // SAFETY: `buf` has at least `len` writable bytes.
    unsafe {
        GetTokenInformation(
            token.0,
            TokenUser,
            Some(buf.as_mut_ptr().cast()),
            (buf.len() * 8) as u32,
            &mut len,
        )?;
    }
    Ok(TokenUserBuf { buf })
}

/// Token user of `pid`, or `None` when the process or its token cannot be opened.
fn process_user(pid: u32) -> Option<TokenUserBuf> {
    // SAFETY: plain FFI call; the returned handle is owned by `Handle`.
    let process =
        Handle(unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?);
    let mut token = HANDLE::default();
    // SAFETY: `process.0` is a valid process handle; `token` is a valid out pointer.
    unsafe { OpenProcessToken(process.0, TOKEN_QUERY, &mut token) }.ok()?;
    let token = Handle(token);
    token_user(&token).ok()
}

fn current_user() -> windows::core::Result<TokenUserBuf> {
    let mut token = HANDLE::default();
    // SAFETY: the pseudo handle from GetCurrentProcess needs no closing; `token` is a valid
    // out pointer.
    unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }?;
    let token = Handle(token);
    token_user(&token)
}
