// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Other programs that drive SMBus lighting controllers. While one of them runs, ENE and
//! T-Force Xtreem writes and the ENE remap are refused with `ownership_conflict`: such a
//! program can move an ENE register pointer between Orlum's pointer write and its data
//! write even when both sides honour the SMBus mutex per transaction (and older tools do not
//! honour it at all).
//!
//! The table mirrors the SMBus-relevant rows of the engine's competing-software table
//! (`orlum-engine` `diagnostics::conflicts::SOFTWARE_TABLE`; the drivers crate cannot
//! depend on the engine). Process names are as unverified as there.

use std::sync::Arc;

use orlum_core::Error;

/// Error reason: a known lighting / SMBus program is running.
pub const REASON_SMBUS_TOOL_RUNNING: &str = "smbus_tool_running";

/// Returns the display name of a running conflicting program, if any.
pub type ConflictCheck = Arc<dyn Fn() -> Option<String> + Send + Sync>;

/// A program that writes to SMBus lighting controllers.
#[derive(Debug, Clone, Copy)]
pub struct SmbusTool {
    pub name: &'static str,
    /// Image names, compared case-insensitively.
    pub processes: &'static [&'static str],
}

/// Programs that drive DRAM or motherboard lighting over the SMBus.
pub const SMBUS_TOOLS: &[SmbusTool] = &[
    SmbusTool {
        name: "ASUS Armoury Crate / Aura",
        processes: &[
            "ArmouryCrate.exe",
            "ArmouryCrate.Service.exe",
            "LightingService.exe",
        ],
    },
    SmbusTool {
        name: "SignalRGB",
        processes: &["SignalRgb.exe", "SignalRgbLauncher.exe"],
    },
    SmbusTool {
        name: "OpenRGB",
        processes: &["OpenRGB.exe"],
    },
    SmbusTool {
        name: "MSI Center / Mystic Light",
        processes: &[
            "MSI Center.exe",
            "MSI.CentralServer.exe",
            "LEDKeeper2.exe",
            "MysticLight.exe",
        ],
    },
    SmbusTool {
        name: "Corsair iCUE",
        processes: &["iCUE.exe", "Corsair.Service.exe"],
    },
];

/// The first tool in [`SMBUS_TOOLS`] with a process among `running` (lowercased names).
pub fn find_tool<'a>(
    running: impl IntoIterator<Item = &'a str> + Clone,
) -> Option<&'static SmbusTool> {
    SMBUS_TOOLS.iter().find(|t| {
        t.processes.iter().any(|p| {
            running
                .clone()
                .into_iter()
                .any(|r| r.eq_ignore_ascii_case(p))
        })
    })
}

/// The `ownership_conflict` error for a running program.
pub fn conflict_error(name: &str) -> Error {
    Error::ownership_conflict(format!(
        "{name} is running and also drives SMBus lighting controllers; Orlum sent nothing"
    ))
    .with_reason(REASON_SMBUS_TOOL_RUNNING)
    .with_hint(format!(
        "Quit {name} (and stop its background service) before Orlum writes to DRAM or motherboard lighting: two programs moving the same ENE register pointer can write a colour byte into the wrong register."
    ))
}

/// The running conflicting program, if any. The process list is read at most every
/// [`CACHE_TTL`] (a Toolhelp snapshot); on other systems nothing is checked.
pub fn running_tool() -> Option<String> {
    #[cfg(windows)]
    {
        win::running_tool()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// How long a process snapshot is reused.
pub const CACHE_TTL: std::time::Duration = std::time::Duration::from_secs(5);

#[cfg(windows)]
mod win {
    use std::sync::Mutex;
    use std::time::Instant;

    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };

    use super::{CACHE_TTL, find_tool};

    static CACHE: Mutex<Option<(Instant, Option<String>)>> = Mutex::new(None);

    pub(super) fn running_tool() -> Option<String> {
        let mut cache = CACHE
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some((at, found)) = cache.as_ref()
            && at.elapsed() < CACHE_TTL
        {
            return found.clone();
        }
        let found = match process_names() {
            Ok(names) => find_tool(names.iter().map(String::as_str)).map(|t| t.name.to_owned()),
            Err(e) => {
                tracing::debug!(bus = super::super::BUS, error = %e, "process snapshot failed; no conflict check");
                None
            }
        };
        *cache = Some((Instant::now(), found.clone()));
        found
    }

    struct Snapshot(HANDLE);

    impl Drop for Snapshot {
        fn drop(&mut self) {
            // SAFETY: the handle was returned by CreateToolhelp32Snapshot and is closed once.
            let _ = unsafe { CloseHandle(self.0) };
        }
    }

    /// Image names of every running process.
    fn process_names() -> Result<Vec<String>, String> {
        // SAFETY: plain snapshot call; the returned handle is owned by `Snapshot`.
        let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }
            .map_err(|e| format!("process snapshot failed: {e}"))?;
        let snap = Snapshot(snap);
        let mut names = Vec::new();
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
            names.push(String::from_utf16_lossy(&entry.szExeFile[..len]));
            // SAFETY: as above.
            ok = unsafe { Process32NextW(snap.0, &raw mut entry) }.is_ok();
        }
        Ok(names)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tools_are_found_case_insensitively() {
        let running = ["explorer.exe", "openrgb.exe"];
        assert_eq!(find_tool(running.iter().copied()).unwrap().name, "OpenRGB");
        assert!(find_tool(std::iter::once(&"explorer.exe").copied()).is_none());
        let e = conflict_error("OpenRGB");
        assert_eq!(e.code(), orlum_core::ErrorCode::OwnershipConflict);
        assert_eq!(e.reason(), Some(REASON_SMBUS_TOOL_RUNNING));
        assert!(e.hint().unwrap().contains("Quit OpenRGB"));
    }
}
