// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! OpenRGB bridge: drives the controllers of a user-run OpenRGB SDK server (design D7).
//!
//! The `openrgb` bus connects at scan time and keeps one connection shared by its devices
//! behind a mutex. A dead connection is dropped; devices then report `device_io` with reason
//! `offline` and the next scan reconnects. A timer thread asks the engine to rescan every
//! 30 s while the bus exists.

pub mod client;
pub mod proto;
#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use lightsmith_core::{
    Caps, DeviceId, DeviceInfo, DeviceKind, Error, LedPos, ModeInfo, ModeParams, ModeSettings,
    OutputFormat, Result, Zone, hashed_net_discriminator,
};
use serde::{Deserialize, Serialize};

use self::client::{Client, offline};
use self::proto::{ControllerData, MATRIX_NO_LED, zone_type};
use crate::{Bus, Candidate, Detector, Device, DriverGate, Frame, Stability, check_frame_len};

/// Bus and driver name.
pub const NAME: &str = "openrgb";
/// Minimum interval between frames sent to one controller.
pub const MIN_FRAME_INTERVAL: Duration = Duration::from_millis(33);
/// How often the bus asks the engine to rescan.
pub const RESCAN_INTERVAL: Duration = Duration::from_secs(30);

/// `[openrgb]` section of config.toml.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct OpenRgbConfig {
    /// Connect to an OpenRGB SDK server (default `false`).
    pub enabled: bool,
    /// Server host (default `127.0.0.1`).
    pub host: String,
    /// Server port (default `6742`).
    pub port: u16,
}

impl Default for OpenRgbConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            host: "127.0.0.1".to_owned(),
            port: proto::DEFAULT_PORT,
        }
    }
}

type Notifier = Arc<dyn Fn() + Send + Sync>;
type NotifierSlot = Arc<Mutex<Option<Notifier>>>;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[derive(Default)]
struct LinkState {
    client: Option<Client>,
    /// Bumped whenever the connection is replaced or the server's list changed, so devices
    /// holding an older value stop using their controller index.
    generation: u64,
}

/// The bus's connection, shared by its devices.
pub(crate) struct Link {
    host: String,
    port: u16,
    timeout: Duration,
    state: Mutex<LinkState>,
    notifier: NotifierSlot,
}

impl std::fmt::Debug for Link {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Link")
            .field("host", &self.host)
            .field("port", &self.port)
            .finish()
    }
}

/// One controller listing: generation it belongs to, then `(index, id, data)` per controller.
type Listing = (u64, Vec<(u32, DeviceId, ControllerData)>);

impl Link {
    fn drop_client(st: &mut LinkState) {
        if st.client.take().is_some() {
            st.generation += 1;
        }
    }

    /// Connect if needed and read every controller.
    fn list(&self) -> Result<Listing> {
        let mut changed = false;
        let result = {
            let mut st = lock(&self.state);
            self.list_locked(&mut st, &mut changed)
        };
        if changed && let Some(cb) = lock(&self.notifier).clone() {
            cb();
        }
        result
    }

    fn list_locked(&self, st: &mut LinkState, changed: &mut bool) -> Result<Listing> {
        if st.client.is_none() {
            let c = Client::connect_with(&self.host, self.port, self.timeout)?;
            tracing::info!(
                bus = NAME,
                driver = NAME,
                host = %self.host,
                port = self.port,
                version = c.version(),
                "connected to OpenRGB SDK server"
            );
            st.client = Some(c);
            st.generation += 1;
        }
        let mut last = Vec::new();
        for _ in 0..3 {
            let Some(client) = st.client.as_mut() else {
                break;
            };
            let read = (|| {
                let n = client.controller_count()?;
                let mut out = Vec::with_capacity(n as usize);
                for i in 0..n {
                    out.push((i, client.controller_data(i)?));
                }
                Ok::<_, Error>(out)
            })();
            match read {
                Err(e) => {
                    Self::drop_client(st);
                    return Err(e);
                }
                Ok(list) => {
                    let updated = client.take_list_updated();
                    last = list;
                    if !updated {
                        break;
                    }
                    // The list changed under us: indices held by devices may be stale.
                    st.generation += 1;
                    *changed = true;
                }
            }
        }
        let ids = assign_ids(&self.host, self.port, last.iter().map(|(_, c)| c));
        let listing = last
            .into_iter()
            .zip(ids)
            .filter_map(|((i, c), id)| id.map(|id| (i, id, c)))
            .collect();
        Ok((st.generation, listing))
    }
}

/// Device ids for a controller list: `openrgb:0000:0000:h<hash>` over host, port, name,
/// serial and location; identical controllers get `#2`, `#3`, ... in list order.
fn assign_ids<'a>(
    host: &str,
    port: u16,
    controllers: impl Iterator<Item = &'a ControllerData>,
) -> Vec<Option<DeviceId>> {
    let mut seen: HashMap<String, u32> = HashMap::new();
    controllers
        .map(|c| {
            let key = format!(
                "{}\n{port}\n{}\n{}\n{}",
                host.trim().to_ascii_lowercase(),
                c.name,
                c.serial,
                c.location
            );
            let disc = hashed_net_discriminator(&key);
            let n = seen.entry(disc.clone()).or_insert(0);
            *n += 1;
            let ordinal = (*n >= 2).then_some(*n);
            DeviceId::new_with_ordinal(NAME, 0, 0, disc, ordinal).ok()
        })
        .collect()
}

/// Whether Lightsmith drives this controller itself (spec "No double ownership").
fn natively_driven(c: &ControllerData, gate: &DriverGate) -> bool {
    #[cfg(feature = "hid")]
    {
        if !gate.allows(&crate::hid::msi_mysticlight::DETECTOR) {
            return false;
        }
        let location = c.location.to_ascii_uppercase();
        let name = c.name.to_ascii_lowercase();
        location.contains("VID_0DB0&PID_0076")
            || (name.contains("msi") && name.contains("mystic light"))
    }
    #[cfg(not(feature = "hid"))]
    {
        let _ = (c, gate);
        false
    }
}

/// One controller on an OpenRGB server.
#[derive(Debug, Clone)]
pub struct OpenRgbCandidate {
    pub id: DeviceId,
    /// Controller index on the server at scan time.
    pub index: u32,
    pub name: String,
    pub(crate) controller: Arc<ControllerData>,
    pub(crate) generation: u64,
    pub(crate) link: Arc<Link>,
}

impl OpenRgbCandidate {
    /// Human-readable candidate location string.
    pub fn label(&self) -> String {
        format!(
            "openrgb://{}:{}/{} ({})",
            self.link.host, self.link.port, self.index, self.name
        )
    }
}

struct OpenRgbDetector;

impl Detector for OpenRgbDetector {
    fn name(&self) -> &'static str {
        NAME
    }

    fn stability(&self) -> Stability {
        Stability::Experimental
    }

    fn matches(&self, c: &Candidate) -> bool {
        matches!(c, Candidate::OpenRgb(_))
    }

    fn identify(&self, c: &Candidate) -> Option<DeviceId> {
        #[allow(unreachable_patterns)]
        match c {
            Candidate::OpenRgb(oc) => Some(oc.id.clone()),
            _ => None,
        }
    }

    fn open(&self, c: &Candidate) -> Result<Box<dyn Device>> {
        #[allow(unreachable_patterns)]
        let oc = match c {
            Candidate::OpenRgb(oc) => oc,
            _ => return Err(Error::internal("openrgb: not an OpenRGB candidate")),
        };
        Ok(Box::new(OpenRgbDevice::open(oc)?))
    }
}

static OPENRGB_DETECTOR: OpenRgbDetector = OpenRgbDetector;

/// Detector table of the `openrgb` bus.
pub static OPENRGB_DETECTORS: &[&dyn Detector] = &[&OPENRGB_DETECTOR];

/// The `openrgb` bus.
pub struct OpenRgbBus {
    link: Arc<Link>,
    gate: DriverGate,
    reachable: AtomicBool,
    _timer: Option<Sender<()>>,
}

impl OpenRgbBus {
    /// Build the bus for `cfg` (whether enabled is the caller's decision). `gate` is the
    /// configured driver gate, used to skip controllers a native driver owns.
    pub fn new(cfg: &OpenRgbConfig, gate: DriverGate) -> Self {
        Self::with_timing(cfg, gate, client::IO_TIMEOUT, RESCAN_INTERVAL)
    }

    pub(crate) fn with_timing(
        cfg: &OpenRgbConfig,
        gate: DriverGate,
        timeout: Duration,
        rescan: Duration,
    ) -> Self {
        let notifier: NotifierSlot = Arc::new(Mutex::new(None));
        let link = Arc::new(Link {
            host: cfg.host.trim().to_owned(),
            port: cfg.port,
            timeout,
            state: Mutex::new(LinkState::default()),
            notifier: Arc::clone(&notifier),
        });
        Self {
            link,
            gate,
            reachable: AtomicBool::new(true),
            _timer: start_timer(notifier, rescan),
        }
    }
}

/// Call the change notifier every `every` until the returned sender is dropped.
fn start_timer(notifier: NotifierSlot, every: Duration) -> Option<Sender<()>> {
    let (tx, rx) = mpsc::channel::<()>();
    let spawned = std::thread::Builder::new()
        .name("lightsmith-openrgb-rescan".to_owned())
        .spawn(move || {
            // A message or a dropped sender stops the timer.
            while let Err(RecvTimeoutError::Timeout) = rx.recv_timeout(every) {
                if let Some(cb) = lock(&notifier).clone() {
                    cb();
                }
            }
        });
    match spawned {
        Ok(_) => Some(tx),
        Err(e) => {
            tracing::warn!(bus = NAME, driver = NAME, error = %e, "failed to spawn OpenRGB rescan timer");
            None
        }
    }
}

impl Bus for OpenRgbBus {
    fn name(&self) -> &'static str {
        NAME
    }

    fn scan(&self) -> Result<Vec<Candidate>> {
        let (generation, list) = match self.link.list() {
            Ok(l) => l,
            Err(e) => {
                if self.reachable.swap(false, Ordering::SeqCst) {
                    tracing::info!(
                        bus = NAME,
                        driver = NAME,
                        host = %self.link.host,
                        port = self.link.port,
                        error = %e,
                        "OpenRGB SDK server not reachable; no OpenRGB devices"
                    );
                } else {
                    tracing::debug!(bus = NAME, driver = NAME, error = %e, "OpenRGB SDK server not reachable");
                }
                return Ok(Vec::new());
            }
        };
        self.reachable.store(true, Ordering::SeqCst);
        let mut out = Vec::with_capacity(list.len());
        for (index, id, c) in list {
            if natively_driven(&c, &self.gate) {
                tracing::info!(
                    device_id = %id,
                    bus = NAME,
                    driver = NAME,
                    controller = %c.name,
                    "skipping OpenRGB controller that Lightsmith drives natively"
                );
                continue;
            }
            out.push(Candidate::OpenRgb(OpenRgbCandidate {
                id,
                index,
                name: c.name.clone(),
                controller: Arc::new(c),
                generation,
                link: Arc::clone(&self.link),
            }));
        }
        Ok(out)
    }

    fn detectors(&self) -> &'static [&'static dyn Detector] {
        OPENRGB_DETECTORS
    }

    fn gate(&self) -> &DriverGate {
        &self.gate
    }

    fn set_change_notifier(&self, notify: Arc<dyn Fn() + Send + Sync>) {
        *lock(&self.link.notifier) = Some(notify);
    }
}

/// Build the `openrgb` bus.
pub fn bus(cfg: &OpenRgbConfig, gate: DriverGate) -> Box<dyn Bus> {
    Box::new(OpenRgbBus::new(cfg, gate))
}

/// Map an OpenRGB `device_type` to a device kind.
pub fn kind_from_type(t: i32) -> DeviceKind {
    match t {
        0 => DeviceKind::Motherboard,
        1 => DeviceKind::Dram,
        2 => DeviceKind::Gpu,
        3 => DeviceKind::Cooler,
        4 => DeviceKind::LedStrip,
        5 => DeviceKind::Keyboard,
        6 => DeviceKind::Mouse,
        7 => DeviceKind::Mousepad,
        8 => DeviceKind::Headset,
        11 => DeviceKind::Light,
        12 => DeviceKind::Speaker,
        16 => DeviceKind::Microphone,
        _ => DeviceKind::Other,
    }
}

/// Build the zones of a controller. Zones with no LEDs are skipped.
fn build_zones(c: &ControllerData) -> Result<Vec<Zone>> {
    let total: usize = c.zones.iter().map(|z| z.leds_count as usize).sum();
    if total != c.leds.len() {
        return Err(Error::device_io(format!(
            "OpenRGB controller '{}' lists {} LEDs but its zones hold {total}",
            c.name,
            c.leds.len()
        )));
    }
    let mut zones = Vec::with_capacity(c.zones.len());
    let mut names: HashMap<String, u32> = HashMap::new();
    let mut offset = 0usize;
    for (zi, z) in c.zones.iter().enumerate() {
        let count = z.leds_count as usize;
        let leds = &c.leds[offset..offset + count];
        offset += count;
        if count == 0 {
            continue;
        }
        let base = if z.name.trim().is_empty() {
            format!("Zone {}", zi + 1)
        } else {
            z.name.trim().to_owned()
        };
        let n = names.entry(base.clone()).or_insert(0);
        *n += 1;
        let name = if *n >= 2 { format!("{base} {n}") } else { base };
        let led_names: Vec<String> = leds
            .iter()
            .enumerate()
            .map(|(i, l)| {
                if l.name.trim().is_empty() {
                    format!("{name} {i}")
                } else {
                    l.name.clone()
                }
            })
            .collect();

        let matrix = (z.zone_type == zone_type::MATRIX)
            .then_some(z.matrix.as_ref())
            .flatten()
            .and_then(|m| {
                let cells = m
                    .cells
                    .iter()
                    .map(|&v| (v != MATRIX_NO_LED).then_some(v as usize))
                    .collect();
                Zone::matrix(
                    name.clone(),
                    m.width as usize,
                    m.height as usize,
                    cells,
                    led_names.clone(),
                )
                .ok()
            });
        let zone = match matrix {
            Some(zone) => zone,
            None if z.zone_type == zone_type::SINGLE && count == 1 => Zone::single(name)?,
            None => Zone::linear_at(
                name,
                led_names
                    .into_iter()
                    .enumerate()
                    .map(|(i, n)| {
                        (
                            n,
                            LedPos {
                                x: i as f32,
                                y: 0.0,
                            },
                        )
                    })
                    .collect(),
            )?,
        };
        zones.push(zone);
    }
    Ok(zones)
}

/// Build the device description of a controller.
fn build_info(id: &DeviceId, link: &Link, index: u32, c: &ControllerData) -> Result<DeviceInfo> {
    let mut caps = Caps::default();
    caps.direct = true;
    caps.per_led = true;
    caps.output_format = OutputFormat::Rgb;
    let non_empty = |s: &str| (!s.trim().is_empty()).then(|| s.trim().to_owned());
    let info = DeviceInfo {
        id: id.clone(),
        kind: kind_from_type(c.device_type),
        vendor: non_empty(&c.vendor).unwrap_or_else(|| "OpenRGB".to_owned()),
        name: non_empty(&c.name).unwrap_or_else(|| format!("OpenRGB controller {index}")),
        location: format!(
            "openrgb://{}:{}/{index} {}",
            link.host,
            link.port,
            c.location.trim()
        )
        .trim_end()
        .to_owned(),
        serial: non_empty(&c.serial),
        zones: build_zones(c)?,
        modes: vec![ModeInfo::new("Direct", ModeParams::default())],
        caps,
        min_frame_interval: MIN_FRAME_INTERVAL,
        keepalive_interval: None,
        model: non_empty(&c.description),
        firmware_version: non_empty(&c.version),
        properties: Vec::new(),
    };
    info.validate()?;
    Ok(info)
}

/// One OpenRGB controller driven over the bus's shared connection.
pub struct OpenRgbDevice {
    info: DeviceInfo,
    link: Arc<Link>,
    index: u32,
    generation: u64,
    led_count: usize,
    custom_mode_sent: bool,
    closed: bool,
    buf: Vec<[u8; 3]>,
}

impl OpenRgbDevice {
    fn open(c: &OpenRgbCandidate) -> Result<Self> {
        let current = {
            let st = lock(&c.link.state);
            st.client.is_some() && st.generation == c.generation
        };
        let (generation, index, data) = if current {
            (c.generation, c.index, (*c.controller).clone())
        } else {
            // The connection or the list changed since the scan: find the controller again.
            let (generation, list) = c.link.list()?;
            let (index, _, data) =
                list.into_iter()
                    .find(|(_, id, _)| *id == c.id)
                    .ok_or_else(|| {
                        offline(format!(
                            "OpenRGB controller '{}' is no longer listed by the server",
                            c.name
                        ))
                    })?;
            (generation, index, data)
        };
        let info = build_info(&c.id, &c.link, index, &data)?;
        tracing::info!(
            device_id = %info.id,
            bus = NAME,
            driver = NAME,
            index,
            leds = data.leds.len(),
            zones = info.zones.len(),
            "opened OpenRGB controller"
        );
        Ok(Self {
            led_count: data.leds.len(),
            info,
            link: Arc::clone(&c.link),
            index,
            generation,
            custom_mode_sent: false,
            closed: false,
            buf: Vec::new(),
        })
    }

    fn check_open(&self) -> Result<()> {
        if self.closed {
            return Err(Error::device_io(format!(
                "device '{}' is closed",
                self.info.id
            )));
        }
        Ok(())
    }

    fn send_frame(&mut self) -> Result<()> {
        let mut st = lock(&self.link.state);
        if st.generation != self.generation {
            return Err(offline(format!(
                "the OpenRGB connection or controller list changed; device '{}' must reopen",
                self.info.id
            )));
        }
        let Some(client) = st.client.as_mut() else {
            return Err(offline("not connected to the OpenRGB SDK server"));
        };
        let mut res = Ok(());
        if !self.custom_mode_sent {
            res = client.set_custom_mode(self.index);
            if res.is_ok() {
                self.custom_mode_sent = true;
            }
        }
        if res.is_ok() {
            res = client.update_leds(self.index, &self.buf);
        }
        if let Err(e) = res {
            tracing::info!(
                device_id = %self.info.id,
                bus = NAME,
                driver = NAME,
                error = %e,
                "OpenRGB connection lost"
            );
            Link::drop_client(&mut st);
            return Err(e);
        }
        Ok(())
    }
}

impl Device for OpenRgbDevice {
    fn info(&self) -> &DeviceInfo {
        &self.info
    }

    fn set_mode(&mut self, index: usize, settings: &ModeSettings) -> Result<()> {
        self.check_open()?;
        let mode = self.info.modes.get(index).ok_or_else(|| {
            Error::not_found(format!(
                "mode index {index} not found on device '{}'",
                self.info.id
            ))
        })?;
        mode.params.validate(settings)?;
        // "Direct" is the only mode: select it again with the next frame.
        self.custom_mode_sent = false;
        Ok(())
    }

    fn write_frame(&mut self, frame: Frame<'_>) -> Result<()> {
        self.check_open()?;
        check_frame_len(&self.info, &frame)?;
        let Frame::Rgb(colors) = frame else {
            return Err(Error::invalid_params("OpenRGB devices take RGB frames"));
        };
        // Zones with no LEDs are not published, so the frame covers every LED.
        debug_assert_eq!(colors.len(), self.led_count);
        self.buf.clear();
        self.buf.extend(colors.iter().map(|c| [c.r, c.g, c.b]));
        self.send_frame()
    }

    fn close(&mut self) -> Result<()> {
        // Only drop this device's share of the connection; nothing is sent.
        self.closed = true;
        Ok(())
    }
}
