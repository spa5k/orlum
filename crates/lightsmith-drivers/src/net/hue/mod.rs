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
//!
//! Devices on the `net` bus, all experimental and only with `[hue] enabled = true`:
//! - one per entertainment configuration of a paired bridge, one LED per channel, streamed
//!   with HueStream v2 over DTLS 1.2 PSK ([`dtls`], [`stream`]);
//! - one per light that is in no entertainment configuration, written over CLIP v2 REST at
//!   most once per second.
//!
//! Device ids: `net:0000:0000:h<hash>` over `hue:<bridge_id>:<resource type>:<resource id>`
//! (stable across address changes). Unpaired bridges produce no device. While the `hue`
//! driver is switched off in `[drivers]`, each paired bridge produces one placeholder
//! (`hue:<bridge_id>`) that is published as `unsupported` with the enable hint; no bridge is
//! contacted.

mod clip;
pub mod device;
mod discovery;
pub mod dtls;
mod keystore;
pub mod model;
pub mod stream;
#[cfg(test)]
mod test_server;
#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use lightsmith_core::{DeviceId, Error, Result, hashed_net_discriminator};

pub use discovery::{MDNS_SERVICE, devicetype};
pub use keystore::{Secret, StoredBridge, normalize_bridge_id};

use crate::net::lights::{BUS, NotifierSlot, lock, notify};
use crate::{Candidate, Detector, Device, DriverGate, Stability};
use clip::{Clip, NetOpts, resolve_private};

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
#[derive(Debug, Clone, PartialEq, Eq)]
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

impl Default for HueConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            discovery: true,
            bridges: Vec::new(),
            store_dir: PathBuf::new(),
        }
    }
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
        self.list_impl()
    }

    /// Remove the key of `bridge_id`. Returns whether one was stored.
    pub fn forget(&self, bridge_id: &str) -> Result<bool> {
        self.forget_impl(bridge_id)
    }
}

/// Look for bridges on the local network for at most `timeout`: mDNS, the configured hosts
/// and the bridges already in `store`. Sends nothing but discovery queries and an
/// unauthenticated config read.
pub fn discover(cfg: &HueConfig, store: &KeyStore, timeout: Duration) -> Result<Vec<BridgeInfo>> {
    discovery::discover_with(cfg, store, timeout, &NetOpts::default())
}

/// One pairing attempt with the bridge at `host`: asks the bridge for an application key
/// and stores it. `client_name` is shown in the Hue app's list of linked applications.
/// Fails with `permission_denied` / [`REASON_LINK_BUTTON`] until the user has pressed the
/// button on the bridge; the caller retries. `host` must be a private or link-local address
/// or a name that resolves to one.
pub fn pair(store: &KeyStore, host: &str, client_name: &str) -> Result<BridgeInfo> {
    discovery::pair_with(store, host, client_name, &NetOpts::default())
}

/// The id of a Hue device: `net:0000:0000:h<hash of "hue:<bridge_id>:<rtype>:<rid>">`.
pub fn resource_device_id(bridge_id: &str, rtype: &str, rid: &str) -> Result<DeviceId> {
    let key = format!(
        "hue:{}:{rtype}:{}",
        bridge_id.to_ascii_lowercase(),
        rid.to_ascii_lowercase()
    );
    DeviceId::new(BUS, 0, 0, hashed_net_discriminator(&key))
}

/// The id of the placeholder a paired bridge gets while the driver is switched off.
pub fn bridge_device_id(bridge_id: &str) -> Result<DeviceId> {
    DeviceId::new(
        BUS,
        0,
        0,
        hashed_net_discriminator(&format!("hue:{}", bridge_id.to_ascii_lowercase())),
    )
}

/// A paired bridge as the devices use it.
pub(crate) struct BridgeHandle {
    pub bridge_id: String,
    pub host: String,
    pub ip: IpAddr,
    pub app_key: Secret,
    pub client_key: Option<Secret>,
    pub opts: NetOpts,
}

impl fmt::Debug for BridgeHandle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BridgeHandle")
            .field("bridge_id", &self.bridge_id)
            .field("host", &self.host)
            .field("ip", &self.ip)
            .field("app_key", &self.app_key)
            .field("client_key", &self.client_key)
            .finish_non_exhaustive()
    }
}

impl BridgeHandle {
    pub(crate) fn clip(&self) -> Clip {
        Clip::new(
            self.opts.target(self.ip),
            Some(self.app_key.clone()),
            &self.bridge_id,
        )
    }
}

/// What a Hue candidate stands for.
#[derive(Debug, Clone)]
pub(crate) enum HueResource {
    Area(model::Area),
    Light(model::Light),
    /// A paired bridge while the driver is switched off (never opened).
    Placeholder,
}

/// A Hue device on the `net` bus.
#[derive(Clone)]
pub struct HueCandidate {
    pub id: DeviceId,
    pub(crate) bridge: Arc<BridgeHandle>,
    pub(crate) resource: HueResource,
}

impl fmt::Debug for HueCandidate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HueCandidate")
            .field("id", &self.id)
            .field("bridge", &self.bridge)
            .field("resource", &self.resource)
            .finish()
    }
}

impl HueCandidate {
    /// Human-readable candidate location string.
    pub fn label(&self) -> String {
        let what = match &self.resource {
            HueResource::Area(a) => format!("entertainment_configuration/{}", a.id),
            HueResource::Light(l) => format!("light/{}", l.id),
            HueResource::Placeholder => "bridge".to_owned(),
        };
        format!("hue://{}/{what}", self.bridge.host)
    }
}

/// The Hue part of the `net` bus.
pub(crate) struct HueScan {
    store: KeyStore,
    contact: bool,
    opts: NetOpts,
    cache: Mutex<HashMap<String, Vec<HueCandidate>>>,
    unreachable: Mutex<HashSet<String>>,
    _mdns: Option<discovery::MdnsWatch>,
}

impl HueScan {
    /// `None` unless `[hue] enabled = true`. Bridges are contacted only when `gate` allows the
    /// `hue` driver.
    pub(crate) fn new(cfg: &HueConfig, gate: &DriverGate, notifier: &NotifierSlot) -> Option<Self> {
        Self::with_opts(cfg, gate, notifier, NetOpts::default())
    }

    pub(crate) fn with_opts(
        cfg: &HueConfig,
        gate: &DriverGate,
        notifier: &NotifierSlot,
        opts: NetOpts,
    ) -> Option<Self> {
        if !cfg.enabled {
            return None;
        }
        let contact = gate.allows_named(DRIVER, Stability::Experimental);
        let store = KeyStore::new(cfg.store_dir.clone());
        let mdns = if cfg.discovery && contact {
            let store = store.clone();
            let notifier = Arc::clone(notifier);
            let opts = opts.clone();
            discovery::watch(Box::new(move |found| {
                follow_address(&store, &opts, &found, &notifier);
            }))
        } else {
            None
        };
        tracing::info!(
            bus = BUS,
            driver = DRIVER,
            contact,
            discovery = mdns.is_some(),
            "Hue driver enabled"
        );
        Some(Self {
            store,
            contact,
            opts,
            cache: Mutex::new(HashMap::new()),
            unreachable: Mutex::new(HashSet::new()),
            _mdns: mdns,
        })
    }

    pub(crate) fn scan(&self) -> Vec<Candidate> {
        let bridges = match self.store.load_all() {
            Ok(b) => b,
            Err(err) => {
                tracing::warn!(bus = BUS, driver = DRIVER, %err, "cannot read the Hue key store");
                return Vec::new();
            }
        };
        let mut out = Vec::new();
        let mut cache = lock(&self.cache);
        cache.retain(|id, _| bridges.iter().any(|b| &b.bridge_id == id));
        for b in &bridges {
            if !self.contact {
                if let Some(c) = self.placeholder(b) {
                    out.push(Candidate::Hue(c));
                }
                continue;
            }
            match self.fetch(b) {
                Ok(list) => {
                    if lock(&self.unreachable).remove(&b.bridge_id) {
                        tracing::info!(bus = BUS, driver = DRIVER, bridge_id = %b.bridge_id, "Hue bridge reachable again");
                    }
                    cache.insert(b.bridge_id.clone(), list);
                }
                Err(err) => {
                    if lock(&self.unreachable).insert(b.bridge_id.clone()) {
                        tracing::warn!(
                            bus = BUS,
                            driver = DRIVER,
                            bridge_id = %b.bridge_id,
                            host = %b.host,
                            %err,
                            "cannot read the Hue bridge; keeping its last known devices"
                        );
                    }
                }
            }
            if let Some(list) = cache.get(&b.bridge_id) {
                out.extend(list.iter().cloned().map(Candidate::Hue));
            }
        }
        out
    }

    fn placeholder(&self, b: &StoredBridge) -> Option<HueCandidate> {
        let id = bridge_device_id(&b.bridge_id).ok()?;
        let ip = b
            .host
            .trim()
            .parse::<IpAddr>()
            .unwrap_or(IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED));
        Some(HueCandidate {
            id,
            bridge: Arc::new(self.handle(b, ip)),
            resource: HueResource::Placeholder,
        })
    }

    fn handle(&self, b: &StoredBridge, ip: IpAddr) -> BridgeHandle {
        BridgeHandle {
            bridge_id: b.bridge_id.clone(),
            host: b.host.clone(),
            ip,
            app_key: b.app_key.clone(),
            client_key: b.client_key.clone(),
            opts: self.opts.clone(),
        }
    }

    /// Read the bridge's lights and entertainment configurations (3 requests).
    fn fetch(&self, b: &StoredBridge) -> Result<Vec<HueCandidate>> {
        let ip = resolve_private(&b.host, self.opts.allow_loopback)?;
        let handle = Arc::new(self.handle(b, ip));
        let clip = handle.clip();
        let lights = clip.resources("light")?;
        let (configs, ents) = if b.client_key.is_some() {
            (
                clip.resources("entertainment_configuration")?,
                clip.resources("entertainment")?,
            )
        } else {
            (Vec::new(), Vec::new())
        };
        let res = model::parse(&configs, &ents, &lights);
        let mut out = Vec::new();
        for a in res.areas {
            out.push(HueCandidate {
                id: resource_device_id(&b.bridge_id, "entertainment_configuration", &a.id)?,
                bridge: Arc::clone(&handle),
                resource: HueResource::Area(a),
            });
        }
        for l in res.lights {
            out.push(HueCandidate {
                id: resource_device_id(&b.bridge_id, "light", &l.id)?,
                bridge: Arc::clone(&handle),
                resource: HueResource::Light(l),
            });
        }
        Ok(out)
    }
}

/// A paired bridge announced at another address: check it and record the new address.
fn follow_address(
    store: &KeyStore,
    opts: &NetOpts,
    found: &discovery::MdnsBridge,
    notifier: &NotifierSlot,
) {
    let Some(id) = found.bridge_id.as_deref() else {
        return;
    };
    let Ok(Some(stored)) = store.load(id) else {
        return;
    };
    let host = found.ip.to_string();
    if stored.host.eq_ignore_ascii_case(&host)
        || !clip::is_local_address(found.ip, opts.allow_loopback)
    {
        return;
    }
    // Only move when the old address no longer answers as this bridge.
    if let Ok(old_ip) = resolve_private(&stored.host, opts.allow_loopback)
        && Clip::new(opts.target(old_ip), None, &old_ip.to_string())
            .config()
            .is_ok_and(|c| c.bridge_id == stored.bridge_id)
    {
        return;
    }
    let verified = Clip::new(opts.target(found.ip), None, &host)
        .config()
        .is_ok_and(|c| c.bridge_id == stored.bridge_id);
    if verified && store.update_host(id, &host).unwrap_or(false) {
        tracing::info!(bus = BUS, driver = DRIVER, bridge_id = %id, host = %host, "Hue bridge has a new address");
        notify(notifier);
    }
}

/// Detector of Hue devices.
pub(crate) struct HueDetector;

impl HueDetector {
    fn candidate<'a>(&self, c: &'a Candidate) -> Option<&'a HueCandidate> {
        #[allow(unreachable_patterns)]
        match c {
            Candidate::Hue(h) => Some(h),
            _ => None,
        }
    }
}

impl Detector for HueDetector {
    fn name(&self) -> &'static str {
        DRIVER
    }

    fn stability(&self) -> Stability {
        Stability::Experimental
    }

    fn matches(&self, c: &Candidate) -> bool {
        self.candidate(c).is_some()
    }

    fn identify(&self, c: &Candidate) -> Option<DeviceId> {
        self.candidate(c).map(|h| h.id.clone())
    }

    fn open(&self, c: &Candidate) -> Result<Box<dyn Device>> {
        let h = self
            .candidate(c)
            .ok_or_else(|| Error::internal("hue: wrong candidate"))?;
        match &h.resource {
            HueResource::Area(a) => Ok(Box::new(device::AreaDevice::open(
                h.id.clone(),
                Arc::clone(&h.bridge),
                a,
            )?)),
            HueResource::Light(l) => Ok(Box::new(device::LightDevice::open(
                h.id.clone(),
                &h.bridge,
                l,
            )?)),
            HueResource::Placeholder => Err(Error::unsupported(
                "the Hue driver is switched off; this bridge's devices are not read",
            )
            .with_reason("unsupported")),
        }
    }
}

pub(crate) static HUE_DETECTOR: HueDetector = HueDetector;
