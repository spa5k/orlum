// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (c) 2026 Lightsmith contributors
//! Network bus: WLED controllers over DDP, mDNS discovery and the firewall rule.

pub mod ddp;
pub mod discovery;
#[cfg(windows)]
pub mod firewall;
pub mod http;
pub mod hue;
pub mod lights;
pub mod openrgb;
pub mod wled;

use std::sync::{Arc, Mutex};

use lightsmith_core::{DeviceId, Error, Result};
use serde::{Deserialize, Serialize};

use crate::net::discovery::{MdnsHandle, WledTable, start_mdns};
use crate::net::http::UreqWledHttp;
use crate::net::wled::WledDevice;
use crate::{Bus, Candidate, Detector, Device, DriverGate};

/// One `[[wled.device]]` entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WledDeviceConfig {
    pub host: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub keepalive_ms: Option<u64>,
}

/// `[wled]` section of config.toml.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WledConfig {
    /// mDNS discovery of `_wled._tcp`.
    pub discovery: bool,
    /// Manually configured hosts.
    pub device: Vec<WledDeviceConfig>,
}

impl Default for WledConfig {
    fn default() -> Self {
        Self {
            discovery: true,
            device: Vec::new(),
        }
    }
}

/// One WLED controller (configured or discovered).
#[derive(Debug, Clone)]
pub struct NetCandidate {
    pub id: DeviceId,
    pub host: String,
    pub name: Option<String>,
    pub keepalive_ms: Option<u64>,
    pub mac: Option<String>,
    pub manual: bool,
    pub(crate) table: Option<Arc<WledTable>>,
}

impl NetCandidate {
    /// Human-readable candidate location string.
    pub fn label(&self) -> String {
        self.host.clone()
    }
}

struct WledDetector;

impl Detector for WledDetector {
    fn name(&self) -> &'static str {
        "wled"
    }

    fn matches(&self, c: &Candidate) -> bool {
        matches!(c, Candidate::Net(_))
    }

    fn identify(&self, c: &Candidate) -> Option<DeviceId> {
        #[allow(unreachable_patterns)]
        match c {
            Candidate::Net(nc) => Some(nc.id.clone()),
            _ => None,
        }
    }

    fn open(&self, c: &Candidate) -> Result<Box<dyn Device>> {
        #[allow(unreachable_patterns)]
        let nc = match c {
            Candidate::Net(nc) => nc,
            _ => {
                return Err(Error::unsupported(
                    "WLED detector only opens network candidates",
                ));
            }
        };

        let http = Arc::new(UreqWledHttp::new());
        let dev = WledDevice::open(nc, http)?;
        Ok(Box::new(dev))
    }
}

static WLED_DETECTOR: WledDetector = WledDetector;

/// Detector table of the network bus.
pub static NET_DETECTORS: &[&dyn Detector] = &[
    &WLED_DETECTOR,
    &lights::GOVEE_DETECTOR,
    &lights::ELGATO_DETECTOR,
    &lights::NANOLEAF_DETECTOR,
    &hue::HUE_DETECTOR,
    &lights::LIFX_DETECTOR,
    &lights::WIZ_DETECTOR,
    &lights::YEELIGHT_DETECTOR,
    &lights::KASA_DETECTOR,
    &lights::TWINKLY_DETECTOR,
];

type ChangeNotifierSlot = Arc<Mutex<Option<Arc<dyn Fn() + Send + Sync>>>>;

struct NetBus {
    table: Arc<WledTable>,
    notifier: ChangeNotifierSlot,
    _mdns: Option<MdnsHandle>,
    lights: lights::Lights,
    hue: Option<hue::HueScan>,
}

impl Bus for NetBus {
    fn name(&self) -> &'static str {
        "net"
    }

    fn scan(&self) -> Result<Vec<Candidate>> {
        let mut out: Vec<Candidate> = self
            .table
            .snapshot()
            .into_iter()
            .map(Candidate::Net)
            .collect();
        out.extend(self.lights.scan());
        if let Some(h) = &self.hue {
            out.extend(h.scan());
        }
        Ok(out)
    }

    fn detectors(&self) -> &'static [&'static dyn Detector] {
        NET_DETECTORS
    }

    fn set_change_notifier(&self, notify: Arc<dyn Fn() + Send + Sync>) {
        if let Ok(mut guard) = self.notifier.lock() {
            *guard = Some(notify);
        }
    }
}

/// Build the WLED network bus.
pub fn bus(cfg: &WledConfig) -> Box<dyn Bus> {
    bus_with_lights(
        Some(cfg),
        &lights::LightsConfig::default(),
        &DriverGate::default(),
    )
}

/// Build the `net` bus: WLED when `wled` is `Some`, plus the enabled network light vendors
/// (discovery only for vendors whose driver `gate` allows).
pub fn bus_with_lights(
    wled: Option<&WledConfig>,
    lights_cfg: &lights::LightsConfig,
    gate: &DriverGate,
) -> Box<dyn Bus> {
    bus_with_hue(wled, lights_cfg, None, gate)
}

/// [`bus_with_lights`] plus Philips Hue bridges when `hue` is `Some` with `enabled = true`.
pub fn bus_with_hue(
    wled: Option<&WledConfig>,
    lights_cfg: &lights::LightsConfig,
    hue_cfg: Option<&hue::HueConfig>,
    gate: &DriverGate,
) -> Box<dyn Bus> {
    let notifier: ChangeNotifierSlot = Arc::new(Mutex::new(None));
    let (table, mdns) = match wled {
        Some(cfg) => {
            let table = WledTable::from_config(cfg);
            let mdns = if cfg.discovery {
                start_mdns(Arc::clone(&table), Arc::clone(&notifier))
            } else {
                None
            };
            (table, mdns)
        }
        None => (WledTable::from_config(&WledConfig::default()), None),
    };
    let lights = lights::Lights::new(lights_cfg, gate, &notifier);
    let hue = hue_cfg.and_then(|c| hue::HueScan::new(c, gate, &notifier));

    Box::new(NetBus {
        table,
        notifier,
        _mdns: mdns,
        lights,
        hue,
    })
}
