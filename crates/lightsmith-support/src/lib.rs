// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! Lightsmith device support kit (`lightsmith-support`).
//!
//! Portable modules (`model`, `redact`, `enumerate`, and later sessions, analysis, bundling,
//! replay planning, golden-file export, and driver scaffolding) forbid `unsafe` code and build
//! on Linux as well as Windows. OS-specific Windows APIs live strictly in `cfg(windows)`
//! submodules.

pub mod analyze;
pub mod bundle;
pub mod capture;
#[cfg(windows)]
mod capture_win;
pub mod enumerate;
#[cfg(windows)]
mod enumerate_win;
pub mod golden;
pub mod marks;
pub mod model;
#[cfg(windows)]
mod ownership_win;
pub mod pcap_filter;
pub mod probe;
#[cfg(windows)]
mod probe_win;
pub mod redact;
pub mod replay;
#[cfg(windows)]
mod replay_win;
pub mod report;
pub mod review;
pub mod scaffold;
pub mod session;
pub mod usbpcap;

pub use model::{
    CollectionInfo, DeviceEnumerateDoc, DeviceSelection, DeviceSummaryEntry, DriverBinding,
    EnumerateSummary, HostInfo, InterfaceInfo, InterfaceSummary, LightsmithInfo, RedactionRecord,
    ReportEntry, ReportSet, SUPPORT_SCHEMA, ToolMeta, UsbInfo,
};
