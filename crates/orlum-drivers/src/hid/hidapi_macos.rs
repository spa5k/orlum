// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! The one thread that calls hidapi on macOS (add-macos-app D9).
//!
//! hidapi's IOKit backend keeps one process-wide `IOHIDManager`, scheduled on the run loop of
//! the thread that first initialised it, and its enumeration is not thread-safe. If that
//! thread ends, the next enumeration schedules devices on a freed run loop and the process
//! crashes (seen with engine workers opening devices in parallel). So every enumeration and
//! open runs here, one at a time, on a thread that lives as long as the process. Opened
//! devices are used from the caller's thread: hidapi gives each one its own read thread.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{self, Sender};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use hidapi::HidApi;
use orlum_core::{Error, Result};

type Job = Box<dyn FnOnce(&mut Option<HidApi>) + Send>;

/// How long a caller waits for one hidapi call (an enumeration or an open).
const CALL_TIMEOUT: Duration = Duration::from_secs(10);

static WORKER: Mutex<Option<Sender<Job>>> = Mutex::new(None);

fn worker() -> Result<Sender<Job>> {
    let mut slot = WORKER.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(tx) = slot.as_ref() {
        return Ok(tx.clone());
    }
    let (tx, rx) = mpsc::channel::<Job>();
    std::thread::Builder::new()
        .name("hidapi".into())
        .spawn(move || {
            let mut api: Option<HidApi> = None;
            for job in rx {
                // A panicking job must not end this thread: its run loop is hidapi's.
                if catch_unwind(AssertUnwindSafe(|| job(&mut api))).is_err() {
                    tracing::warn!(bus = "hid", "a hidapi call panicked");
                }
            }
        })
        .map_err(|e| Error::internal("failed to spawn the hidapi thread").with_source(e))?;
    *slot = Some(tx.clone());
    Ok(tx)
}

/// Run `f` with the process's hidapi context on the hidapi thread and wait for its result.
/// The context is created (never exclusive) on first use.
pub(crate) fn with_api<T, F>(f: F) -> Result<T>
where
    T: Send + 'static,
    F: FnOnce(&mut HidApi) -> Result<T> + Send + 'static,
{
    let (done, result) = mpsc::channel::<Result<T>>();
    let job: Job = Box::new(move |slot: &mut Option<HidApi>| {
        let outcome = match slot {
            Some(api) => f(api),
            None => match HidApi::new() {
                Ok(api) => {
                    // `macos-shared-device` already chose this on init; say it again so a
                    // later change of default cannot make an open exclusive.
                    api.set_open_exclusive(false);
                    f(slot.insert(api))
                }
                Err(e) => Err(Error::device_io("hidapi init failed")
                    .with_source(e)
                    .with_hint(
                        "macOS HID enumeration failed; check Console.app for IOHIDFamily errors",
                    )),
            },
        };
        // The caller may have stopped waiting; nothing to do then.
        done.send(outcome).ok();
    });
    worker()?
        .send(job)
        .map_err(|_| Error::internal("the hidapi thread has stopped"))?;
    // A call that never returns (a device that hangs in IOKit) must not hang its caller too.
    match result.recv_timeout(CALL_TIMEOUT) {
        Ok(outcome) => outcome,
        Err(mpsc::RecvTimeoutError::Timeout) => {
            tracing::warn!(bus = "hid", "a hidapi call did not return in time");
            Err(Error::device_io("the HID system did not answer in time")
                .with_reason(orlum_core::reason::BUSY)
                .with_hint("a device is not answering; unplug the device you connected last"))
        }
        Err(mpsc::RecvTimeoutError::Disconnected) => Err(Error::internal("a hidapi call panicked")),
    }
}

#[cfg(test)]
mod tests {
    use super::with_api;

    #[test]
    fn hidapi_never_opens_exclusively() {
        // Read-only: initialises hidapi (which lists devices) and opens nothing.
        assert!(!with_api(|api| Ok(api.get_open_exclusive())).unwrap());
    }

    #[test]
    fn parallel_callers_are_served_one_at_a_time() {
        let threads: Vec<_> = (0..8)
            .map(|_| {
                std::thread::spawn(|| {
                    with_api(|api| {
                        api.refresh_devices().map_err(|e| {
                            orlum_core::Error::device_io("refresh failed").with_source(e)
                        })?;
                        Ok(api.device_list().count())
                    })
                })
            })
            .collect();
        for t in threads {
            t.join().unwrap().unwrap();
        }
    }

    #[test]
    fn a_panicking_call_leaves_the_thread_serving() {
        let err = with_api::<(), _>(|_| panic!("boom")).unwrap_err();
        assert_eq!(err.code(), orlum_core::ErrorCode::Internal);
        assert!(with_api(|_| Ok(1)).is_ok());
    }
}
