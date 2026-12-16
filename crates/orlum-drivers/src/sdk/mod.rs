// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! SDK bridges (openspec change add-sdk-bridges): everything about bridges that is not the
//! daemon's hub or the host process.
//!
//! - [`spec`]: the fixed bridge table (names, driver names, USB vendor ids, applications and
//!   hints) and the kind groups used by the ownership rules.
//! - [`device`]: attach validation, text cleaning, limits and the `sdk` device id scheme.
//! - [`proxy`]: the daemon-side proxy [`crate::Device`] that hands frames to an [`SdkLink`],
//!   the `sdk` candidate and the static bridge detectors.
//! - [`backend`] and [`backends`]: the [`SdkBackend`] trait the host drives and the registry
//!   of compiled-in backends (the loopback backend and one stub per vendor bridge until its
//!   backend lands).
//! - [`loader`]: loading a vendor library by absolute path after an Authenticode signer
//!   check (Windows), with the pure path and signer rules.
//! - [`endpoint`]: the loopback-address rule for HTTP bridges.
//! - [`host_os`] (Windows): job object, elevation probe and the per-user Run value used by
//!   the bridge host.
//!
//! The daemon never constructs a backend: only `orlum bridge run --worker` does.

pub(crate) mod backend;
pub mod backends;
pub mod device;
pub(crate) mod endpoint;
#[cfg(windows)]
pub mod host_os;
pub mod loader;
pub mod proxy;
pub mod spec;

pub use backend::{BackendOptions, SdkBackend};
pub use device::{SdkDevice, ValidOffer, clean_text, device_ids, validate_attach};
pub use proxy::{SdkCandidate, SdkDetector, SdkLink, SdkProxy};
pub use spec::{BRIDGES, BridgeSpec, KindGroup, LOOPBACK, VendorMatch, kind_group};

/// Bus name of bridge devices.
pub const BUS: &str = "sdk";
