// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! HID hotplug on macOS by polling (add-macos-app D9): every two seconds a thread lists the
//! `IOHIDDevice` services from the IORegistry and, when the set of `(path, vid, pid)` differs
//! from the last one, calls the engine's notifier. No run loop is needed.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread::JoinHandle;
use std::time::Duration;

use orlum_core::{Error, Result};

use super::enumerate_macos::ServiceKey;

/// How often the device set is listed.
const POLL_INTERVAL: Duration = Duration::from_secs(2);

/// Whether a new listing differs from the last one.
pub(crate) fn changed(last: &BTreeSet<ServiceKey>, now: &BTreeSet<ServiceKey>) -> bool {
    last != now
}

fn snapshot() -> Option<BTreeSet<ServiceKey>> {
    match super::iokit::list_hid_services() {
        Ok(list) => Some(list.into_iter().collect()),
        Err(error) => {
            tracing::debug!(bus = "hid", %error, "HID hotplug poll failed");
            None
        }
    }
}

/// Live polling watcher; stops and joins its thread on drop.
pub(crate) struct Hotplug {
    stop: Option<Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl Hotplug {
    pub(crate) fn start(notify: Arc<dyn Fn() + Send + Sync>) -> Result<Self> {
        let (stop, stopped) = mpsc::channel::<()>();
        let thread = std::thread::Builder::new()
            .name("hid-hotplug".into())
            .spawn(move || {
                let mut last = snapshot().unwrap_or_default();
                loop {
                    match stopped.recv_timeout(POLL_INTERVAL) {
                        Err(RecvTimeoutError::Timeout) => {}
                        Ok(()) | Err(RecvTimeoutError::Disconnected) => return,
                    }
                    let Some(now) = snapshot() else { continue };
                    if changed(&last, &now) {
                        tracing::debug!(bus = "hid", "HID devices changed; requesting rescan");
                        last = now;
                        notify();
                    }
                }
            })
            .map_err(|e| Error::internal("failed to spawn HID hotplug thread").with_source(e))?;
        Ok(Self {
            stop: Some(stop),
            thread: Some(thread),
        })
    }
}

impl Drop for Hotplug {
    fn drop(&mut self) {
        // Closing the channel wakes the thread at once.
        self.stop.take();
        if let Some(t) = self.thread.take()
            && t.thread().id() != std::thread::current().id()
            && t.join().is_err()
        {
            tracing::warn!(bus = "hid", "the HID hotplug thread panicked");
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{Duration, Instant};

    use super::{Hotplug, changed};
    use crate::hid::enumerate_macos::ServiceKey;

    fn key(path: &str, vid: u16, pid: u16) -> ServiceKey {
        ServiceKey {
            path: path.to_owned(),
            vid,
            pid,
        }
    }

    #[test]
    fn only_a_different_set_is_a_change() {
        let a: BTreeSet<_> = [key("DevSrvsID:1", 1, 2), key("DevSrvsID:2", 1, 2)].into();
        let same: BTreeSet<_> = [key("DevSrvsID:2", 1, 2), key("DevSrvsID:1", 1, 2)].into();
        assert!(!changed(&a, &same));
        let plugged: BTreeSet<_> = [
            key("DevSrvsID:1", 1, 2),
            key("DevSrvsID:2", 1, 2),
            key("DevSrvsID:3", 3, 4),
        ]
        .into();
        assert!(changed(&a, &plugged));
        let unplugged: BTreeSet<_> = [key("DevSrvsID:1", 1, 2)].into();
        assert!(changed(&a, &unplugged));
        // A device replugged at once gets a new registry entry id.
        let replugged: BTreeSet<_> = [key("DevSrvsID:1", 1, 2), key("DevSrvsID:9", 1, 2)].into();
        assert!(changed(&a, &replugged));
    }

    #[test]
    fn the_watcher_stops_promptly_on_drop() {
        let calls = Arc::new(AtomicUsize::new(0));
        let seen = Arc::clone(&calls);
        let watcher = Hotplug::start(Arc::new(move || {
            seen.fetch_add(1, Ordering::SeqCst);
        }))
        .unwrap();
        let started = Instant::now();
        drop(watcher);
        assert!(started.elapsed() < Duration::from_secs(1));
    }
}
