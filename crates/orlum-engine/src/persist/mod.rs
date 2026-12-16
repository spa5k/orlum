// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! State persistence (`state.toml` autosave/restore) and named profiles.

use std::sync::{Mutex, MutexGuard};

mod handler;
mod io;
mod preview;
mod profiles;
mod ready_made;
mod schema;
mod state;

pub use handler::ProfilesHandler;
pub use io::atomic_write;
pub use profiles::{MetaPatch, ProfileStore};
pub use ready_made::STARTERS;
pub use schema::CURRENT_SCHEMA;
pub use state::{
    DEFAULT_DEBOUNCE, DEFAULT_MAX_DELAY, StateFileStore, WARN_STATE_ENTRY_SKIPPED,
    WARN_STATE_RESTORE_FAILED, WARN_STATE_SAVE_FAILED,
};

pub(super) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}
