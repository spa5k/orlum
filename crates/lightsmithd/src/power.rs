// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! Run-mode power notifications: suspend/resume (`PowerRegisterSuspendResumeNotification`) and
//! console display state (`PowerSettingRegisterNotification`), both with
//! `DEVICE_NOTIFY_CALLBACK`, feeding the host-event channel.

use std::ffi::c_void;
use std::sync::atomic::{AtomicU32, Ordering};

use windows::Win32::Foundation::{ERROR_SUCCESS, HANDLE};
use windows::Win32::System::Power::{
    DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS, HPOWERNOTIFY, POWERBROADCAST_SETTING,
    PowerRegisterSuspendResumeNotification, PowerSettingRegisterNotification,
    PowerSettingUnregisterNotification, PowerUnregisterSuspendResumeNotification,
};
use windows::Win32::System::SystemServices::GUID_CONSOLE_DISPLAY_STATE;
use windows::Win32::UI::WindowsAndMessaging::{
    DEVICE_NOTIFY_CALLBACK, PBT_APMRESUMEAUTOMATIC, PBT_APMRESUMESUSPEND, PBT_APMSUSPEND,
    PBT_POWERSETTINGCHANGE,
};

use crate::daemon::{HostEvent, HostEventSender};

/// Display state tracker: maps a display transition to `DisplayOn` only when the display comes
/// back from off/dimmed (the registration itself reports the current state once).
pub(crate) struct DisplayTracker(AtomicU32);

/// Unknown display state (no notification seen yet).
const DISPLAY_UNKNOWN: u32 = u32::MAX;
/// `PowerMonitorOn`.
const DISPLAY_ON: u32 = 1;

impl DisplayTracker {
    pub(crate) const fn new() -> Self {
        Self(AtomicU32::new(DISPLAY_UNKNOWN))
    }

    /// Record a new state (0 off, 1 on, 2 dimmed); returns `true` on a transition to on.
    pub(crate) fn update(&self, state: u32) -> bool {
        let prev = self.0.swap(state, Ordering::SeqCst);
        state == DISPLAY_ON && prev != DISPLAY_ON && prev != DISPLAY_UNKNOWN
    }
}

struct Context {
    tx: HostEventSender,
    display: DisplayTracker,
}

/// Active registrations; unregistered on drop.
pub struct PowerNotifications {
    // Kept alive (and at a stable address) while registered.
    _ctx: Box<Context>,
    _params: Box<DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS>,
    suspend_resume: Option<HPOWERNOTIFY>,
    display: Option<HPOWERNOTIFY>,
}

// SAFETY: the boxed context and parameters are only read by the OS callback thread; the raw
// handles are opaque registration tokens used once in `Drop`.
unsafe impl Send for PowerNotifications {}

unsafe extern "system" fn callback(
    context: *const c_void,
    kind: u32,
    setting: *const c_void,
) -> u32 {
    // SAFETY: `context` is the `Context` registered below, alive until unregistration.
    let ctx = unsafe { &*(context as *const Context) };
    let event = match kind {
        PBT_APMSUSPEND => Some(HostEvent::Suspend),
        PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND => Some(HostEvent::Resume),
        PBT_POWERSETTINGCHANGE if !setting.is_null() => {
            // SAFETY: for PBT_POWERSETTINGCHANGE the OS passes a POWERBROADCAST_SETTING whose
            // `Data` holds `DataLength` bytes; the console display state is a DWORD.
            let state = unsafe {
                let s = &*(setting as *const POWERBROADCAST_SETTING);
                if s.PowerSetting == GUID_CONSOLE_DISPLAY_STATE && s.DataLength >= 4 {
                    Some(std::ptr::read_unaligned(s.Data.as_ptr() as *const u32))
                } else {
                    None
                }
            };
            state
                .filter(|&st| ctx.display.update(st))
                .map(|_| HostEvent::DisplayOn)
        }
        _ => None,
    };
    if let Some(ev) = event {
        let _ = ctx.tx.send(ev);
    }
    ERROR_SUCCESS.0
}

/// Register for suspend/resume and display-state callbacks. Failures are logged and the
/// daemon continues without them.
pub fn register(tx: HostEventSender) -> PowerNotifications {
    let ctx = Box::new(Context {
        tx,
        display: DisplayTracker::new(),
    });
    let params = Box::new(DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS {
        Callback: Some(callback),
        Context: (&*ctx as *const Context).cast_mut().cast(),
    });
    let recipient = HANDLE(
        (&*params as *const DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS)
            .cast_mut()
            .cast(),
    );

    let mut raw: *mut c_void = std::ptr::null_mut();
    // SAFETY: `recipient` points to boxed parameters that live as long as the registration;
    // `raw` is a valid out pointer.
    let rc = unsafe {
        PowerRegisterSuspendResumeNotification(DEVICE_NOTIFY_CALLBACK, recipient, &mut raw)
    };
    let suspend_resume = if rc == ERROR_SUCCESS {
        Some(HPOWERNOTIFY(raw as isize))
    } else {
        tracing::warn!(error = rc.0, "suspend/resume notifications unavailable");
        None
    };

    let mut raw: *mut c_void = std::ptr::null_mut();
    // SAFETY: as above; the GUID is a static.
    let rc = unsafe {
        PowerSettingRegisterNotification(
            &GUID_CONSOLE_DISPLAY_STATE,
            DEVICE_NOTIFY_CALLBACK,
            recipient,
            &mut raw,
        )
    };
    let display = if rc == ERROR_SUCCESS {
        Some(HPOWERNOTIFY(raw as isize))
    } else {
        tracing::warn!(error = rc.0, "display-state notifications unavailable");
        None
    };

    PowerNotifications {
        _ctx: ctx,
        _params: params,
        suspend_resume,
        display,
    }
}

impl Drop for PowerNotifications {
    fn drop(&mut self) {
        if let Some(h) = self.suspend_resume.take() {
            // SAFETY: `h` came from a successful registration and is unregistered once.
            let _ = unsafe { PowerUnregisterSuspendResumeNotification(h) };
        }
        if let Some(h) = self.display.take() {
            // SAFETY: as above.
            let _ = unsafe { PowerSettingUnregisterNotification(h) };
        }
    }
}
