// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! `state.toml` autosave and startup restore (design D7, D8, D11).

use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use lightsmith_core::{Result, Source};
use lightsmith_proto::types::Warning;

use crate::hooks::{DesiredSnapshot, EffectProvider, StatePersistence};
use crate::persist::io::{atomic_write, backup_copy, backup_rename};
use crate::persist::lock;
use crate::persist::schema::{
    CURRENT_SCHEMA, SchemaError, params_to_json, parse_state_entries, parse_versioned_table,
    serialize_snapshot,
};

/// Default debounce window after the last desired-state change (design D7).
pub const DEFAULT_DEBOUNCE: Duration = Duration::from_secs(1);
/// Default maximum delay from the first unsaved change in a continuous stream (design D7).
pub const DEFAULT_MAX_DELAY: Duration = Duration::from_secs(10);

/// Warning code emitted when `state.toml` cannot be restored (corrupt, unreadable, or newer schema).
pub const WARN_STATE_RESTORE_FAILED: &str = "state_restore_failed";
/// Warning code emitted when an individual device entry in `state.toml` is skipped.
pub const WARN_STATE_ENTRY_SKIPPED: &str = "state_entry_skipped";
/// Warning code emitted when saving `state.toml` fails.
pub const WARN_STATE_SAVE_FAILED: &str = "state_save_failed";

type WarningSink = Arc<dyn Fn(Warning) + Send + Sync>;

#[derive(Default)]
struct WarningState {
    sink: Option<WarningSink>,
    buffered: Vec<Warning>,
}

#[derive(Default)]
struct WriterState {
    pending: Option<DesiredSnapshot>,
    failed_snapshot: Option<DesiredSnapshot>,
    generation: u64,
    flush_done_gen: u64,
    first_dirty_at: Option<Instant>,
    last_dirty_at: Option<Instant>,
    flush_requested: bool,
    stop: bool,
}

struct StateStoreInner {
    state_file: PathBuf,
    debounce: Duration,
    max_delay: Duration,
    writer: Mutex<WriterState>,
    cv: Condvar,
    warnings: Mutex<WarningState>,
    backup_before_write: AtomicBool,
    effect_provider: Mutex<Option<Arc<dyn EffectProvider>>>,
}

impl StateStoreInner {
    fn emit_warning(&self, code: &str, message: String, hint: Option<String>) {
        tracing::warn!(code, "{message}");
        let warning = Warning {
            code: code.to_owned(),
            message,
            hint,
        };
        let sink = {
            let mut st = lock(&self.warnings);
            match &st.sink {
                Some(sink) => Some(Arc::clone(sink)),
                None => {
                    st.buffered.push(warning.clone());
                    None
                }
            }
        };
        if let Some(sink) = sink {
            sink(warning);
        }
    }

    fn backup_corrupt(&self, reason: String) {
        let backup_note = match backup_rename(&self.state_file) {
            Ok(bak) => format!(
                "; original backed up to '{}'",
                bak.file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("state.toml.bak")
            ),
            Err(err) => {
                tracing::warn!(
                    path = %self.state_file.display(),
                    error = %err,
                    "failed to back up corrupt state.toml"
                );
                String::new()
            }
        };
        self.emit_warning(
            WARN_STATE_RESTORE_FAILED,
            format!("state.toml could not be restored ({reason}){backup_note}; starting empty"),
            Some(
                "Check the backup file if you want to recover previous lighting state.".to_owned(),
            ),
        );
    }

    fn write_snapshot(&self, snapshot: &DesiredSnapshot) -> bool {
        if self.backup_before_write.swap(false, Ordering::SeqCst) {
            match backup_copy(&self.state_file) {
                Ok(Some(bak)) => {
                    tracing::info!(
                        backup = %bak.display(),
                        "backed up state.toml before overwriting skipped entries"
                    );
                }
                Ok(None) => {}
                Err(err) => {
                    tracing::warn!(
                        path = %self.state_file.display(),
                        error = %err,
                        "failed to back up state.toml before overwrite"
                    );
                }
            }
        }

        let toml = match serialize_snapshot(snapshot, None) {
            Ok(t) => t,
            Err(err) => {
                self.emit_warning(
                    WARN_STATE_SAVE_FAILED,
                    format!("failed to serialize state.toml: {}", err.message()),
                    None,
                );
                return false;
            }
        };

        if let Err(err) = atomic_write(&self.state_file, toml.as_bytes()) {
            self.emit_warning(
                WARN_STATE_SAVE_FAILED,
                format!("failed to save state.toml: {}", err.message()),
                Some("Ensure the data directory is writable and has free disk space.".to_owned()),
            );
            return false;
        }

        tracing::debug!(
            path = %self.state_file.display(),
            devices = snapshot.len(),
            "saved state.toml"
        );
        true
    }

    fn run_writer(self: Arc<Self>) {
        loop {
            let task: Option<(DesiredSnapshot, u64)> = {
                let mut st = lock(&self.writer);
                loop {
                    if let Some(snap) = st.pending.as_ref() {
                        let now = Instant::now();
                        let due = match (st.first_dirty_at, st.last_dirty_at) {
                            (Some(first), Some(last)) => {
                                (last + self.debounce).min(first + self.max_delay)
                            }
                            _ => now,
                        };
                        if st.flush_requested || st.stop || now >= due {
                            let snap = snap.clone();
                            st.pending = None;
                            st.first_dirty_at = None;
                            st.last_dirty_at = None;
                            st.flush_requested = false;
                            break Some((snap, st.generation));
                        }
                        st = self
                            .cv
                            .wait_timeout(st, due - now)
                            .unwrap_or_else(std::sync::PoisonError::into_inner)
                            .0;
                    } else if st.stop {
                        break None;
                    } else {
                        st.flush_requested = false;
                        st = self
                            .cv
                            .wait(st)
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                    }
                }
            };

            let Some((snap, generation)) = task else {
                return;
            };

            let ok = self.write_snapshot(&snap);

            let mut st = lock(&self.writer);
            st.flush_done_gen = st.flush_done_gen.max(generation);
            if ok {
                st.failed_snapshot = None;
            } else if st.pending.is_none() {
                // Keep the failed snapshot so shutdown flush or a subsequent save retries it,
                // without spinning on a full disk.
                st.failed_snapshot = Some(snap);
            }
            self.cv.notify_all();
        }
    }
}

/// `state.toml` autosave and startup restore store. Implements [`StatePersistence`].
pub struct StateFileStore {
    inner: Arc<StateStoreInner>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl StateFileStore {
    /// Create a store for `state_file` and spawn its debounced writer thread
    /// (1 s debounce, 10 s max delay per design D7).
    pub fn new(state_file: PathBuf) -> Arc<StateFileStore> {
        Self::with_timing(state_file, DEFAULT_DEBOUNCE, DEFAULT_MAX_DELAY)
    }

    /// Create a store with custom debounce and max-delay timings.
    pub fn with_timing(
        state_file: PathBuf,
        debounce: Duration,
        max_delay: Duration,
    ) -> Arc<StateFileStore> {
        let inner = Arc::new(StateStoreInner {
            state_file,
            debounce,
            max_delay,
            writer: Mutex::new(WriterState::default()),
            cv: Condvar::new(),
            warnings: Mutex::new(WarningState::default()),
            backup_before_write: AtomicBool::new(false),
            effect_provider: Mutex::new(None),
        });

        let thread_inner = Arc::clone(&inner);
        let handle = match std::thread::Builder::new()
            .name("lightsmith-state".to_owned())
            .spawn(move || thread_inner.run_writer())
        {
            Ok(h) => Some(h),
            Err(err) => {
                tracing::error!(error = %err, "failed to spawn state.toml writer thread");
                None
            }
        };

        Arc::new(Self {
            inner,
            thread: Mutex::new(handle),
        })
    }

    /// Install a sink for warnings (`state_restore_failed`, `state_entry_skipped`,
    /// `state_save_failed`). Any warnings raised before this call are delivered immediately.
    pub fn set_warning_sink(&self, sink: Box<dyn Fn(Warning) + Send + Sync>) {
        let arc_sink: WarningSink = Arc::from(sink);
        let buffered = {
            let mut st = lock(&self.inner.warnings);
            st.sink = Some(Arc::clone(&arc_sink));
            std::mem::take(&mut st.buffered)
        };
        for warning in buffered {
            arc_sink(warning);
        }
    }

    /// Optionally attach an [`EffectProvider`] so `load()` validates restored `Source::Effect`
    /// entries and skips unknown effect ids or invalid params with `state_entry_skipped`.
    pub fn set_effect_provider(&self, provider: Arc<dyn EffectProvider>) {
        *lock(&self.inner.effect_provider) = Some(provider);
    }

    /// Path to the backing `state.toml` file.
    pub fn state_file(&self) -> &Path {
        &self.inner.state_file
    }
}

impl StatePersistence for StateFileStore {
    fn load(&self) -> Result<DesiredSnapshot> {
        let bytes = match std::fs::read(&self.inner.state_file) {
            Ok(b) => b,
            Err(err) if err.kind() == io::ErrorKind::NotFound => {
                return Ok(DesiredSnapshot::new());
            }
            Err(err) => {
                self.inner.emit_warning(
                    WARN_STATE_RESTORE_FAILED,
                    format!("could not read state.toml: {err}; starting empty"),
                    None,
                );
                return Ok(DesiredSnapshot::new());
            }
        };

        let text = match String::from_utf8(bytes) {
            Ok(s) => s,
            Err(_) => {
                self.inner
                    .backup_corrupt("file is not valid UTF-8".to_owned());
                return Ok(DesiredSnapshot::new());
            }
        };

        let table = match parse_versioned_table(&text) {
            Ok(t) => t,
            Err(SchemaError::InvalidToml(msg)) => {
                self.inner.backup_corrupt(msg);
                return Ok(DesiredSnapshot::new());
            }
            Err(SchemaError::MissingSchema) => {
                self.inner
                    .backup_corrupt("missing required 'schema' field".to_owned());
                return Ok(DesiredSnapshot::new());
            }
            Err(SchemaError::InvalidSchema(msg)) => {
                self.inner.backup_corrupt(msg);
                return Ok(DesiredSnapshot::new());
            }
            Err(SchemaError::NewerSchema { found, supported }) => {
                self.inner.backup_corrupt(format!(
                    "schema {found} is newer than supported schema {supported}"
                ));
                return Ok(DesiredSnapshot::new());
            }
            Err(SchemaError::InvalidDevices(msg)) => {
                self.inner.backup_corrupt(msg);
                return Ok(DesiredSnapshot::new());
            }
        };

        let (mut snapshot, skipped) = match parse_state_entries(&table) {
            Ok(parsed) => parsed,
            Err(SchemaError::InvalidDevices(msg)) => {
                self.inner.backup_corrupt(msg);
                return Ok(DesiredSnapshot::new());
            }
            Err(_) => {
                self.inner
                    .backup_corrupt(format!("schema {CURRENT_SCHEMA} validation failed"));
                return Ok(DesiredSnapshot::new());
            }
        };

        let mut skipped_any = !skipped.is_empty();
        for item in skipped {
            self.inner.emit_warning(
                WARN_STATE_ENTRY_SKIPPED,
                format!(
                    "skipped invalid state.toml entry for device '{}': {}",
                    item.device_id, item.reason
                ),
                None,
            );
        }

        let provider = lock(&self.inner.effect_provider).clone();
        if let Some(provider) = provider {
            let mut invalid_ids = Vec::new();
            for (device_id, entry) in &mut snapshot {
                if let Some(Source::Effect { effect_id, params }) = &mut entry.source {
                    match params_to_json(params).and_then(|raw| provider.validate(effect_id, &raw))
                    {
                        Ok(normalized) => {
                            *params = normalized;
                        }
                        Err(err) => {
                            self.inner.emit_warning(
                                WARN_STATE_ENTRY_SKIPPED,
                                format!(
                                    "skipped state.toml entry for device '{device_id}' (effect '{effect_id}'): {}",
                                    err.message()
                                ),
                                None,
                            );
                            invalid_ids.push(device_id.clone());
                            skipped_any = true;
                        }
                    }
                }
            }
            for id in invalid_ids {
                snapshot.remove(&id);
            }
        }

        if skipped_any {
            self.inner.backup_before_write.store(true, Ordering::SeqCst);
        }

        Ok(snapshot)
    }

    fn changed(&self, snapshot: &DesiredSnapshot) {
        let now = Instant::now();
        let mut st = lock(&self.inner.writer);
        st.pending = Some(snapshot.clone());
        st.failed_snapshot = None;
        st.generation = st.generation.wrapping_add(1);
        st.first_dirty_at.get_or_insert(now);
        st.last_dirty_at = Some(now);
        self.inner.cv.notify_all();
    }

    fn flush(&self, deadline: Instant) {
        let has_thread = lock(&self.thread).is_some();
        if !has_thread {
            let snap = {
                let mut st = lock(&self.inner.writer);
                st.pending.take().or_else(|| st.failed_snapshot.take())
            };
            if let Some(snap) = snap {
                let _ = self.inner.write_snapshot(&snap);
            }
            return;
        }

        let mut st = lock(&self.inner.writer);
        if st.pending.is_none()
            && let Some(failed) = st.failed_snapshot.take()
        {
            st.pending = Some(failed);
            st.generation = st.generation.wrapping_add(1);
        }
        if st.pending.is_none() && st.flush_done_gen >= st.generation {
            return;
        }
        let target_gen = st.generation;
        st.flush_requested = true;
        self.inner.cv.notify_all();

        while st.flush_done_gen < target_gen {
            let now = Instant::now();
            if now >= deadline {
                tracing::warn!("state.toml flush did not complete before shutdown deadline");
                break;
            }
            st = self
                .inner
                .cv
                .wait_timeout(st, deadline - now)
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .0;
        }
    }
}

impl Drop for StateFileStore {
    fn drop(&mut self) {
        {
            let mut st = lock(&self.inner.writer);
            st.stop = true;
            self.inner.cv.notify_all();
        }
        if let Some(handle) = lock(&self.thread).take() {
            let _ = handle.join();
        }
    }
}
