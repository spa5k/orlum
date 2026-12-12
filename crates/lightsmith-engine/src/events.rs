// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! Event fan-out with per-subscriber bounded, coalescing queues (design D7).

use std::collections::{HashSet, VecDeque};
use std::sync::{Arc, Mutex, Weak};

use lightsmith_proto::types::{Notification, PROPERTY_CHANGED, PROPERTY_CHANGED_NON_VOLATILE};

/// Maximum queued notifications per subscriber.
pub const SUBSCRIPTION_CAPACITY: usize = 256;
/// Queue length from which `state.changed`/`device.changed` coalesce per device.
const COALESCE_AT: usize = SUBSCRIPTION_CAPACITY * 3 / 4;

struct SubState {
    queue: VecDeque<Notification>,
    /// `None` means every event.
    filter: Option<HashSet<String>>,
    overflowed: bool,
    closed: bool,
}

/// One subscriber's queue. Dropping the last `Arc` (or calling [`Subscription::close`])
/// unsubscribes it.
pub struct Subscription {
    state: Mutex<SubState>,
    waker: Box<dyn Fn() + Send + Sync>,
}

impl Subscription {
    /// Pop the oldest queued notification.
    pub fn pop(&self) -> Option<Notification> {
        lock(&self.state).queue.pop_front()
    }

    /// Whether a notification was dropped because the queue was full.
    pub fn overflowed(&self) -> bool {
        lock(&self.state).overflowed
    }

    /// Replace the event filter. An empty list means every event.
    pub fn set_filter(&self, events: Vec<String>) {
        lock(&self.state).filter = make_filter(events);
    }

    /// Stop receiving events.
    pub fn close(&self) {
        let mut st = lock(&self.state);
        st.closed = true;
        st.queue.clear();
    }

    /// Whether [`Subscription::close`] was called.
    pub fn is_closed(&self) -> bool {
        lock(&self.state).closed
    }

    /// Whether this subscriber named `property.changed` explicitly (volatile readings).
    fn wants_volatile(&self) -> bool {
        let st = lock(&self.state);
        !st.closed
            && st
                .filter
                .as_ref()
                .is_some_and(|f| f.contains(PROPERTY_CHANGED))
    }

    /// Returns `true` if the notification was enqueued (and the waker should run).
    /// `volatile` marks a `property.changed` carrying sensor/battery readings, which only
    /// subscribers that named the event receive (add-device-capabilities design D5).
    fn push(&self, n: &Notification, volatile: bool) -> bool {
        let mut st = lock(&self.state);
        if st.closed || st.overflowed {
            return false;
        }
        let is_property = matches!(n, Notification::PropertyChanged { .. });
        let allowed = match (&st.filter, is_property) {
            (Some(filter), true) if volatile => filter.contains(PROPERTY_CHANGED),
            (Some(filter), true) => {
                filter.contains(PROPERTY_CHANGED) || filter.contains(PROPERTY_CHANGED_NON_VOLATILE)
            }
            (None, true) => !volatile,
            (Some(filter), false) => filter.contains(n.method()),
            (None, false) => true,
        };
        if !allowed {
            return false;
        }
        // Under pressure, property updates merge into a queued one for the same device or
        // are dropped, before anything else is (design D5).
        if is_property && st.queue.len() >= COALESCE_AT {
            if let Notification::PropertyChanged { id, values } = n
                && let Some(Notification::PropertyChanged { values: queued, .. }) =
                    st.queue.iter_mut().find(
                        |q| matches!(q, Notification::PropertyChanged { id: qid, .. } if qid == id),
                    )
            {
                queued.extend(values.iter().map(|(k, v)| (k.clone(), v.clone())));
                return true;
            }
            return false;
        }
        if st.queue.len() >= COALESCE_AT
            && matches!(
                n,
                Notification::StateChanged { .. } | Notification::DeviceChanged { .. }
            )
        {
            let method = n.method();
            let id = n.device_id();
            if let Some(existing) = st
                .queue
                .iter_mut()
                .find(|q| q.method() == method && q.device_id() == id)
            {
                *existing = n.clone();
                return true;
            }
        }
        if st.queue.len() >= SUBSCRIPTION_CAPACITY {
            st.overflowed = true;
            return true; // wake the reader so it notices the overflow
        }
        st.queue.push_back(n.clone());
        true
    }
}

fn make_filter(events: Vec<String>) -> Option<HashSet<String>> {
    if events.is_empty() {
        None
    } else {
        Some(events.into_iter().collect())
    }
}

/// Publisher side: a list of weak subscriber references.
#[derive(Default)]
pub(crate) struct EventBus {
    subs: Mutex<Vec<Weak<Subscription>>>,
}

impl EventBus {
    pub(crate) fn subscribe(
        &self,
        events: Vec<String>,
        waker: Box<dyn Fn() + Send + Sync>,
    ) -> Arc<Subscription> {
        let sub = Arc::new(Subscription {
            state: Mutex::new(SubState {
                queue: VecDeque::new(),
                filter: make_filter(events),
                overflowed: false,
                closed: false,
            }),
            waker,
        });
        lock(&self.subs).push(Arc::downgrade(&sub));
        sub
    }

    /// Never blocks on a subscriber's reader; O(subscribers).
    pub(crate) fn publish(&self, n: Notification) {
        let live: Vec<Arc<Subscription>> = {
            let mut subs = lock(&self.subs);
            subs.retain(|w| w.upgrade().is_some_and(|s| !s.is_closed()));
            subs.iter().filter_map(Weak::upgrade).collect()
        };
        for sub in live {
            if sub.push(&n, false) {
                (sub.waker)();
            }
        }
    }

    /// Publish a volatile `property.changed` (only to subscribers that named it).
    pub(crate) fn publish_volatile(&self, n: Notification) {
        let live: Vec<Arc<Subscription>> = {
            let subs = lock(&self.subs);
            subs.iter().filter_map(Weak::upgrade).collect()
        };
        for sub in live {
            if sub.push(&n, true) {
                (sub.waker)();
            }
        }
    }

    /// Whether any live subscriber named `property.changed` (volatile polling runs only then).
    pub(crate) fn has_volatile_subscriber(&self) -> bool {
        lock(&self.subs)
            .iter()
            .filter_map(Weak::upgrade)
            .any(|s| s.wants_volatile())
    }
}

pub(crate) fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}
