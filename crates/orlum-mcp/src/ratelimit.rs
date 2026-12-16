// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Per-session token bucket for lighting changes (advisory; capacity 10, refill 10/s).

use std::sync::Mutex;

use tokio::time::Instant;

pub(crate) const CAPACITY: f64 = 10.0;
pub(crate) const REFILL_PER_SEC: f64 = 10.0;

pub(crate) struct RateLimiter {
    state: Mutex<(f64, Instant)>,
}

impl RateLimiter {
    pub(crate) fn new() -> Self {
        Self {
            state: Mutex::new((CAPACITY, Instant::now())),
        }
    }

    /// Take one token, or return how many milliseconds until one is available.
    pub(crate) fn try_acquire(&self) -> Result<(), u64> {
        let mut guard = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let now = Instant::now();
        let (tokens, last) = *guard;
        let elapsed = now.saturating_duration_since(last).as_secs_f64();
        let tokens = (tokens + elapsed * REFILL_PER_SEC).min(CAPACITY);
        if tokens >= 1.0 {
            *guard = (tokens - 1.0, now);
            Ok(())
        } else {
            *guard = (tokens, now);
            let wait_ms = ((1.0 - tokens) / REFILL_PER_SEC * 1000.0).ceil() as u64;
            Err(wait_ms.max(1))
        }
    }
}
