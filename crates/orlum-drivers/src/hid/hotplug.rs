// SPDX-License-Identifier: GPL-3.0-or-later
//! HID hotplug through `CM_Register_Notification` plus a debouncer thread (design D3).
//!
//! The CfgMgr32 callback runs on a system thread-pool thread and only sends a unit
//! message. The debouncer waits until `debounce` passes with no new event and then calls
//! the engine's notifier once.

use std::ffi::c_void;
use std::sync::Arc;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread::JoinHandle;
use std::time::Duration;

use orlum_core::{Error, Result};
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    CM_NOTIFY_ACTION, CM_NOTIFY_ACTION_DEVICEINTERFACEARRIVAL,
    CM_NOTIFY_ACTION_DEVICEINTERFACEREMOVAL, CM_NOTIFY_EVENT_DATA, CM_NOTIFY_FILTER,
    CM_NOTIFY_FILTER_TYPE_DEVICEINTERFACE, CM_Register_Notification, CM_Unregister_Notification,
    CR_SUCCESS, HCMNOTIFICATION,
};
use windows::core::GUID;

/// `GUID_DEVINTERFACE_HID`.
const GUID_DEVINTERFACE_HID: GUID = GUID::from_u128(0x4d1e55b2_f16f_11cf_88cb_001111000030);

/// Live hotplug subscription; unregisters and stops the debouncer on drop.
pub(crate) struct Hotplug {
    /// `HCMNOTIFICATION` handle value.
    handle: usize,
    /// Leaked `Box<Sender<()>>` handed to the callback as its context.
    context: usize,
    debouncer: Option<JoinHandle<()>>,
}

unsafe extern "system" fn on_event(
    _notify: HCMNOTIFICATION,
    context: *const c_void,
    action: CM_NOTIFY_ACTION,
    _data: *const CM_NOTIFY_EVENT_DATA,
    _size: u32,
) -> u32 {
    if (action == CM_NOTIFY_ACTION_DEVICEINTERFACEARRIVAL
        || action == CM_NOTIFY_ACTION_DEVICEINTERFACEREMOVAL)
        && !context.is_null()
    {
        // SAFETY: `context` is the `Box<Sender<()>>` leaked in `Hotplug::start`; it stays
        // alive until `CM_Unregister_Notification` has returned, which waits for running
        // callbacks.
        let tx = unsafe { &*context.cast::<Sender<()>>() };
        let _ = tx.send(());
    }
    0 // ERROR_SUCCESS
}

impl Hotplug {
    pub(crate) fn start(debounce: Duration, notify: Arc<dyn Fn() + Send + Sync>) -> Result<Self> {
        let (tx, rx) = mpsc::channel::<()>();
        let debouncer = std::thread::Builder::new()
            .name("hid-hotplug".into())
            .spawn(move || {
                while rx.recv().is_ok() {
                    loop {
                        match rx.recv_timeout(debounce) {
                            Ok(()) => continue,
                            Err(RecvTimeoutError::Timeout) => break,
                            Err(RecvTimeoutError::Disconnected) => return,
                        }
                    }
                    tracing::debug!(bus = "hid", "HID interfaces changed; requesting rescan");
                    notify();
                }
            })
            .map_err(|e| Error::internal("failed to spawn HID hotplug thread").with_source(e))?;

        let context = Box::into_raw(Box::new(tx));
        let mut filter = CM_NOTIFY_FILTER {
            cbSize: size_of::<CM_NOTIFY_FILTER>() as u32,
            FilterType: CM_NOTIFY_FILTER_TYPE_DEVICEINTERFACE,
            ..Default::default()
        };
        filter.u.DeviceInterface.ClassGuid = GUID_DEVINTERFACE_HID;
        let mut handle = HCMNOTIFICATION::default();
        // SAFETY: `filter` and `handle` are valid for the call; `context` points to a live
        // heap `Sender` that outlives the registration (freed only after unregistering);
        // `on_event` matches `PCM_NOTIFY_CALLBACK`.
        let ret = unsafe {
            CM_Register_Notification(
                &raw const filter,
                Some(context.cast_const().cast()),
                Some(on_event),
                &raw mut handle,
            )
        };
        if ret != CR_SUCCESS {
            // SAFETY: registration failed, so no callback can hold `context`; reclaim it.
            drop(unsafe { Box::from_raw(context) });
            let _ = debouncer.join();
            return Err(Error::internal(format!(
                "CM_Register_Notification failed (CONFIGRET {})",
                ret.0
            ))
            .with_hint(
                "HID hotplug is unavailable; request a device rescan after plugging devices in",
            ));
        }
        Ok(Self {
            handle: handle.0 as usize,
            context: context as usize,
            debouncer: Some(debouncer),
        })
    }
}

impl Drop for Hotplug {
    fn drop(&mut self) {
        // SAFETY: `handle` came from a successful `CM_Register_Notification` and is
        // unregistered exactly once; this waits for in-flight callbacks.
        unsafe {
            let _ = CM_Unregister_Notification(HCMNOTIFICATION(self.handle as *mut c_void));
        }
        // SAFETY: no callback can run any more, and `context` is the pointer leaked by
        // `Box::into_raw` in `start`, reclaimed exactly once here.
        drop(unsafe { Box::from_raw(self.context as *mut Sender<()>) });
        if let Some(t) = self.debouncer.take()
            && t.thread().id() != std::thread::current().id()
        {
            let _ = t.join();
        }
    }
}
