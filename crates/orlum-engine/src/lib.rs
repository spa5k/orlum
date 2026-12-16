// SPDX-License-Identifier: GPL-3.0-or-later
//! The device engine: workers, registry, desired state, selectors and the request handler.

#[doc(hidden)]
pub mod bench;
pub mod bridge;
pub mod config;
pub mod diagnostics;
mod drivers;
pub mod effect_host;
mod engine;
pub mod events;
mod handler;
pub mod hooks;
mod hue;
mod identity;
pub mod ownership;
pub mod persist;
mod props;
mod resize;
mod select;
#[cfg(test)]
mod test_alloc;
mod worker;
pub mod zones;

pub use config::{EngineConfig, OnExit, SensorsConfig};
pub use effect_host::EffectHost;
pub use engine::{Engine, EngineOptions, HostMode, WAIT_SCAN_BOUND};
pub use events::{SUBSCRIPTION_CAPACITY, Subscription};
pub use handler::{WAIT_BOUND, summary_of};
pub use hooks::{
    DesiredEntry, DesiredSnapshot, EffectProvider, EffectTarget, FrameSink, StatePersistence,
};
pub use hue::HueBackend;
pub use worker::COMMAND_QUEUE_CAPACITY;
