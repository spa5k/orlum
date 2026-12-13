// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! The [`SdkBackend`] trait: one vendor SDK as the bridge host drives it (design D6).

use std::path::PathBuf;
use std::time::Duration;

use lightsmith_core::{Result, Rgb};
use lightsmith_proto::bridge::BridgeDevice;

/// Settings the host passes when it creates a backend.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BackendOptions {
    /// `[bridges.<name>] library` from the daemon's `bridge.config` (only `icue` and `mysticlight` use it).
    /// Already known to be an absolute path; the backend still applies
    /// [`super::loader::check_library_path`].
    pub library: Option<PathBuf>,
    /// The host runs with an elevated token (`--allow-elevated`). Mystic Light needs it.
    pub elevated: bool,
    /// File the loopback backend appends its frames to (`LIGHTSMITH_BRIDGE_LOOPBACK`).
    pub loopback_file: Option<PathBuf>,
}

/// One vendor SDK, driven by one bridge thread of the host's worker process.
///
/// # Threading
///
/// The worker creates the backend on its bridge's own thread (through
/// [`super::backends::BackendEntry`]) and makes **every** call on that same thread, one at a
/// time. A backend therefore needs neither `Send` nor `Sync` and may keep COM objects,
/// thread-affine handles and raw pointers. Before and after each call the worker writes an
/// `enter <bridge>` / `leave <bridge>` breadcrumb to the supervisor, which terminates the
/// worker when one call takes longer than 10 seconds: keep every call short and never block
/// waiting for the user.
///
/// # Life cycle
///
/// `connect`, then `devices`, then any mix of `write` (followed by one `flush` per batch),
/// `tick` and `release`, and finally `disconnect`. After any error, and after resume from
/// sleep, the worker calls `disconnect` and starts again with `connect` (it retries a failed
/// `connect` at least every 30 seconds). The worker calls `devices` again after every
/// `connect` and every 30 seconds while connected, and re-attaches when the list changes.
///
/// # What a backend may call
///
/// Only the SDK functions that connect, list devices, take control, set colours and release
/// control. Never anything that saves profiles, changes device settings or updates firmware.
/// Vendor libraries are loaded only with [`super::loader`]; HTTP endpoints are checked with
/// [`super::endpoint::is_loopback_host`] first.
pub trait SdkBackend {
    /// Bridge name (`icue`, `chroma`, ...), the same as the registry entry.
    fn name(&self) -> &'static str;

    /// Load the SDK and connect to the vendor application. Must not take control of any
    /// device yet.
    ///
    /// An error's **reason** is the bridge state the host reports:
    /// - `app_missing`: the vendor application or its SDK library is not installed;
    /// - `app_not_running`: it is installed but does not answer;
    /// - `sdk_disabled`: the SDK is switched off in the vendor application;
    /// - any other reason (or none): `error`, e.g. a failed signature check or an SDK
    ///   version the backend does not know.
    ///
    /// Every error carries a hint naming the user's next step
    /// ([`super::spec::BridgeSpec::hint`] has the default texts per state).
    fn connect(&mut self) -> Result<()>;

    /// The devices the SDK can light now.
    ///
    /// Each device's `key` must stay the same across host restarts, reconnects and reboots
    /// (the daemon derives the device id and the user's saved state from it), use only
    /// `[A-Za-z0-9._-]` (1-64 characters) and be unique within the bridge. Each backend
    /// documents what its key is (an SDK device id, a device class, type + ordinal, ...).
    /// `kind` is a Lightsmith kind name (`keyboard`, `mouse`, ...; `other` when nothing
    /// fits). Zones list the LEDs in the SDK's own order: a matrix zone where the SDK
    /// addresses a fixed grid (row-major), otherwise linear zones.
    fn devices(&mut self) -> Result<Vec<BridgeDevice>>;

    /// Set the colours of one device: exactly one RGB per LED of the zones offered by
    /// [`SdkBackend::devices`], in offered zone order (matrix zones row-major). Takes control
    /// of the device if the backend does not hold it yet. May buffer until
    /// [`SdkBackend::flush`].
    fn write(&mut self, key: &str, colors: &[Rgb]) -> Result<()>;

    /// Send everything buffered by [`SdkBackend::write`]. Called once after each batch.
    fn flush(&mut self) -> Result<()> {
        Ok(())
    }

    /// Keep the SDK session alive (Chroma REST heartbeat, GameSense heartbeat). Called every
    /// [`SdkBackend::tick_interval`] while connected; an error makes the worker reconnect.
    fn tick(&mut self) -> Result<()> {
        Ok(())
    }

    /// How often [`SdkBackend::tick`] is due; `None` (the default) for SDKs without
    /// sessions that expire.
    fn tick_interval(&self) -> Option<Duration> {
        None
    }

    /// Give one device back to the vendor application.
    fn release(&mut self, key: &str) -> Result<()>;

    /// Release every device and disconnect from the SDK. Never fails; called on stop, on
    /// errors before reconnecting, and when the daemon is lost.
    fn disconnect(&mut self);
}
