// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! Machine-wide hardware ownership mutex (`Global\Lightsmith.HardwareOwner`) used exclusively
//! by `support replay` (design D8) so replay never collides with the running Lightsmith service
//! or daemon.

use std::sync::mpsc;
use std::thread::JoinHandle;

use lightsmith_core::{Error, Result};
use windows::Win32::Foundation::{
    CloseHandle, ERROR_ACCESS_DENIED, HANDLE, WAIT_ABANDONED, WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows::Win32::System::Threading::{
    CreateMutexW, OpenMutexW, ReleaseMutex, SYNCHRONIZATION_SYNCHRONIZE, WaitForSingleObject,
};
use windows::core::PCWSTR;

const MUTEX_NAME: &str = r"Global\Lightsmith.HardwareOwner";

/// Holds `Global\Lightsmith.HardwareOwner` until dropped.
#[derive(Debug)]
pub struct HardwareOwnerGuard {
    stop: Option<mpsc::Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl HardwareOwnerGuard {
    /// Acquire `Global\Lightsmith.HardwareOwner`, failing with `ownership_conflict` if the
    /// Lightsmith service or another Lightsmith process holds it.
    pub fn acquire() -> Result<Self> {
        let (result_tx, result_rx) = mpsc::channel::<Result<()>>();
        let (stop_tx, stop_rx) = mpsc::channel::<()>();
        let thread = std::thread::Builder::new()
            .name("lightsmith-support-owner".into())
            .spawn(move || {
                let handle = match try_acquire_mutex() {
                    Ok(h) => {
                        let _ = result_tx.send(Ok(()));
                        h
                    }
                    Err(e) => {
                        let _ = result_tx.send(Err(e));
                        return;
                    }
                };
                let _ = stop_rx.recv();
                // SAFETY: `handle` is owned by this thread (acquired above).
                let _ = unsafe { ReleaseMutex(handle) };
                // SAFETY: `handle` is valid and closed once.
                let _ = unsafe { CloseHandle(handle) };
            })
            .map_err(|e| Error::internal(format!("cannot spawn ownership mutex thread: {e}")))?;

        match result_rx.recv() {
            Ok(Ok(())) => Ok(Self {
                stop: Some(stop_tx),
                thread: Some(thread),
            }),
            Ok(Err(e)) => {
                let _ = thread.join();
                Err(e)
            }
            Err(_) => {
                let _ = thread.join();
                Err(Error::internal(
                    "ownership mutex thread exited unexpectedly",
                ))
            }
        }
    }
}

impl Drop for HardwareOwnerGuard {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn try_acquire_mutex() -> Result<HANDLE> {
    let wide: Vec<u16> = MUTEX_NAME.encode_utf16().chain(Some(0)).collect();
    // SAFETY: `wide` is a NUL-terminated UTF-16 string alive for the call.
    let handle = match unsafe { CreateMutexW(None, false, PCWSTR(wide.as_ptr())) } {
        Ok(h) => h,
        Err(e) if e.code() == ERROR_ACCESS_DENIED.to_hresult() => {
            // The service created the mutex with a restricted DACL; open with SYNCHRONIZE to test it.
            // SAFETY: `wide` is a NUL-terminated UTF-16 string alive for the call.
            unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, PCWSTR(wide.as_ptr())) }
                .map_err(|err| {
                    Error::internal(format!("cannot open ownership mutex {MUTEX_NAME}: {err}"))
                })?
        }
        Err(e) => {
            return Err(Error::internal(format!(
                "cannot create ownership mutex {MUTEX_NAME}: {e}"
            )));
        }
    };

    // SAFETY: `handle` is a valid mutex handle.
    let wait = unsafe { WaitForSingleObject(handle, 0) };
    if wait == WAIT_OBJECT_0 || wait == WAIT_ABANDONED {
        Ok(handle)
    } else {
        // SAFETY: `handle` is valid and not retained.
        let _ = unsafe { CloseHandle(handle) };
        if wait == WAIT_TIMEOUT {
            Err(Error::ownership_conflict(
                "another Lightsmith process (or the Lightsmith service) currently owns hardware access",
            )
            .with_hint(
                "Stop the Lightsmith service or daemon before running `support replay`, or skip replay.",
            ))
        } else {
            Err(Error::internal(format!(
                "waiting on ownership mutex failed: {}",
                windows::core::Error::from_thread()
            )))
        }
    }
}
