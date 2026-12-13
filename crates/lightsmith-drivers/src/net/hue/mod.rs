// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! Philips Hue through the bridge (change `add-smbus-gpu-hue-devices`, design D5): local
//! REST (CLIP v2) and Entertainment API v2 streaming. Experimental driver name `hue`.
//!
//! This file is the public surface the engine and the CLI use. Protocol facts:
//! docs/protocols/philips-hue.md.
//!
//! The application key and the client key of a paired bridge are secrets. They live only in
//! the key store folder under the data root and are never logged, never put in an error
//! message and never sent anywhere but to the bridge they belong to.

use std::path::{Path, PathBuf};
use std::time::Duration;

use lightsmith_core::{Error, Result};

/// Driver name in `[drivers]`.
pub const DRIVER: &str = "hue";

/// Error reason when the bridge refuses pairing because its link button was not pressed
/// (bridge error type 101). The error code is `permission_denied`.
pub const REASON_LINK_BUTTON: &str = "link_button_not_pressed";
/// Error reason when no bridge is found or the named bridge is not known (`not_found`).
pub const REASON_NO_BRIDGE: &str = "no_bridge";

/// One `[[hue.bridge]]` entry of config.toml.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HueBridgeConfig {
    /// Host name or IP address of the bridge on the local network.
    pub host: String,
}

/// `[hue]` section of config.toml plus the key store location.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HueConfig {
    /// Scan for and drive Hue bridges. Default false.
    pub enabled: bool,
    /// Find bridges with mDNS (`_hue._tcp`). Default true.
    pub discovery: bool,
    /// Bridges named by hand.
    pub bridges: Vec<HueBridgeConfig>,
    /// `<data_root>\hue`: where [`KeyStore`] keeps one file per paired bridge.
    pub store_dir: PathBuf,
}

/// A bridge as shown to clients. Never contains a key.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BridgeInfo {
    /// The bridge id (16 lowercase hex digits), stable across address changes.
    pub bridge_id: String,
    /// Host or address it was last reached at.
    pub host: String,
    /// The bridge's own name, when known.
    pub name: Option<String>,
    /// Bridge model id (e.g. `BSB002`), when known.
    pub model: Option<String>,
    /// Whether the key store holds a key for it.
    pub paired: bool,
}

/// Keys of paired bridges, one file per bridge id under a folder of the data root.
#[derive(Debug, Clone)]
pub struct KeyStore {
    dir: PathBuf,
}

impl KeyStore {
    /// A store rooted at `dir` (created on first write).
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    /// The folder the store writes to.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Paired bridges (without keys).
    pub fn list(&self) -> Result<Vec<BridgeInfo>> {
        Err(not_built())
    }

    /// Remove the key of `bridge_id`. Returns whether one was stored.
    pub fn forget(&self, bridge_id: &str) -> Result<bool> {
        let _ = bridge_id;
        Err(not_built())
    }
}

/// Look for bridges on the local network for at most `timeout`: mDNS, the configured hosts
/// and the bridges already in `store`. Sends nothing but discovery queries and an
/// unauthenticated config read.
pub fn discover(cfg: &HueConfig, store: &KeyStore, timeout: Duration) -> Result<Vec<BridgeInfo>> {
    let _ = (cfg, store, timeout);
    Err(not_built())
}

/// One pairing attempt with the bridge at `host`: asks the bridge for an application key
/// and stores it. `client_name` is shown in the Hue app's list of linked applications.
/// Fails with `permission_denied` / [`REASON_LINK_BUTTON`] until the user has pressed the
/// button on the bridge; the caller retries. `host` must be a private or link-local address
/// or a name that resolves to one.
pub fn pair(store: &KeyStore, host: &str, client_name: &str) -> Result<BridgeInfo> {
    let _ = (store, host, client_name);
    Err(not_built())
}

fn not_built() -> Error {
    Error::unsupported("the Hue driver is not built yet")
}
