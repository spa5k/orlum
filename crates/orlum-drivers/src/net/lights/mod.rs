// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Network room lights on the `net` bus: Govee LAN, Elgato lights and Nanoleaf (openspec
//! change add-broad-device-support, design D9); LIFX, WiZ, Yeelight, TP-Link Kasa and Twinkly
//! (add-native-drivers-round-3, design D5).
//!
//! Each vendor is enabled only by its own config section (`[govee]`, `[elgato]`,
//! `[nanoleaf]`, `[lifx]`, `[wiz]`, `[yeelight]`, `[kasa]`, `[twinkly]`) and, being experimental, also needs the driver gate. With nothing enabled no
//! socket is opened and no discovery traffic is sent. Candidates live in one table per
//! vendor: configured hosts first, then devices found by the vendor's discovery method.
//! Device ids are `net:0000:0000:<mac12>` when the MAC is known and `net:0000:0000:h<hash>`
//! (over `<vendor>:<host>`) for configured hosts.

pub(crate) mod elgato;
pub(crate) mod govee;
pub(crate) mod http;
pub(crate) mod kasa;
pub(crate) mod lifx;
pub(crate) mod nanoleaf;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_lan;
pub(crate) mod twinkly;
mod udp;
pub(crate) mod wiz;
pub(crate) mod yeelight;

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use orlum_core::{DeviceId, Error, Result, hashed_net_discriminator};
use serde::{Deserialize, Serialize};

use crate::net::http::normalize_mac;
use crate::net::wled::strip_host_port;
use crate::{Candidate, Detector, Device, DriverGate, Stability};

/// Bus name shared with WLED.
pub const BUS: &str = "net";

pub(crate) type Notifier = Arc<dyn Fn() + Send + Sync>;
pub(crate) type NotifierSlot = Arc<Mutex<Option<Notifier>>>;

pub(crate) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

pub(crate) fn notify(slot: &NotifierSlot) {
    if let Some(cb) = lock(slot).clone() {
        cb();
    }
}

/// One `[[govee.device]]`, `[[elgato.device]]` or `[[nanoleaf.device]]` entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetLightDeviceConfig {
    pub host: String,
    #[serde(default)]
    pub name: Option<String>,
    /// Nanoleaf auth token (ignored by the other vendors).
    #[serde(default)]
    pub token: Option<String>,
}

/// `[govee]`, `[elgato]` or `[nanoleaf]` section of config.toml.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct NetLightConfig {
    /// Use this vendor at all (default `false`).
    pub enabled: bool,
    /// Find devices with the vendor's discovery method while enabled (default `true`).
    pub discovery: bool,
    /// Configured hosts.
    pub device: Vec<NetLightDeviceConfig>,
}

impl Default for NetLightConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            discovery: true,
            device: Vec::new(),
        }
    }
}

/// The network light sections together.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LightsConfig {
    pub govee: NetLightConfig,
    pub elgato: NetLightConfig,
    pub nanoleaf: NetLightConfig,
    /// `[lifx]` (add-native-drivers-round-3 D5).
    pub lifx: NetLightConfig,
    /// `[wiz]`.
    pub wiz: NetLightConfig,
    /// `[yeelight]`.
    pub yeelight: NetLightConfig,
    /// `[kasa]`.
    pub kasa: NetLightConfig,
    /// `[twinkly]`.
    pub twinkly: NetLightConfig,
}

impl LightsConfig {
    /// Section names of the round 3 vendors (same keys as `[govee]`).
    pub const LAN_SECTIONS: [&'static str; 5] = ["lifx", "wiz", "yeelight", "kasa", "twinkly"];

    /// Whether any vendor is enabled.
    pub fn any_enabled(&self) -> bool {
        self.sections().iter().any(|(_, c)| c.enabled)
    }

    /// Every vendor with its section.
    pub fn sections(&self) -> [(Vendor, &NetLightConfig); 8] {
        [
            (Vendor::Govee, &self.govee),
            (Vendor::Elgato, &self.elgato),
            (Vendor::Nanoleaf, &self.nanoleaf),
            (Vendor::Lifx, &self.lifx),
            (Vendor::Wiz, &self.wiz),
            (Vendor::Yeelight, &self.yeelight),
            (Vendor::Kasa, &self.kasa),
            (Vendor::Twinkly, &self.twinkly),
        ]
    }

    /// The section called `name` (any vendor's driver name).
    pub fn section_mut(&mut self, name: &str) -> Option<&mut NetLightConfig> {
        Some(match name {
            "govee" => &mut self.govee,
            "elgato" => &mut self.elgato,
            "nanoleaf" => &mut self.nanoleaf,
            "lifx" => &mut self.lifx,
            "wiz" => &mut self.wiz,
            "yeelight" => &mut self.yeelight,
            "kasa" => &mut self.kasa,
            "twinkly" => &mut self.twinkly,
            _ => return None,
        })
    }
}

/// Which network light vendor a candidate belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Vendor {
    Govee,
    Elgato,
    Nanoleaf,
    Lifx,
    Wiz,
    Yeelight,
    Kasa,
    Twinkly,
}

impl Vendor {
    /// Driver name.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Govee => "govee",
            Self::Elgato => "elgato",
            Self::Nanoleaf => "nanoleaf",
            Self::Lifx => "lifx",
            Self::Wiz => "wiz",
            Self::Yeelight => "yeelight",
            Self::Kasa => "kasa",
            Self::Twinkly => "twinkly",
        }
    }
}

/// One network light (configured or discovered).
#[derive(Debug, Clone)]
pub struct NetLightCandidate {
    pub vendor: Vendor,
    pub id: DeviceId,
    /// Host or IP address, optionally with `:port`.
    pub host: String,
    pub name: Option<String>,
    /// Normalized 12-hex MAC, when known.
    pub mac: Option<String>,
    /// Model reported by discovery (Govee `sku`, mDNS `md`).
    pub model: Option<String>,
    /// Nanoleaf auth token from config.
    pub token: Option<String>,
    pub manual: bool,
    pub(crate) table: Option<Arc<LightTable>>,
}

impl NetLightCandidate {
    /// Human-readable candidate location string.
    pub fn label(&self) -> String {
        format!("{}://{}", self.vendor.name(), self.host)
    }

    /// Remember the MAC of a configured host so discovery does not list it twice.
    pub(crate) fn record_mac(&self, mac: &str) {
        if self.manual
            && let Some(t) = &self.table
        {
            lock(&t.state).manual_macs.insert(mac.to_owned());
        }
    }
}

/// A device found by discovery.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Found {
    pub host: String,
    pub mac: String,
    pub name: Option<String>,
    pub model: Option<String>,
}

#[derive(Debug, Default)]
struct TableState {
    manual: Vec<NetLightCandidate>,
    discovered: HashMap<String, NetLightCandidate>,
    manual_macs: std::collections::HashSet<String>,
}

/// Configured and discovered candidates of one vendor.
#[derive(Debug)]
pub(crate) struct LightTable {
    vendor: Vendor,
    state: Mutex<TableState>,
}

/// The id of a configured host: `net:0000:0000:h<hash of "<vendor>:<host>">`.
pub fn host_id(vendor: Vendor, host: &str) -> Result<DeviceId> {
    let key = format!("{}:{}", vendor.name(), host.trim().to_ascii_lowercase());
    DeviceId::new(BUS, 0, 0, hashed_net_discriminator(&key))
}

/// The id of a device with a known MAC: `net:0000:0000:<mac12>`.
pub fn mac_id(mac: &str) -> Result<DeviceId> {
    let mac = normalize_mac(mac)
        .ok_or_else(|| Error::invalid_params(format!("invalid MAC address '{mac}'")))?;
    DeviceId::new(BUS, 0, 0, mac)
}

fn same_host(a: &str, b: &str) -> bool {
    strip_host_port(a).eq_ignore_ascii_case(strip_host_port(b))
}

impl LightTable {
    pub(crate) fn from_config(vendor: Vendor, cfg: &NetLightConfig) -> Arc<Self> {
        let table = Arc::new(Self {
            vendor,
            state: Mutex::new(TableState::default()),
        });
        let mut manual = Vec::new();
        for entry in &cfg.device {
            let host = entry.host.trim();
            if host.is_empty() || manual.iter().any(|m: &NetLightCandidate| m.host == host) {
                continue;
            }
            match host_id(vendor, host) {
                Ok(id) => manual.push(NetLightCandidate {
                    vendor,
                    id,
                    host: host.to_owned(),
                    name: entry.name.clone().filter(|n| !n.trim().is_empty()),
                    mac: None,
                    model: None,
                    token: entry
                        .token
                        .as_deref()
                        .map(str::trim)
                        .filter(|t| !t.is_empty())
                        .map(str::to_owned),
                    manual: true,
                    table: Some(Arc::clone(&table)),
                }),
                Err(err) => tracing::warn!(
                    bus = BUS,
                    driver = vendor.name(),
                    host = %host,
                    %err,
                    "skipping invalid configured host"
                ),
            }
        }
        lock(&table.state).manual = manual;
        table
    }

    fn is_duplicate(st: &TableState, mac: &str, host: &str) -> bool {
        st.manual_macs.contains(mac) || st.manual.iter().any(|m| same_host(&m.host, host))
    }

    /// Insert or update a discovered device. Returns `true` if the visible set changed.
    pub(crate) fn upsert(&self, f: Found) -> bool {
        let Some(mac) = normalize_mac(&f.mac) else {
            return false;
        };
        let Ok(id) = DeviceId::new(BUS, 0, 0, mac.clone()) else {
            return false;
        };
        let mut st = lock(&self.state);
        let duplicate = Self::is_duplicate(&st, &mac, &f.host);
        if let Some(existing) = st.discovered.get_mut(&mac) {
            let changed =
                existing.host != f.host || existing.name != f.name || existing.model != f.model;
            existing.host = f.host;
            existing.name = f.name;
            existing.model = f.model;
            return changed && !duplicate;
        }
        st.discovered.insert(
            mac.clone(),
            NetLightCandidate {
                vendor: self.vendor,
                id,
                host: f.host,
                name: f.name,
                mac: Some(mac),
                model: f.model,
                token: None,
                manual: false,
                table: None,
            },
        );
        !duplicate
    }

    /// Configured hosts, then discovered devices that are not one of them.
    pub(crate) fn snapshot(&self) -> Vec<NetLightCandidate> {
        let st = lock(&self.state);
        let mut out = st.manual.clone();
        let mut found: Vec<&NetLightCandidate> = st
            .discovered
            .iter()
            .filter(|(mac, c)| !Self::is_duplicate(&st, mac, &c.host))
            .map(|(_, c)| c)
            .collect();
        found.sort_by(|a, b| a.id.cmp(&b.id));
        out.extend(found.into_iter().cloned());
        out
    }
}

/// Something that keeps a discovery running until dropped.
pub(crate) trait Discovery: Send + Sync {}

impl Discovery for crate::net::mdns::Browse {}

/// Browse `service` over mDNS and add what `extract` accepts to `table`.
fn start_mdns(
    service: &'static str,
    table: Arc<LightTable>,
    notifier: NotifierSlot,
    extract: fn(&mdns_sd::ResolvedService) -> Option<Found>,
) -> Option<Box<dyn Discovery>> {
    let driver = table.vendor.name();
    let browse = crate::net::mdns::browse(service, BUS, driver, move |event| {
        let mdns_sd::ServiceEvent::ServiceResolved(resolved) = event else {
            return;
        };
        match extract(&resolved) {
            Some(found) => {
                tracing::debug!(
                    bus = BUS,
                    driver,
                    host = %found.host,
                    mac = %found.mac,
                    "discovered network light"
                );
                if table.upsert(found) {
                    notify(&notifier);
                }
            }
            None => tracing::debug!(
                bus = BUS,
                driver,
                service = %resolved.get_fullname(),
                "ignoring mDNS service"
            ),
        }
    })?;
    Some(Box::new(browse))
}

struct VendorLights {
    table: Arc<LightTable>,
    _discovery: Option<Box<dyn Discovery>>,
}

/// The network light part of the `net` bus.
pub(crate) struct Lights {
    vendors: Vec<VendorLights>,
}

impl Lights {
    /// Build the tables of the enabled vendors and start discovery for those that want it
    /// and whose driver the gate allows. Nothing is opened for disabled vendors.
    pub(crate) fn new(cfg: &LightsConfig, gate: &DriverGate, notifier: &NotifierSlot) -> Self {
        let mut vendors = Vec::new();
        for (vendor, c) in cfg.sections() {
            if !c.enabled {
                continue;
            }
            let table = LightTable::from_config(vendor, c);
            let discovery =
                if c.discovery && gate.allows_named(vendor.name(), Stability::Experimental) {
                    let n = Arc::clone(notifier);
                    let t = Arc::clone(&table);
                    match vendor {
                        Vendor::Govee => govee::start_discovery(t, n),
                        Vendor::Elgato => start_mdns(elgato::MDNS_SERVICE, t, n, elgato::from_mdns),
                        Vendor::Nanoleaf => {
                            start_mdns(nanoleaf::MDNS_SERVICE, t, n, nanoleaf::from_mdns)
                        }
                        Vendor::Lifx => lifx::start_discovery(t, n),
                        Vendor::Wiz => wiz::start_discovery(t, n),
                        Vendor::Yeelight => yeelight::start_discovery(t, n),
                        Vendor::Kasa => kasa::start_discovery(t, n),
                        Vendor::Twinkly => twinkly::start_discovery(t, n),
                    }
                } else {
                    None
                };
            tracing::info!(
                bus = BUS,
                driver = vendor.name(),
                configured = c.device.len(),
                discovery = discovery.is_some(),
                "network light driver enabled"
            );
            vendors.push(VendorLights {
                table,
                _discovery: discovery,
            });
        }
        Self { vendors }
    }

    pub(crate) fn scan(&self) -> Vec<Candidate> {
        self.vendors
            .iter()
            .flat_map(|v| v.table.snapshot())
            .map(Candidate::NetLight)
            .collect()
    }
}

/// Sliding-window limit: at most `max` commands in any `window`.
#[derive(Debug)]
pub(crate) struct RateLimiter {
    max: usize,
    window: Duration,
    sent: VecDeque<Instant>,
}

impl RateLimiter {
    pub(crate) fn new(max: usize, window: Duration) -> Self {
        Self {
            max,
            window,
            sent: VecDeque::new(),
        }
    }

    /// Take `n` slots at `now`, or none if that would exceed the limit.
    pub(crate) fn try_take(&mut self, n: usize, now: Instant) -> bool {
        while self
            .sent
            .front()
            .is_some_and(|t| now.saturating_duration_since(*t) >= self.window)
        {
            self.sent.pop_front();
        }
        if self.sent.len() + n > self.max {
            return false;
        }
        self.sent.extend(std::iter::repeat_n(now, n));
        true
    }
}

/// Ten commands per second (Govee and Elgato).
pub(crate) fn ten_per_second() -> RateLimiter {
    RateLimiter::new(10, Duration::from_secs(1))
}

/// Detector of one network light vendor.
pub(crate) struct LightDetector(Vendor);

impl LightDetector {
    fn candidate<'a>(&self, c: &'a Candidate) -> Option<&'a NetLightCandidate> {
        #[allow(unreachable_patterns)]
        match c {
            Candidate::NetLight(nc) if nc.vendor == self.0 => Some(nc),
            _ => None,
        }
    }
}

impl Detector for LightDetector {
    fn name(&self) -> &'static str {
        self.0.name()
    }

    fn stability(&self) -> Stability {
        Stability::Experimental
    }

    fn matches(&self, c: &Candidate) -> bool {
        self.candidate(c).is_some()
    }

    /// Discovery for a vendor starts with the bus.
    fn needs_restart(&self) -> bool {
        true
    }

    fn identify(&self, c: &Candidate) -> Option<DeviceId> {
        self.candidate(c).map(|nc| nc.id.clone())
    }

    fn open(&self, c: &Candidate) -> Result<Box<dyn Device>> {
        let nc = self
            .candidate(c)
            .ok_or_else(|| Error::internal(format!("{}: wrong candidate", self.0.name())))?;
        match self.0 {
            Vendor::Govee => Ok(Box::new(govee::GoveeDevice::open(nc)?)),
            Vendor::Elgato => Ok(Box::new(elgato::ElgatoDevice::open(
                nc,
                Arc::new(http::UreqJsonHttp::new()),
            )?)),
            Vendor::Nanoleaf => Ok(Box::new(nanoleaf::NanoleafDevice::open(
                nc,
                Arc::new(http::UreqJsonHttp::new()),
            )?)),
            Vendor::Lifx => Ok(Box::new(lifx::LifxDevice::open(nc)?)),
            Vendor::Wiz => Ok(Box::new(wiz::WizDevice::open(nc)?)),
            Vendor::Yeelight => Ok(Box::new(yeelight::YeelightDevice::open(nc)?)),
            Vendor::Kasa => Ok(Box::new(kasa::KasaDevice::open(nc)?)),
            Vendor::Twinkly => Ok(Box::new(twinkly::TwinklyDevice::open(
                nc,
                Arc::new(twinkly::UreqTwinklyHttp::new()),
            )?)),
        }
    }
}

pub(crate) static GOVEE_DETECTOR: LightDetector = LightDetector(Vendor::Govee);
pub(crate) static ELGATO_DETECTOR: LightDetector = LightDetector(Vendor::Elgato);
pub(crate) static NANOLEAF_DETECTOR: LightDetector = LightDetector(Vendor::Nanoleaf);
pub(crate) static LIFX_DETECTOR: LightDetector = LightDetector(Vendor::Lifx);
pub(crate) static WIZ_DETECTOR: LightDetector = LightDetector(Vendor::Wiz);
pub(crate) static YEELIGHT_DETECTOR: LightDetector = LightDetector(Vendor::Yeelight);
pub(crate) static KASA_DETECTOR: LightDetector = LightDetector(Vendor::Kasa);
pub(crate) static TWINKLY_DETECTOR: LightDetector = LightDetector(Vendor::Twinkly);

/// Name of the device: configured name, else the device's own name, else `fallback`.
pub(crate) fn pick_name(c: &NetLightCandidate, own: Option<&str>, fallback: &str) -> String {
    c.name
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .or_else(|| own.map(str::trim).filter(|n| !n.is_empty()))
        .map_or_else(|| fallback.to_owned(), str::to_owned)
}

/// `device_io` with reason `offline` for an unreachable light.
pub(crate) fn offline(vendor: Vendor, host: &str, detail: impl std::fmt::Display) -> Error {
    let v = vendor.name();
    Error::device_io(format!("{v} light at {host} is not reachable: {detail}"))
        .with_reason(orlum_core::reason::OFFLINE)
        .with_hint(format!(
            "The {v} light at {host} is not reachable; check power and network."
        ))
}

/// Resolve `host` (an optional `:port` is ignored) to an address on `port`, IPv4 first.
pub(crate) fn resolve(vendor: Vendor, host: &str, port: u16) -> Result<std::net::SocketAddr> {
    use std::net::ToSocketAddrs;
    let addrs: Vec<std::net::SocketAddr> = (strip_host_port(host), port)
        .to_socket_addrs()
        .map_err(|e| offline(vendor, host, e))?
        .collect();
    addrs
        .iter()
        .copied()
        .find(std::net::SocketAddr::is_ipv4)
        .or_else(|| addrs.first().copied())
        .ok_or_else(|| offline(vendor, host, "no addresses resolved"))
}
