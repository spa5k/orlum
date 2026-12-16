// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Who is on the other end of a pipe connection, for `bridge.attach` (add-sdk-bridges D2): the
//! client's process id and session from the pipe, the user from its (identification-level)
//! impersonation token. Nothing here trusts the request params.

use orlum_proto::bridge::BridgeCaller;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Security::{
    GetTokenInformation, LookupAccountSidW, RevertToSelf, SID_NAME_USE, TOKEN_QUERY, TOKEN_USER,
    TokenUser,
};
use windows::Win32::System::Pipes::{
    GetNamedPipeClientProcessId, GetNamedPipeClientSessionId, ImpersonateNamedPipeClient,
};
use windows::Win32::System::Threading::{GetCurrentThread, OpenThreadToken};
use windows::core::{PCWSTR, PWSTR};

/// Process id, session id and `DOMAIN\user` of the client of `pipe` (a connected server-end
/// handle on which a message has been read). Parts that cannot be read are `None`; the
/// session check then refuses the attach.
pub(crate) fn pipe_caller(pipe: HANDLE) -> BridgeCaller {
    let mut pid = 0u32;
    // SAFETY: `pipe` is a valid, connected named-pipe server handle; `pid` is a valid out pointer.
    let pid = unsafe { GetNamedPipeClientProcessId(pipe, &raw mut pid) }
        .ok()
        .map(|()| pid);
    let mut session = 0u32;
    // SAFETY: as above.
    let session = unsafe { GetNamedPipeClientSessionId(pipe, &raw mut session) }
        .ok()
        .map(|()| session);
    BridgeCaller {
        pid,
        session,
        user: client_user(pipe),
    }
}

/// Closes a token handle on drop.
struct Token(HANDLE);

impl Drop for Token {
    fn drop(&mut self) {
        // SAFETY: the handle came from OpenThreadToken and is closed exactly once.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

fn client_user(pipe: HANDLE) -> Option<String> {
    // SAFETY: `pipe` is a valid, connected named-pipe server handle for this call.
    if let Err(e) = unsafe { ImpersonateNamedPipeClient(pipe) } {
        tracing::debug!(error = %e, "cannot impersonate the bridge host");
        return None;
    }
    let mut token = HANDLE::default();
    // SAFETY: GetCurrentThread returns a pseudo handle; `token` is a valid out pointer.
    // `OpenAsSelf` checks access against the daemon's own token, not the client's.
    let opened = unsafe { OpenThreadToken(GetCurrentThread(), TOKEN_QUERY, true, &raw mut token) };
    // SAFETY: ends the impersonation started above on this thread.
    if let Err(e) = unsafe { RevertToSelf() } {
        // Continuing would run this thread as the client; stop instead.
        tracing::error!(error = %e, "RevertToSelf failed after impersonating a pipe client");
        std::process::abort();
    }
    opened.ok()?;
    let token = Token(token);

    let mut len = 0u32;
    // SAFETY: size query without a buffer; the expected failure is ignored.
    let _ = unsafe { GetTokenInformation(token.0, TokenUser, None, 0, &raw mut len) };
    let mut buf = vec![0u64; (len as usize).div_ceil(8).max(1)];
    // SAFETY: `buf` provides at least `len` writable, aligned bytes.
    unsafe {
        GetTokenInformation(
            token.0,
            TokenUser,
            Some(buf.as_mut_ptr().cast()),
            len,
            &raw mut len,
        )
    }
    .ok()?;
    // SAFETY: `buf` holds a TOKEN_USER written above; its SID points into `buf`.
    let sid = unsafe { (*buf.as_ptr().cast::<TOKEN_USER>()).User.Sid };

    let mut name = [0u16; 256];
    let mut domain = [0u16; 256];
    let mut name_len = name.len() as u32;
    let mut domain_len = domain.len() as u32;
    let mut use_ = SID_NAME_USE::default();
    // SAFETY: `sid` is valid while `buf` lives; the buffers and their lengths match.
    unsafe {
        LookupAccountSidW(
            PCWSTR::null(),
            sid,
            Some(PWSTR(name.as_mut_ptr())),
            &raw mut name_len,
            Some(PWSTR(domain.as_mut_ptr())),
            &raw mut domain_len,
            &raw mut use_,
        )
    }
    .ok()?;
    let name = String::from_utf16_lossy(&name[..name_len as usize]);
    let domain = String::from_utf16_lossy(&domain[..domain_len as usize]);
    Some(if domain.is_empty() {
        name
    } else {
        format!("{domain}\\{name}")
    })
}
