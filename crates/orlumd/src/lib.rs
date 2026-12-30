// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! The Orlum daemon: a Windows service, or a launchd agent on macOS.

#[cfg(windows)]
mod bridge_caller;
#[cfg(windows)]
mod catalog_install;
pub mod daemon;
pub mod hooks;
#[cfg(windows)]
pub mod install;
#[cfg(target_os = "macos")]
pub mod launchd;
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
// Transport-generic sessions; see the module docs for moving the pipe server onto it.
#[cfg(unix)]
pub mod session;
#[cfg(windows)]
mod ui_install;
#[cfg(unix)]
pub mod unix_server;
