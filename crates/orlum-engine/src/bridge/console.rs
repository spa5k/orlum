// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! The interactive console session, for the service-mode attach check (design D2).

use windows::Win32::System::RemoteDesktop::{
    WTS_CURRENT_SERVER_HANDLE, WTSFreeMemory, WTSGetActiveConsoleSessionId,
    WTSQuerySessionInformationW, WTSUserName,
};
use windows::core::PWSTR;

use super::hub::ConsoleOracle;

/// The real console, through the WTS API.
pub(crate) struct WtsConsole;

impl ConsoleOracle for WtsConsole {
    fn session(&self) -> Option<u32> {
        // SAFETY: no arguments; reads shared system data.
        let id = unsafe { WTSGetActiveConsoleSessionId() };
        (id != u32::MAX).then_some(id)
    }

    fn signed_in(&self) -> bool {
        let Some(session) = self.session() else {
            return false;
        };
        let mut buf = PWSTR::null();
        let mut len = 0u32;
        // SAFETY: valid out-pointers; the buffer is freed with WTSFreeMemory below.
        let ok = unsafe {
            WTSQuerySessionInformationW(
                Some(WTS_CURRENT_SERVER_HANDLE),
                session,
                WTSUserName,
                &raw mut buf,
                &raw mut len,
            )
        }
        .is_ok();
        if !ok || buf.is_null() {
            return false;
        }
        // SAFETY: on success `buf` is a NUL-terminated wide string owned by WTS.
        let name = unsafe { buf.to_string() }.unwrap_or_default();
        // SAFETY: `buf` came from WTSQuerySessionInformationW and is freed once.
        unsafe { WTSFreeMemory(buf.0.cast()) };
        !name.is_empty()
    }
}
