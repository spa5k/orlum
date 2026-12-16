// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Conflict detection (design D9/D10): competing vendor RGB software and Windows Dynamic
//! Lighting. Strictly read-only. The OS parts are Windows-only; other OSes get an empty
//! report with Dynamic Lighting state `unavailable`.

use std::collections::BTreeSet;
use std::fmt;
#[cfg(windows)]
use std::sync::Weak;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use orlum_core::{DeviceId, DeviceStatus};
use orlum_proto::types::{
    ConflictEntry, ConflictsResult, DynamicLightingConflict, SoftwareConflict,
};
use time::OffsetDateTime;

use crate::engine::{Engine, HostMode, rfc3339};
use crate::events::lock;

/// How long a `diagnostics.conflicts` report is reused.
pub const CACHE_TTL: Duration = Duration::from_secs(5);

/// Command that turns Dynamic Lighting off for the current user.
pub const FIX_DYNAMIC_LIGHTING: &str = "orlum fix dynamic-lighting --yes";

/// Registry key (under the user's hive) holding the Dynamic Lighting switches (D9,
/// unverified by a spike).
pub const LIGHTING_KEY: &str = r"Software\Microsoft\Lighting";
/// Global "Use Dynamic Lighting on my devices" DWORD.
pub const LIGHTING_ENABLED_VALUE: &str = "AmbientLightingEnabled";
/// First Windows build with Dynamic Lighting.
pub const DYNAMIC_LIGHTING_MIN_BUILD: u32 = 22621;

/// Driver name of LampArray devices (the ones Dynamic Lighting can also control).
const LAMPARRAY_DRIVER: &str = "lamparray";

/// One row of the competing-software table (D10). Data, not code.
#[derive(Debug, Clone, Copy)]
pub struct SoftwareEntry {
    pub id: &'static str,
    pub name: &'static str,
    /// Short name used in "quit <short>" hints.
    pub short: &'static str,
    pub processes: &'static [&'static str],
    pub services: &'static [&'static str],
    /// USB vendor ids the software drives; empty = every device.
    pub vids: &'static [u16],
}

/// Competing RGB software (D10; entries unverified, task 6.4).
pub const SOFTWARE_TABLE: &[SoftwareEntry] = &[
    SoftwareEntry {
        id: "icue",
        name: "Corsair iCUE",
        short: "iCUE",
        processes: &["iCUE.exe", "Corsair.Service.exe"],
        services: &["CorsairService", "CorsairLLAService"],
        vids: &[0x1b1c],
    },
    SoftwareEntry {
        id: "armoury_crate",
        name: "ASUS Armoury Crate",
        short: "Armoury Crate",
        processes: &[
            "ArmouryCrate.exe",
            "ArmouryCrate.Service.exe",
            "LightingService.exe",
        ],
        services: &["LightingService", "ArmouryCrateService"],
        vids: &[0x0b05],
    },
    SoftwareEntry {
        id: "signalrgb",
        name: "SignalRGB",
        short: "SignalRGB",
        processes: &["SignalRgb.exe", "SignalRgbLauncher.exe"],
        services: &[],
        vids: &[],
    },
    SoftwareEntry {
        id: "openrgb",
        name: "OpenRGB",
        short: "OpenRGB",
        processes: &["OpenRGB.exe"],
        services: &[],
        vids: &[],
    },
    SoftwareEntry {
        id: "msi_center",
        name: "MSI Center / Mystic Light",
        short: "MSI Center",
        processes: &[
            "MSI Center.exe",
            "MSI.CentralServer.exe",
            "LEDKeeper2.exe",
            "MysticLight.exe",
        ],
        services: &["MSI_Central_Service", "Mystic_Light_Service"],
        vids: &[0x1462, 0x0db0],
    },
    SoftwareEntry {
        id: "ghub",
        name: "Logitech G HUB",
        short: "G HUB",
        processes: &["lghub.exe", "lghub_agent.exe", "lghub_system_tray.exe"],
        services: &["LGHUBUpdaterService"],
        vids: &[0x046d],
    },
    SoftwareEntry {
        id: "synapse",
        name: "Razer Synapse",
        short: "Razer Synapse",
        processes: &[
            "RazerAppEngine.exe",
            "Razer Synapse 3.exe",
            "Razer Synapse Service.exe",
        ],
        services: &["Razer Synapse Service", "RzActionSvc"],
        vids: &[0x1532],
    },
    SoftwareEntry {
        id: "nzxt_cam",
        name: "NZXT CAM",
        short: "NZXT CAM",
        processes: &["NZXT CAM.exe"],
        services: &["NZXT CAM Service"],
        vids: &[0x1e71],
    },
    SoftwareEntry {
        id: "lconnect",
        name: "Lian Li L-Connect",
        short: "L-Connect",
        processes: &["L-Connect 3.exe", "L-Connect.exe"],
        services: &["L-Connect Service"],
        vids: &[0x0cf2],
    },
];

impl SoftwareEntry {
    /// Whether this software may drive a device with this id.
    pub fn affects(&self, id: &DeviceId) -> bool {
        self.vids.is_empty() || self.vids.contains(&id.vid())
    }

    /// Hint for a `busy` / `access_denied` device this software holds.
    pub fn holds_hint(&self) -> String {
        format!(
            "{} is running and holds this device; quit {} to let Orlum control it",
            self.name, self.short
        )
    }
}

/// Windows Dynamic Lighting state of the interactive user.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DynamicLightingState {
    Enabled,
    Disabled,
    Unknown,
    Unavailable,
}

impl DynamicLightingState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Enabled => "enabled",
            Self::Disabled => "disabled",
            Self::Unknown => "unknown",
            Self::Unavailable => "unavailable",
        }
    }
}

impl fmt::Display for DynamicLightingState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Dynamic Lighting state plus an explanatory hint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DynamicLightingReading {
    pub state: DynamicLightingState,
    /// SID whose hive was read, when a user was resolved.
    pub sid: Option<String>,
    pub hint: Option<String>,
}

/// SID of the interactive user: the active console session's user as the service, the
/// current process user otherwise. `None` when nobody is signed in at the console.
pub fn interactive_user_sid(mode: HostMode) -> Option<String> {
    #[cfg(windows)]
    {
        match mode {
            HostMode::Service => super::win::console_user_sid(),
            HostMode::Run | HostMode::Standalone => super::win::current_user_sid(),
        }
    }
    #[cfg(not(windows))]
    {
        let _ = mode;
        None
    }
}

/// Read the interactive user's Dynamic Lighting state. Never fails.
pub fn dynamic_lighting_state(mode: HostMode) -> DynamicLightingReading {
    #[cfg(windows)]
    {
        if super::win::os_build().is_some_and(|b| b < DYNAMIC_LIGHTING_MIN_BUILD) {
            return DynamicLightingReading {
                state: DynamicLightingState::Unavailable,
                sid: None,
                hint: Some("this version of Windows has no Dynamic Lighting".to_owned()),
            };
        }
        let Some(sid) = interactive_user_sid(mode) else {
            return DynamicLightingReading {
                state: DynamicLightingState::Unknown,
                sid: None,
                hint: Some("no user is signed in at the console".to_owned()),
            };
        };
        let key = format!(r"{sid}\{LIGHTING_KEY}");
        let state = match super::win::hku_dword(&key, LIGHTING_ENABLED_VALUE) {
            Ok(0) => DynamicLightingState::Disabled,
            Ok(_) => DynamicLightingState::Enabled,
            Err(code) => {
                tracing::debug!(
                    key = %format!(r"HKEY_USERS\{key}"),
                    value = LIGHTING_ENABLED_VALUE,
                    win32_error = code,
                    "Dynamic Lighting value missing or unreadable"
                );
                DynamicLightingState::Unknown
            }
        };
        let hint = match state {
            DynamicLightingState::Enabled => Some(format!(
                "Windows Dynamic Lighting may also control LampArray devices. Run `{FIX_DYNAMIC_LIGHTING}` to turn it off, or turn off \"Use Dynamic Lighting on my devices\" in Settings > Personalization > Dynamic Lighting."
            )),
            DynamicLightingState::Unknown => {
                Some("the Dynamic Lighting setting could not be read".to_owned())
            }
            _ => None,
        };
        DynamicLightingReading {
            state,
            sid: Some(sid),
            hint,
        }
    }
    #[cfg(not(windows))]
    {
        let _ = mode;
        DynamicLightingReading {
            state: DynamicLightingState::Unavailable,
            sid: None,
            hint: None,
        }
    }
}

/// Running processes and services, lowercased. `services` is `Err` when enumeration failed.
struct SystemScan {
    processes: orlum_core::Result<BTreeSet<String>>,
    services: orlum_core::Result<BTreeSet<String>>,
}

fn scan_system() -> SystemScan {
    #[cfg(windows)]
    {
        SystemScan {
            processes: super::win::process_names(),
            services: super::win::active_services(),
        }
    }
    #[cfg(not(windows))]
    {
        SystemScan {
            processes: Ok(BTreeSet::new()),
            services: Ok(BTreeSet::new()),
        }
    }
}

/// One evaluated report plus the detected table rows (for device hints).
#[derive(Clone)]
struct Cached {
    at: Instant,
    result: ConflictsResult,
    detected: Vec<&'static SoftwareEntry>,
}

/// Engine-owned conflict state: the 5 s cache and the Dynamic Lighting watcher target.
#[derive(Default)]
pub(crate) struct ConflictState {
    cache: Mutex<Option<Cached>>,
    /// Set when the watcher must re-resolve the user (session change, SID mismatch).
    retarget: Arc<AtomicBool>,
    /// SID currently watched by the watcher thread.
    watched_sid: Arc<Mutex<Option<String>>>,
    watcher_started: AtomicBool,
}

impl ConflictState {
    pub(crate) fn invalidate(&self) {
        *lock(&self.cache) = None;
    }
}

impl Engine {
    /// `diagnostics.conflicts` result (cached for [`CACHE_TTL`]).
    pub fn conflicts(&self) -> ConflictsResult {
        self.conflicts_cached().result
    }

    fn conflicts_cached(&self) -> Cached {
        let mut cache = lock(&self.conflict_state.cache);
        if let Some(c) = cache.as_ref()
            && c.at.elapsed() < CACHE_TTL
        {
            return c.clone();
        }
        let fresh = self.evaluate_conflicts();
        *cache = Some(fresh.clone());
        fresh
    }

    fn evaluate_conflicts(&self) -> Cached {
        let scan = scan_system();
        let devices: Vec<(DeviceId, &'static str)> = self
            .read_devices()
            .values()
            .map(|d| (d.id.clone(), d.driver))
            .collect();

        let mut hints = Vec::new();
        let procs = match scan.processes {
            Ok(p) => p,
            Err(e) => {
                tracing::warn!(error = %e, "conflict check: process snapshot failed");
                hints.push(format!("The process check was incomplete ({e})."));
                BTreeSet::new()
            }
        };
        let services = match scan.services {
            Ok(s) => s,
            Err(e) => {
                tracing::warn!(error = %e, "conflict check: service enumeration failed");
                hints.push(format!(
                    "The service check was incomplete ({e}); only running processes were checked."
                ));
                BTreeSet::new()
            }
        };

        let mut conflicts = Vec::new();
        let mut software = Vec::new();
        let mut detected = Vec::new();
        for entry in SOFTWARE_TABLE {
            let processes: Vec<String> = entry
                .processes
                .iter()
                .filter(|p| procs.contains(&p.to_lowercase()))
                .map(|p| (*p).to_owned())
                .collect();
            let svcs: Vec<String> = entry
                .services
                .iter()
                .filter(|s| services.contains(&s.to_lowercase()))
                .map(|s| (*s).to_owned())
                .collect();
            if processes.is_empty() && svcs.is_empty() {
                continue;
            }
            detected.push(entry);
            conflicts.push(ConflictEntry {
                kind: "vendor_software".to_owned(),
                name: entry.name.to_owned(),
                detail: format!("{} is running and may control the same devices", entry.name),
            });
            software.push(SoftwareConflict {
                id: entry.id.to_owned(),
                name: entry.name.to_owned(),
                processes,
                services: svcs,
                affected_devices: devices
                    .iter()
                    .filter(|(id, _)| entry.affects(id))
                    .map(|(id, _)| id.clone())
                    .collect(),
                hint: Some(if entry.id == "openrgb" {
                    "Quit OpenRGB or disable its control of the affected devices. As an alternative to quitting it, turn on the OpenRGB bridge (`[openrgb] enabled = true` in config.toml) to drive its devices through OpenRGB.".to_owned()
                } else {
                    format!(
                        "Quit {} or disable its control of the affected devices.",
                        entry.short
                    )
                }),
            });
        }

        let dl = dynamic_lighting_state(self.mode);
        self.check_watch_target(dl.sid.as_deref());
        let dl_affected: Vec<DeviceId> = if dl.state == DynamicLightingState::Enabled {
            devices
                .iter()
                .filter(|(_, driver)| *driver == LAMPARRAY_DRIVER)
                .map(|(id, _)| id.clone())
                .collect()
        } else {
            Vec::new()
        };
        if dl.state == DynamicLightingState::Enabled {
            conflicts.push(ConflictEntry {
                kind: "dynamic_lighting".to_owned(),
                name: "Windows Dynamic Lighting".to_owned(),
                detail:
                    "Windows Dynamic Lighting is enabled and may control the same LampArray devices"
                        .to_owned(),
            });
        }

        Cached {
            at: Instant::now(),
            result: ConflictsResult {
                conflicts,
                checked_at: Some(rfc3339(OffsetDateTime::now_utc())),
                software: Some(software),
                dynamic_lighting: Some(DynamicLightingConflict {
                    state: dl.state.as_str().to_owned(),
                    affected_devices: dl_affected,
                    hint: dl.hint,
                }),
                hint: (!hints.is_empty()).then(|| hints.join(" ")),
            },
            detected,
        }
    }

    /// Hint for a device that failed to open as `busy` / `access_denied`: the detected
    /// software whose vids include the device's VID, else all detected software. `None`
    /// for other statuses or when no software is detected.
    pub(crate) fn conflict_hint(&self, id: &DeviceId, status: DeviceStatus) -> Option<String> {
        if !matches!(status, DeviceStatus::Busy | DeviceStatus::AccessDenied) {
            return None;
        }
        if status == DeviceStatus::Busy
            && let Some(hint) = self.bridge_busy_hint(id)
        {
            return Some(hint);
        }
        let detected = self.conflicts_cached().detected;
        let matching: Vec<_> = detected
            .iter()
            .filter(|e| !e.vids.is_empty() && e.vids.contains(&id.vid()))
            .collect();
        let chosen: Vec<_> = if matching.is_empty() {
            detected.iter().collect()
        } else {
            matching
        };
        if chosen.is_empty() {
            return None;
        }
        Some(
            chosen
                .iter()
                .map(|e| e.holds_hint())
                .collect::<Vec<_>>()
                .join(". "),
        )
    }

    fn check_watch_target(&self, sid: Option<&str>) {
        let watched = lock(&self.conflict_state.watched_sid).clone();
        if watched.as_deref() != sid {
            self.conflict_state.retarget.store(true, Ordering::SeqCst);
        }
    }

    /// Start the Dynamic Lighting watcher thread and register the session listener.
    /// Called once from [`Engine::start`].
    pub(crate) fn start_conflict_watch(&self) {
        let state = &self.conflict_state;
        if state.watcher_started.swap(true, Ordering::SeqCst) {
            return;
        }
        let weak = self.me.clone();
        let retarget = Arc::clone(&state.retarget);
        self.add_session_listener(Box::new(move |session_id, reason| {
            tracing::debug!(
                session_id,
                reason,
                "session change: re-targeting Dynamic Lighting watch"
            );
            retarget.store(true, Ordering::SeqCst);
            if let Some(e) = weak.upgrade() {
                e.conflict_state.invalidate();
            }
        }));
        #[cfg(windows)]
        {
            let weak = self.me.clone();
            let retarget = Arc::clone(&state.retarget);
            let watched = Arc::clone(&state.watched_sid);
            let mode = self.mode;
            let spawn = std::thread::Builder::new()
                .name("orlum-dl-watch".to_owned())
                .spawn(move || watch_loop(&weak, mode, &retarget, &watched));
            if let Err(e) = spawn {
                tracing::warn!(error = %e, "failed to start the Dynamic Lighting watcher");
            }
        }
    }
}

/// Watch the interactive user's Lighting key; invalidate the cache on change and re-target
/// on session change. Exits when the engine is gone or shutting down.
#[cfg(windows)]
fn watch_loop(
    engine: &Weak<Engine>,
    mode: HostMode,
    retarget: &AtomicBool,
    watched: &Mutex<Option<String>>,
) {
    const SLICE_MS: u32 = 1000;
    let alive = || engine.upgrade().is_some_and(|e| !e.is_shutting_down());
    while alive() {
        retarget.store(false, Ordering::SeqCst);
        let sid = interactive_user_sid(mode);
        lock(watched).clone_from(&sid);
        let watch = sid
            .as_deref()
            .and_then(|s| super::win::Watch::open(&format!(r"{s}\{LIGHTING_KEY}")));
        match &watch {
            Some(_) => tracing::debug!(sid = ?sid, "watching Dynamic Lighting settings"),
            None => {
                tracing::debug!(sid = ?sid, "Dynamic Lighting key not watchable; re-evaluating per request");
            }
        }
        loop {
            if !alive() {
                return;
            }
            if retarget.load(Ordering::SeqCst) {
                break;
            }
            match &watch {
                Some(w) => {
                    if w.wait(SLICE_MS) {
                        tracing::debug!("Dynamic Lighting settings changed");
                        if let Some(e) = engine.upgrade() {
                            e.conflict_state.invalidate();
                        }
                    }
                }
                None => std::thread::sleep(Duration::from_millis(u64::from(SLICE_MS))),
            }
        }
        if let Some(e) = engine.upgrade() {
            e.conflict_state.invalidate();
        }
    }
}
