// SPDX-License-Identifier: GPL-3.0-or-later
//! Thread-safe recording ring and persistent fault-counter registry for virtual devices.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

use orlum_core::{DeviceId, Error, ErrorCode, ModeSettings, Result, Rgb, Rgbw};

/// Maximum number of newest events retained per virtual device.
pub const MAX_RECORDED_EVENTS: usize = 4096;

/// Pixel payload of a recorded frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecordedFrame {
    Rgb(Vec<Rgb>),
    Rgbw(Vec<Rgbw>),
}

/// One event observed on a virtual device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecordedEvent {
    Frame {
        at: Instant,
        frame: RecordedFrame,
    },
    ModeChange {
        at: Instant,
        mode_index: usize,
        mode_name: String,
        settings: ModeSettings,
    },
    Resize {
        at: Instant,
        zone: String,
        len: usize,
    },
    SaveToFlash {
        at: Instant,
    },
    /// Property values written (ids only; values are kept by the device).
    PropertyWrite {
        at: Instant,
        ids: Vec<String>,
    },
    Close {
        at: Instant,
    },
    Error {
        at: Instant,
        operation: &'static str,
        code: ErrorCode,
        message: String,
    },
}

/// Thread-safe handle to a virtual device's bounded event log.
#[derive(Debug, Clone)]
pub struct Recording {
    events: Arc<Mutex<VecDeque<RecordedEvent>>>,
}

impl Recording {
    /// Snapshot all currently retained events in chronological order.
    pub fn events(&self) -> Vec<RecordedEvent> {
        let guard = self
            .events
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.iter().cloned().collect()
    }

    /// Number of currently retained events (at most [`MAX_RECORDED_EVENTS`]).
    pub fn len(&self) -> usize {
        let guard = self
            .events
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.len()
    }

    /// Returns `true` if no events are currently recorded.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Snapshot the most recent event, if any.
    pub fn last(&self) -> Option<RecordedEvent> {
        let guard = self
            .events
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.back().cloned()
    }

    /// Remove all currently retained events from this handle.
    pub fn clear(&self) {
        let mut guard = self
            .events
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.clear();
    }
}

pub(crate) struct DeviceRecorder {
    events: Arc<Mutex<VecDeque<RecordedEvent>>>,
    write_count: Arc<Mutex<u64>>,
}

impl DeviceRecorder {
    pub(crate) fn push(&self, event: RecordedEvent) {
        let mut guard = self
            .events
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if guard.len() >= MAX_RECORDED_EVENTS {
            guard.pop_front();
        }
        guard.push_back(event);
    }

    /// Increment the persistent per-device write counter and return the 0-based index
    /// of this write attempt.
    pub(crate) fn next_write_attempt(&self) -> u64 {
        let mut guard = self
            .write_count
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let attempt = *guard;
        *guard = guard.saturating_add(1);
        attempt
    }
}

struct RegistryEntry {
    events: Arc<Mutex<VecDeque<RecordedEvent>>>,
    write_count: Arc<Mutex<u64>>,
}

static REGISTRY: OnceLock<Mutex<HashMap<DeviceId, RegistryEntry>>> = OnceLock::new();

fn registry() -> &'static Mutex<HashMap<DeviceId, RegistryEntry>> {
    REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Register or reuse the persistent recording ring and fault counter for `id`.
pub(crate) fn register_device(id: &DeviceId) -> DeviceRecorder {
    let mut map = registry()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let entry = map.entry(id.clone()).or_insert_with(|| RegistryEntry {
        events: Arc::new(Mutex::new(VecDeque::new())),
        write_count: Arc::new(Mutex::new(0)),
    });
    DeviceRecorder {
        events: Arc::clone(&entry.events),
        write_count: Arc::clone(&entry.write_count),
    }
}

/// Obtain a thread-safe recording handle for the virtual device with `id`.
///
/// Fails with [`ErrorCode::NotFound`] if no virtual device with `id` has been opened.
pub fn recording(id: &DeviceId) -> Result<Recording> {
    let map = registry()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    map.get(id)
        .map(|entry| Recording {
            events: Arc::clone(&entry.events),
        })
        .ok_or_else(|| Error::not_found(format!("no virtual device recording found for '{id}'")))
}

/// Clear all virtual device recordings and reset all per-device fault counters.
pub fn clear_recordings() {
    let mut map = registry()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    for entry in map.values() {
        let mut events = entry
            .events
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        events.clear();
        let mut count = entry
            .write_count
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *count = 0;
    }
    map.clear();
}
