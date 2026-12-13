// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! The Orlum daemon / Windows service.

#[cfg(windows)]
mod bridge_caller;
#[cfg(windows)]
mod catalog_install;
#[cfg(windows)]
pub mod daemon;
pub mod hooks;
#[cfg(windows)]
pub mod install;
#[cfg(windows)]
mod legacy;
#[cfg(windows)]
mod power;
pub mod runtime;
#[cfg(windows)]
pub mod security;
#[cfg(windows)]
pub mod server;
#[cfg(windows)]
mod service;
#[cfg(windows)]
mod ui_install;
