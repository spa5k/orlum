// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! Client library: pipe and embedded backends.

mod client;
mod embedded;
mod pipe;
pub mod pipe_name;
#[cfg(windows)]
pub mod scm;
#[cfg(windows)]
pub mod trust;

pub use client::{Client, ConnectOptions, EventStream};
