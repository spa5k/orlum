// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! The engine side of the hub: the four `bridge.*` methods, applying [`Effects`], the
//! background `sdk` rescan and the hub's ticker thread.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use lightsmith_core::{DeviceId, DeviceStatus, Error, ErrorCode, Result, StatusInfo};
use lightsmith_drivers::sdk::BUS;
use lightsmith_drivers::{Bus, DriverGate};
use lightsmith_proto::bridge::{
    BridgeAttachParams, BridgeAttachResult, BridgeConfigParams, BridgeConfigResult,
    BridgePollParams, BridgePollResult, BridgeStatusResult,
};
use lightsmith_proto::types::{ClientInfo, Notification, Warning, capabilities};

use super::bus::SdkBus;
use super::hub::{ANSWER_BUDGET, ConsoleOracle, Effects, Hub, HubConfig, SystemClock};
use super::ownership::NativeDev;
use crate::config::EngineConfig;
use crate::engine::{Engine, HostMode, WAIT_SCAN_BOUND};
use crate::events::lock;

/// How often the hub checks staleness, the console session and the R3 timers.
const TICK: Duration = Duration::from_millis(200);

/// Build the hub; outside standalone mode also add the `sdk` bus and the `bridges`
/// capability. Called once from `Engine::new`.
pub(crate) fn setup(
    mode: HostMode,
    instance: bool,
    config: &EngineConfig,
    gate: &DriverGate,
    buses: &mut Vec<Box<dyn Bus>>,
    caps: &mut Vec<String>,
) -> Arc<Hub> {
    let hub = Hub::new(HubConfig {
        console: if mode == HostMode::Service {
            console()
        } else {
            None
        },
        loopback: instance,
        gate: gate.clone(),
        prefs: config.bridges.clone(),
        budget: ANSWER_BUDGET,
        clock: Arc::new(SystemClock),
    });
    if mode != HostMode::Standalone {
        buses.push(Box::new(SdkBus {
            hub: Arc::clone(&hub),
            gate: gate.clone(),
        }));
        caps.push(capabilities::BRIDGES.to_owned());
    }
    hub
}

#[cfg(windows)]
fn console() -> Option<Box<dyn ConsoleOracle>> {
    Some(Box::new(super::console::WtsConsole))
}

#[cfg(not(windows))]
fn console() -> Option<Box<dyn ConsoleOracle>> {
    None
}

impl Engine {
    fn bridges_supported(&self) -> Result<()> {
        if self.mode == HostMode::Standalone {
            Err(
                Error::unsupported("bridges need the Lightsmith service or `lightsmithd run`")
                    .with_hint("`lightsmith --standalone` does not support SDK bridges."),
            )
        } else {
            Ok(())
        }
    }

    pub(crate) fn bridge_config(&self, p: &BridgeConfigParams) -> Result<BridgeConfigResult> {
        self.bridges_supported()?;
        self.bridge.config(p)
    }

    pub(crate) fn bridge_attach(
        &self,
        client: &ClientInfo,
        p: &BridgeAttachParams,
    ) -> Result<BridgeAttachResult> {
        self.bridges_supported()?;
        let (result, fx) = self.bridge.attach(client.connection, p)?;
        self.bridge_apply(fx);
        Ok(result)
    }

    pub(crate) fn bridge_poll(
        &self,
        client: &ClientInfo,
        p: &BridgePollParams,
    ) -> Result<BridgePollResult> {
        self.bridges_supported()?;
        let fx = self
            .bridge
            .poll_results(client.connection, p.results.as_deref().unwrap_or_default())?;
        self.bridge_apply(fx);
        self.bridge.poll_wait(client.connection, p.wait_ms)
    }

    pub(crate) fn bridge_status(&self) -> Result<BridgeStatusResult> {
        self.bridges_supported()?;
        Ok(self.bridge.status())
    }

    /// `bridge_host_missing`, outside standalone mode.
    pub(crate) fn bridge_warning(&self) -> Option<Warning> {
        if self.mode == HostMode::Standalone {
            None
        } else {
            self.bridge.warning()
        }
    }

    /// The `busy` hint naming `prefer = "bridge"` (design D4).
    pub(crate) fn bridge_busy_hint(&self, id: &DeviceId) -> Option<String> {
        if self.mode == HostMode::Standalone {
            None
        } else {
            self.bridge.busy_hint(id)
        }
    }

    /// The session guard of a connection dropped.
    pub(crate) fn bridge_connection_closed(&self, connection: u64) {
        if connection != 0 {
            let fx = self.bridge.connection_closed(connection);
            self.bridge_apply(fx);
        }
    }

    /// A native device was published or removed: ownership may change.
    pub(crate) fn bridge_native_changed(&self, id: &DeviceId) {
        if id.bus() != BUS && self.bridge.concerns(id) {
            self.request_sdk_rescan();
        }
    }

    /// Devices of the other buses for the ownership rules. A device that has never opened
    /// (still opening, `busy`, `access_denied`) has no known kind and counts for every group.
    fn bridge_natives(&self) -> Vec<NativeDev> {
        let mut natives: Vec<NativeDev> = self
            .read_devices()
            .values()
            .filter(|d| d.bus != BUS)
            .map(|d| NativeDev {
                id: d.id.clone(),
                kind: d.opened_once.load(Ordering::SeqCst).then(|| d.info().kind),
            })
            .collect();
        let opening: Vec<DeviceId> = lock(&self.scan)
            .opening
            .iter()
            .filter(|id| id.bus() != BUS)
            .cloned()
            .collect();
        for id in opening {
            if !natives.iter().any(|n| n.id == id) {
                natives.push(NativeDev { id, kind: None });
            }
        }
        natives
    }

    /// Carry out what the hub asked for. Never called with the hub lock held.
    pub(crate) fn bridge_apply(&self, fx: Effects) {
        for (id, err) in fx.link_lost {
            let shared = self.read_devices().get(&id).cloned();
            if let Some(d) = shared {
                d.link_lost(err);
            }
        }
        for (id, message) in fx.results {
            let Some(d) = self.read_devices().get(&id).cloned() else {
                continue;
            };
            match message {
                Some(m) => {
                    if d.set_status(StatusInfo::new(DeviceStatus::Error).with_hint(m.clone())) {
                        tracing::warn!(device_id = %id, bus = d.bus, driver = d.driver, error = %m, "bridge host reports a failed frame");
                        self.events.publish(Notification::DeviceChanged {
                            device: d.summary(),
                        });
                        self.events.publish(Notification::DeviceError {
                            id: id.clone(),
                            code: ErrorCode::DeviceIo,
                            message: m,
                        });
                    }
                }
                None => {
                    if d.status().status == DeviceStatus::Error && d.set_status(StatusInfo::ok()) {
                        self.events.publish(Notification::DeviceChanged {
                            device: d.summary(),
                        });
                    }
                }
            }
        }
        if fx.remove_native {
            let ids: Vec<DeviceId> = self
                .read_devices()
                .keys()
                .filter(|id| self.bridge.blocks_native(id))
                .cloned()
                .collect();
            for id in ids {
                tracing::info!(device_id = %id, "native device handed to its SDK bridge");
                self.remove_device(&id);
            }
        }
        if fx.rescan_all {
            self.request_background_rescan();
        } else if fx.rescan_sdk {
            self.request_sdk_rescan();
        }
    }

    /// Scan only the `sdk` bus on a background thread. Coalesces like the full rescan.
    pub(crate) fn request_sdk_rescan(&self) {
        if self.is_shutting_down() || !self.started_flag.load(Ordering::SeqCst) {
            return;
        }
        let prev = self
            .bridge
            .rescan
            .try_update(Ordering::SeqCst, Ordering::SeqCst, |s| Some((s + 1).min(2)))
            .unwrap_or(2);
        if prev != 0 {
            return;
        }
        let Some(me) = self.me.upgrade() else {
            self.bridge.rescan.store(0, Ordering::SeqCst);
            return;
        };
        let spawn = std::thread::Builder::new()
            .name("lightsmith-sdk-rescan".to_owned())
            .spawn(move || {
                loop {
                    if !me.is_shutting_down() {
                        // Let the initial scan publish first so nothing is opened twice.
                        if !lock(&me.scan).initial_done {
                            me.wait_scan(WAIT_SCAN_BOUND);
                        }
                        let _guard = lock(&me.rescan_lock);
                        me.scan_buses(None, Some(BUS));
                    }
                    if me.bridge.rescan.fetch_sub(1, Ordering::SeqCst) <= 1 {
                        break;
                    }
                }
            });
        if let Err(e) = spawn {
            tracing::error!(error = %e, "failed to spawn the sdk rescan thread");
            self.bridge.rescan.store(0, Ordering::SeqCst);
        }
    }

    /// Give the hub the native device list and start its ticker. Called from `start`.
    pub(crate) fn start_bridge(&self) {
        if self.mode == HostMode::Standalone {
            return;
        }
        let weak = self.me.clone();
        self.bridge.set_natives(Box::new(move || {
            weak.upgrade()
                .map(|e| e.bridge_natives())
                .unwrap_or_default()
        }));
        let weak = self.me.clone();
        let spawn = std::thread::Builder::new()
            .name("lightsmith-bridge".to_owned())
            .spawn(move || {
                loop {
                    std::thread::sleep(TICK);
                    let Some(engine) = weak.upgrade() else {
                        return;
                    };
                    if engine.is_shutting_down() {
                        return;
                    }
                    let fx = engine.bridge.tick();
                    engine.bridge_apply(fx);
                }
            });
        if let Err(e) = spawn {
            tracing::error!(error = %e, "failed to spawn the bridge ticker");
        }
    }
}

#[cfg(test)]
mod tests;
