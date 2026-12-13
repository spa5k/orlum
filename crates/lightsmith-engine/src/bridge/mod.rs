// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! SDK bridges on the daemon side (openspec change add-sdk-bridges): the `[bridges]` config,
//! the hub that the bridge host attaches to, the ownership rules and the `sdk` bus.

mod bus;
pub mod config;
#[cfg(windows)]
mod console;
pub(crate) mod glue;
pub mod hub;
pub mod ownership;

pub use config::{BridgePrefs, BridgesConfig, Prefer};
pub use hub::{Clock, ConsoleOracle, Effects, Hub, HubConfig, SystemClock};
pub use ownership::{NativeDev, Ownership};
