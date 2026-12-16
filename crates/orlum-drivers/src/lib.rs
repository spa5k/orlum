// SPDX-License-Identifier: GPL-3.0-or-later
//! Driver contracts (`Device`, `Detector`, `Bus`, `Transport`) and device drivers.

// Portable GPU I2C lighting protocols. The files live under `os/` next to their bus backends,
// but the module is mounted here so it builds and tests on every OS.
#[path = "os/gpu_i2c/mod.rs"]
pub mod gpu_i2c;
#[cfg(feature = "hid")]
pub mod hid;
pub mod i2c;
#[cfg(feature = "net")]
pub mod net;
#[cfg(all(windows, feature = "os-sensors"))]
pub mod os;
#[cfg(feature = "sdk")]
pub mod sdk;
#[cfg(feature = "smbus")]
pub mod smbus;
#[cfg(all(test, any(feature = "net", feature = "sdk")))]
mod test_net;
// Separate `cfg`s: clippy treats only a plain `cfg(test)` as test code.
#[cfg(test)]
#[cfg(feature = "hid")]
mod test_util;
pub mod transport;
#[cfg(feature = "virtual")]
pub mod virt;

use std::collections::BTreeSet;
use std::fmt;
use std::sync::{Arc, PoisonError, RwLock};
use std::time::Duration;

use orlum_core::{
    DeviceId, DeviceInfo, DeviceKind, DeviceStatus, Error, ModeSettings, OutputFormat, ParamValue,
    PropertySpec, Result, Rgb, Rgbw,
};

/// Borrowed device pixel frame in either RGB or RGBW format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Frame<'a> {
    Rgb(&'a [Rgb]),
    Rgbw(&'a [Rgbw]),
}

impl Frame<'_> {
    /// Number of LEDs in this frame.
    pub const fn len(&self) -> usize {
        match self {
            Self::Rgb(slice) => slice.len(),
            Self::Rgbw(slice) => slice.len(),
        }
    }

    /// Returns `true` if the frame contains zero LEDs.
    pub const fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Pixel format of this frame.
    pub const fn format(&self) -> OutputFormat {
        match self {
            Self::Rgb(_) => OutputFormat::Rgb,
            Self::Rgbw(_) => OutputFormat::Rgbw,
        }
    }
}

/// Live lighting device controlled from a single owning worker thread.
pub trait Device: Send {
    /// Static and current structural description of this device.
    fn info(&self) -> &DeviceInfo;

    /// Switch the device to hardware mode `index` with validated `settings`.
    fn set_mode(&mut self, index: usize, settings: &ModeSettings) -> Result<()>;

    /// Stream a direct frame (one color per LED across all zones in zone order).
    fn write_frame(&mut self, frame: Frame<'_>) -> Result<()>;

    /// Resize a resizable linear zone on the device. Defaults to `unsupported`.
    fn resize_zone(&mut self, zone: &str, len: usize) -> Result<()> {
        let _ = (zone, len);
        Err(Error::unsupported(format!(
            "device '{}' does not support zone resizing",
            self.info().id
        )))
    }

    /// Persist current settings to device flash memory. Defaults to `unsupported`.
    fn save_to_flash(&mut self) -> Result<()> {
        Err(Error::unsupported(format!(
            "device '{}' does not support saving to flash",
            self.info().id
        )))
    }

    /// Non-lighting property descriptors (add-device-capabilities design D4). Defaults to
    /// the descriptors in [`Device::info`] (empty for lighting-only devices).
    fn properties(&self) -> Vec<PropertySpec> {
        self.info().properties.clone()
    }

    /// Read the current values of `ids`. Ids the device cannot read right now are left out
    /// of the result (the engine reports them as `unavailable`). Runs on the worker.
    ///
    /// `Ok` means the device is fine, even with nothing to report: an idle wireless mouse or
    /// a headset that is switched off has no reading. Return `Err` only when reading itself
    /// failed; three in a row put the device in `error`.
    fn read_properties(&mut self, ids: &[&str]) -> Result<Vec<(String, ParamValue)>> {
        let _ = ids;
        Ok(Vec::new())
    }

    /// Write already-validated values (the engine checked type, range, step, options and
    /// access against the descriptors). Runs on the worker, ordered with frames and modes.
    /// A driver writes to the device's persistent memory only for properties it declares
    /// with persistence `device` (design D8).
    fn write_properties(&mut self, values: &[(String, ParamValue)]) -> Result<()> {
        let _ = values;
        Err(Error::unsupported(format!(
            "device '{}' has no writable properties",
            self.info().id
        )))
    }

    /// How often volatile properties are polled while a client watches `property.changed`
    /// (the engine applies a 1 s floor). `None`: the device has no volatile properties.
    fn property_poll_interval(&self) -> Option<Duration> {
        None
    }

    /// A hint published with the device's `ok` status, e.g. that its lights need a driver
    /// that is switched off. Defaults to none.
    fn status_hint(&self) -> Option<String> {
        None
    }

    /// Whether something in this device is untested although its driver is verified, e.g. the
    /// lights of a graphics card whose readings are. Defaults to no.
    fn experimental(&self) -> bool {
        false
    }

    /// The [`DriverPart`] that drives this device's lights and whether it is on. With `false`
    /// it is switched off and might light the device if it were on. Defaults to none: the
    /// detector itself is the only driver.
    fn lighting_driver(&self) -> Option<(&'static str, bool)> {
        None
    }

    /// Cleanly close the device handle.
    fn close(&mut self) -> Result<()>;
}

/// Hardware or virtual candidate discovered by a [`Bus`].
#[non_exhaustive]
#[derive(Debug, Clone)]
pub enum Candidate {
    #[cfg(feature = "virtual")]
    Virtual(virt::VirtualCandidate),
    #[cfg(feature = "hid")]
    Hid(hid::HidCandidate),
    #[cfg(feature = "net")]
    Net(net::NetCandidate),
    #[cfg(feature = "net")]
    OpenRgb(net::openrgb::OpenRgbCandidate),
    #[cfg(feature = "net")]
    NetLight(net::lights::NetLightCandidate),
    #[cfg(feature = "net")]
    Hue(net::hue::HueCandidate),
    #[cfg(all(windows, feature = "os-sensors"))]
    Os(os::OsCandidate),
    #[cfg(feature = "smbus")]
    Smbus(smbus::SmbusCandidate),
    #[cfg(feature = "sdk")]
    Sdk(sdk::SdkCandidate),
}

impl Candidate {
    /// The HID candidate inside, if this is one.
    #[cfg(feature = "hid")]
    pub const fn as_hid(&self) -> Option<&hid::HidCandidate> {
        match self {
            Self::Hid(h) => Some(h),
            // Only when another variant is compiled in; a HID-only build has none.
            #[cfg(any(
                feature = "virtual",
                feature = "net",
                feature = "smbus",
                feature = "sdk",
                all(windows, feature = "os-sensors")
            ))]
            _ => None,
        }
    }

    /// The SMBus candidate inside, if this is one.
    #[cfg(feature = "smbus")]
    pub const fn as_smbus(&self) -> Option<&smbus::SmbusCandidate> {
        match self {
            Self::Smbus(s) => Some(s),
            // Only when another variant is compiled in; an SMBus-only build has none.
            #[cfg(any(
                feature = "virtual",
                feature = "hid",
                feature = "net",
                feature = "sdk",
                all(windows, feature = "os-sensors")
            ))]
            _ => None,
        }
    }

    /// The product name the device itself reports during enumeration, if it has one.
    pub fn product_name(&self) -> Option<&str> {
        #[cfg(feature = "hid")]
        {
            self.as_hid()?
                .product
                .as_deref()
                .map(str::trim)
                .filter(|p| !p.is_empty())
        }
        #[cfg(not(feature = "hid"))]
        {
            let _ = self;
            None
        }
    }

    /// Human-readable location string identifying this candidate.
    pub fn label(&self) -> String {
        match self {
            #[cfg(feature = "virtual")]
            Self::Virtual(c) => c.label(),
            #[cfg(feature = "hid")]
            Self::Hid(c) => c.label(),
            #[cfg(feature = "net")]
            Self::Net(c) => c.label(),
            #[cfg(feature = "net")]
            Self::OpenRgb(c) => c.label(),
            #[cfg(feature = "net")]
            Self::NetLight(c) => c.label(),
            #[cfg(feature = "net")]
            Self::Hue(c) => c.label(),
            #[cfg(all(windows, feature = "os-sensors"))]
            Self::Os(c) => c.label(),
            #[cfg(feature = "smbus")]
            Self::Smbus(c) => c.label(),
            #[cfg(feature = "sdk")]
            Self::Sdk(c) => c.label(),
            #[cfg(not(any(
                feature = "virtual",
                feature = "hid",
                feature = "net",
                feature = "smbus",
                feature = "sdk"
            )))]
            _ => match *self {},
        }
    }
}

/// How far a driver has been confirmed on real hardware (openspec change
/// add-broad-device-support, design D1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Stability {
    /// Confirmed on real hardware by a maintainer or the owner. On by default.
    Verified,
    /// Written from protocol notes only. On by default, and marked experimental
    /// in every client.
    Experimental,
}

/// Which drivers may open devices (the `[drivers]` section of config.toml).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DriverGate {
    /// Allow every experimental driver. A driver that is verified or enabled by name goes
    /// before one that is on only because of this.
    pub experimental: bool,
    /// Experimental drivers allowed by name.
    pub enable: BTreeSet<String>,
    /// Drivers never used, verified ones included. Wins over `enable`.
    pub disable: BTreeSet<String>,
}

impl DriverGate {
    /// A gate that allows every driver (tests and tools that pick drivers themselves).
    pub fn allow_all() -> Self {
        Self {
            experimental: true,
            ..Self::default()
        }
    }

    /// Whether a driver with this name and stability may open devices.
    pub fn allows_named(&self, name: &str, stability: Stability) -> bool {
        if self.disable.contains(name) {
            return false;
        }
        match stability {
            Stability::Verified => true,
            Stability::Experimental => self.experimental || self.enable.contains(name),
        }
    }

    /// Whether the driver is on for another reason than the default for experimental ones.
    fn chosen(&self, name: &str, stability: Stability) -> bool {
        stability == Stability::Verified || self.enable.contains(name)
    }

    /// Whether `detector` is allowed and goes before drivers that are on only by default.
    pub fn prefers(&self, detector: &dyn Detector) -> bool {
        self.allows(detector) && self.chosen(detector.name(), detector.stability())
    }

    /// Whether `detector` may open devices.
    pub fn allows(&self, detector: &dyn Detector) -> bool {
        let name = detector.name();
        self.allows_named(name, detector.stability())
    }
}

/// A [`DriverGate`] that can be replaced while the buses run (runtime-device-packs D1).
/// Clones share the gate: the engine keeps one and every bus reads the current value.
#[derive(Debug, Clone, Default)]
pub struct LiveGate(Arc<RwLock<Arc<DriverGate>>>);

impl LiveGate {
    /// A gate that starts as `gate`.
    pub fn new(gate: DriverGate) -> Self {
        Self(Arc::new(RwLock::new(Arc::new(gate))))
    }

    /// The gate as it is now.
    pub fn get(&self) -> Arc<DriverGate> {
        Arc::clone(&self.0.read().unwrap_or_else(PoisonError::into_inner))
    }

    /// Replace the gate. Devices that are already open keep running until the next scan
    /// compares their claim with the new gate.
    pub fn set(&self, gate: DriverGate) {
        *self.0.write().unwrap_or_else(PoisonError::into_inner) = Arc::new(gate);
    }
}

/// The error a device is published with when only a switched-off driver claims it. Nothing
/// was opened or written.
pub fn gated_error(detector: &dyn Detector, id: Option<&DeviceId>) -> Error {
    let name = detector.name();
    let what = id.map_or_else(|| "this device".to_owned(), |id| format!("device '{id}'"));
    let (why, how) = match detector.stability() {
        Stability::Experimental => (
            format!("the driver '{name}' for {what} is experimental and switched off"),
            format!(
                "The '{name}' driver has not been tested on real hardware. To try it, run `orlum driver enable {name}` as administrator. Nothing was sent to the device."
            ),
        ),
        Stability::Verified => (
            format!("the driver '{name}' for {what} is disabled"),
            format!(
                "The '{name}' driver was switched off. To use this device, run `orlum driver enable {name}` as administrator."
            ),
        ),
    };
    Error::unsupported(why)
        .with_reason(orlum_core::reason::EXPERIMENTAL_DISABLED)
        .with_hint(how)
}

/// Matches bus candidates and opens live [`Device`] instances.
pub trait Detector: Sync {
    /// Stable driver/detector name.
    fn name(&self) -> &'static str;

    /// How far this driver has been confirmed on hardware. Experimental drivers open devices
    /// only when the bus's [`DriverGate`] allows them.
    fn stability(&self) -> Stability {
        Stability::Verified
    }

    /// Cheap check whether this detector claims `c`.
    fn matches(&self, c: &Candidate) -> bool;

    /// Optional provisional [`DeviceId`] computed from enumeration data alone,
    /// used to publish a device with a non-`ok` status if opening fails.
    fn identify(&self, c: &Candidate) -> Option<DeviceId> {
        let _ = c;
        None
    }

    /// Open `c` and return a live device handle.
    fn open(&self, c: &Candidate) -> Result<Box<dyn Device>>;

    /// The real description of `c` to publish when its first open fails with a classified
    /// error (for example a bridge device whose host is away: `offline` with its zones).
    /// `None` (the default) publishes a synthesized description without zones.
    fn offline_info(&self, c: &Candidate) -> Option<DeviceInfo> {
        let _ = c;
        None
    }

    /// The kind of `c` known from enumeration alone (for example from a device pack), before
    /// any open. The SDK bridge ownership rules use it for a device that has not opened yet.
    /// The default takes it from [`Detector::offline_info`].
    fn known_kind(&self, c: &Candidate) -> Option<DeviceKind> {
        self.offline_info(c).map(|i| i.kind)
    }

    /// What else decides how this detector opens `c`: an opaque value that the engine
    /// remembers for the open device. When a later scan gives another value, the device is
    /// closed and opened again (a protocol pack with the same id but other contents, a GPU
    /// whose lighting driver was switched on).
    fn claim_key(&self, c: &Candidate) -> u64 {
        let _ = c;
        0
    }

    /// Whether switching this driver on or off takes full effect only when Orlum starts
    /// (its bus sets up background discovery or a host process from the configuration).
    fn needs_restart(&self) -> bool {
        false
    }
}

/// A driver that is not a [`Detector`] of its own but a part of another one's device, such
/// as GPU lighting next to the GPU sensors. It has its own switch in `[drivers]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DriverPart {
    pub name: &'static str,
    pub stability: Stability,
}

/// Bus that enumerates [`Candidate`]s and exposes an ordered table of [`Detector`]s.
pub trait Bus: Send + Sync {
    /// Bus name (e.g. `"virtual"`, `"hid"`, `"net"`).
    fn name(&self) -> &'static str;

    /// Enumerate all candidates currently visible on this bus.
    fn scan(&self) -> Result<Vec<Candidate>>;

    /// Ordered detector table; the first matching detector wins. The HID bus replaces its
    /// table when a protocol pack is added or removed, so read it again for every scan.
    fn detectors(&self) -> &'static [&'static dyn Detector];

    /// Drivers of this bus that are part of another driver's device (see [`DriverPart`]).
    fn parts(&self) -> Vec<DriverPart> {
        Vec::new()
    }

    /// The protocol packs of this bus that can change while it runs, if it uses packs.
    #[cfg(feature = "hid")]
    fn packs(&self) -> Option<&hid::pack::PackTable> {
        None
    }

    /// Which of this bus's drivers may open devices. Defaults to "verified drivers only".
    fn gate(&self) -> Arc<DriverGate> {
        Arc::default()
    }

    /// Give the bus a callback to invoke (from any thread, cheaply) when its
    /// candidate set may have changed (hotplug, network discovery). The engine
    /// answers with a rescan. Buses without change events ignore it.
    fn set_change_notifier(&self, notify: Arc<dyn Fn() + Send + Sync>) {
        let _ = notify;
    }
}

/// Return the first detector on `bus` that matches `c` and that the bus's gate allows.
pub fn find_detector(bus: &dyn Bus, c: &Candidate) -> Option<&'static dyn Detector> {
    match find_claim(bus, c)? {
        Claim::Open(d) => Some(d),
        Claim::Gated(_) => None,
    }
}

/// Which detector claims a candidate, and whether it may open it.
#[derive(Clone, Copy)]
pub enum Claim {
    /// The first matching detector the gate [prefers](DriverGate::prefers), or else the first
    /// one it allows.
    Open(&'static dyn Detector),
    /// No allowed detector matches; this is the first switched-off one that does. The device
    /// is published as `unsupported` with [`gated_error`] and never opened.
    Gated(&'static dyn Detector),
}

/// Match `c` against the bus's detector table in order, honouring the bus's [`DriverGate`].
pub fn find_claim(bus: &dyn Bus, c: &Candidate) -> Option<Claim> {
    let gate = bus.gate();
    let mut by_default = None;
    let mut gated = None;
    for d in bus.detectors().iter().copied() {
        if !d.matches(c) {
            continue;
        }
        if gate.prefers(d) {
            return Some(Claim::Open(d));
        }
        if gate.allows(d) {
            by_default.get_or_insert(d);
        } else {
            gated.get_or_insert(d);
        }
    }
    by_default
        .map(Claim::Open)
        .or_else(|| gated.map(Claim::Gated))
}

/// Failure recorded during bus scanning or candidate opening.
#[derive(Debug)]
pub struct DetectFailure {
    pub bus: String,
    pub detector: Option<&'static str>,
    pub candidate: String,
    pub device_id: Option<DeviceId>,
    pub error: Error,
}

/// Aggregated result of [`detect`].
#[derive(Default)]
pub struct DetectReport {
    pub devices: Vec<Box<dyn Device>>,
    pub failures: Vec<DetectFailure>,
}

impl fmt::Debug for DetectReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let ids: Vec<String> = self
            .devices
            .iter()
            .map(|d| d.info().id.to_string())
            .collect();
        f.debug_struct("DetectReport")
            .field("devices", &ids)
            .field("failures", &self.failures)
            .finish()
    }
}

/// Scan every bus, match each candidate to the first matching detector, and open devices.
///
/// Failures are isolated per bus and per candidate so one failure never stops detection of others.
pub fn detect(buses: &[&dyn Bus]) -> DetectReport {
    let mut report = DetectReport::default();

    for &bus in buses {
        let bus_name = bus.name();
        let candidates = match bus.scan() {
            Ok(candidates) => candidates,
            Err(error) => {
                tracing::warn!(bus = bus_name, %error, "bus scan failed");
                report.failures.push(DetectFailure {
                    bus: bus_name.to_owned(),
                    detector: None,
                    candidate: String::new(),
                    device_id: None,
                    error,
                });
                continue;
            }
        };

        for candidate in &candidates {
            let (detector, allowed) = match find_claim(bus, candidate) {
                Some(Claim::Open(d)) => (d, true),
                Some(Claim::Gated(d)) => (d, false),
                None => continue,
            };
            let device_id = detector.identify(candidate);
            let opened = if allowed {
                detector.open(candidate)
            } else {
                Err(gated_error(detector, device_id.as_ref()))
            };
            match opened {
                Ok(device) => {
                    tracing::debug!(
                        device_id = %device.info().id,
                        bus = bus_name,
                        driver = detector.name(),
                        "opened device"
                    );
                    report.devices.push(device);
                }
                Err(error) => {
                    let label = candidate.label();
                    if let Some(ref id) = device_id {
                        tracing::warn!(
                            device_id = %id,
                            bus = bus_name,
                            driver = detector.name(),
                            candidate = %label,
                            %error,
                            "failed to open device"
                        );
                    } else {
                        tracing::warn!(
                            device_id = "",
                            bus = bus_name,
                            driver = detector.name(),
                            candidate = %label,
                            %error,
                            "failed to open device"
                        );
                    }
                    report.failures.push(DetectFailure {
                        bus: bus_name.to_owned(),
                        detector: Some(detector.name()),
                        candidate: label,
                        device_id,
                        error,
                    });
                }
            }
        }
    }

    report
}

/// Validate that `frame` matches `info`'s output format and total LED count before any device I/O.
pub fn check_frame_len(info: &DeviceInfo, frame: &Frame<'_>) -> Result<()> {
    let expected_format = info.caps.output_format;
    let actual_format = frame.format();
    if actual_format != expected_format {
        return Err(Error::invalid_params(format!(
            "device '{}' expects {} frames, got {}",
            info.id, expected_format, actual_format
        )));
    }

    let expected_len = info.led_count();
    let actual_len = frame.len();
    if actual_len != expected_len {
        return Err(Error::invalid_params(format!(
            "device '{}' expects {} LEDs in frame, got {}",
            info.id, expected_len, actual_len
        )));
    }

    Ok(())
}

/// Fail with `device_io` ("device '<id>' is closed") once a device has been closed.
pub fn ensure_open(closed: bool, id: &DeviceId) -> Result<()> {
    if closed {
        return Err(Error::device_io(format!("device '{id}' is closed")));
    }
    Ok(())
}

/// Classify a driver open error into a [`DeviceStatus`] using its machine-readable `reason` tag.
///
/// Drivers set `Error::with_reason` to `"busy"`, `"access_denied"`, `"offline"`, or
/// `"unsupported"` when they want a failed open published with a specific device status.
pub fn classify_open_error(e: &Error) -> Option<DeviceStatus> {
    use orlum_core::reason;
    match e.reason()? {
        reason::BUSY => Some(DeviceStatus::Busy),
        reason::ACCESS_DENIED => Some(DeviceStatus::AccessDenied),
        reason::OFFLINE => Some(DeviceStatus::Offline),
        reason::UNSUPPORTED | reason::EXPERIMENTAL_DISABLED => Some(DeviceStatus::Unsupported),
        _ => None,
    }
}

/// Driver bus configuration passed to [`buses`].
#[non_exhaustive]
#[derive(Debug, Clone, Default)]
pub struct DriversConfig {
    /// Which drivers may open devices (`[drivers]`). The default allows verified drivers
    /// only. The buses share it, so a later [`LiveGate::set`] reaches all of them.
    pub gate: LiveGate,
    #[cfg(feature = "virtual")]
    pub virt: Option<virt::VirtualConfig>,
    /// `Some` enables the HID bus.
    #[cfg(feature = "hid")]
    pub hid: Option<hid::HidConfig>,
    /// `Some` enables the WLED network bus.
    #[cfg(feature = "net")]
    pub wled: Option<net::WledConfig>,
    /// `Some` with `enabled = true` enables the OpenRGB bridge bus (`[openrgb]`).
    #[cfg(feature = "net")]
    pub openrgb: Option<net::openrgb::OpenRgbConfig>,
    /// `[govee]`, `[elgato]`, `[nanoleaf]`: network lights on the `net` bus (each off by default).
    #[cfg(feature = "net")]
    pub lights: net::lights::LightsConfig,
    /// `[hue]`: Philips Hue bridges on the `net` bus (only with `enabled = true`).
    #[cfg(feature = "net")]
    pub hue: Option<net::hue::HueConfig>,
    /// `Some` enables the read-only `os` sensor bus (`[sensors]`, Windows only).
    #[cfg(all(windows, feature = "os-sensors"))]
    pub sensors: Option<os::OsConfig>,
    /// `Some` with `enabled = true` enables the experimental `smbus` bus (`[smbus]`).
    #[cfg(feature = "smbus")]
    pub smbus: Option<smbus::SmbusConfig>,
}

impl DriversConfig {
    /// Construct a default driver configuration with no buses enabled.
    pub fn new() -> Self {
        Self::default()
    }

    /// Enable or configure the virtual bus.
    #[cfg(feature = "virtual")]
    pub fn with_virtual(mut self, virt: virt::VirtualConfig) -> Self {
        self.virt = Some(virt);
        self
    }
}

/// A bus with the configured [`LiveGate`] attached.
struct GatedBus {
    inner: Box<dyn Bus>,
    gate: LiveGate,
}

impl Bus for GatedBus {
    fn name(&self) -> &'static str {
        self.inner.name()
    }

    fn scan(&self) -> Result<Vec<Candidate>> {
        self.inner.scan()
    }

    fn detectors(&self) -> &'static [&'static dyn Detector] {
        self.inner.detectors()
    }

    fn parts(&self) -> Vec<DriverPart> {
        self.inner.parts()
    }

    #[cfg(feature = "hid")]
    fn packs(&self) -> Option<&hid::pack::PackTable> {
        self.inner.packs()
    }

    fn gate(&self) -> Arc<DriverGate> {
        self.gate.get()
    }

    fn set_change_notifier(&self, notify: Arc<dyn Fn() + Send + Sync>) {
        self.inner.set_change_notifier(notify);
    }
}

/// Construct all enabled driver buses according to `cfg` and compiled cargo features. Every
/// bus carries `cfg.gate`.
pub fn buses(cfg: &DriversConfig) -> Vec<Box<dyn Bus>> {
    buses_ungated(cfg)
        .into_iter()
        .map(|inner| {
            Box::new(GatedBus {
                inner,
                gate: cfg.gate.clone(),
            }) as Box<dyn Bus>
        })
        .collect()
}

fn buses_ungated(cfg: &DriversConfig) -> Vec<Box<dyn Bus>> {
    #[allow(unused_mut)]
    let mut list: Vec<Box<dyn Bus>> = Vec::new();
    #[cfg(feature = "virtual")]
    if let Some(virt_cfg) = &cfg.virt
        && virt_cfg.enabled
    {
        list.push(Box::new(virt::VirtualBus::new(virt_cfg.clone())));
    }
    #[cfg(feature = "hid")]
    if let Some(hid_cfg) = &cfg.hid {
        list.push(hid::bus(hid_cfg));
    }
    #[cfg(feature = "net")]
    if cfg.wled.is_some() || cfg.lights.any_enabled() || cfg.hue.as_ref().is_some_and(|h| h.enabled)
    {
        list.push(net::bus_with_hue(
            cfg.wled.as_ref(),
            &cfg.lights,
            cfg.hue.as_ref(),
            &cfg.gate.get(),
        ));
    }
    #[cfg(feature = "net")]
    if let Some(openrgb_cfg) = &cfg.openrgb
        && openrgb_cfg.enabled
    {
        list.push(net::openrgb::bus(openrgb_cfg, cfg.gate.clone()));
    }
    #[cfg(all(windows, feature = "os-sensors"))]
    if let Some(os_cfg) = &cfg.sensors {
        list.push(Box::new(
            os::OsBus::new(os_cfg.clone()).with_gate(cfg.gate.clone()),
        ));
    }
    #[cfg(feature = "smbus")]
    if let Some(smbus_cfg) = &cfg.smbus
        && smbus_cfg.enabled
    {
        list.push(smbus::bus(smbus_cfg));
    }
    let _ = cfg;
    list
}

#[cfg(all(test, feature = "virtual"))]
mod gate_tests {
    use super::*;

    struct Fake {
        name: &'static str,
        stability: Stability,
        matches: bool,
    }

    impl Detector for Fake {
        fn name(&self) -> &'static str {
            self.name
        }
        fn stability(&self) -> Stability {
            self.stability
        }
        fn matches(&self, _: &Candidate) -> bool {
            self.matches
        }
        fn open(&self, _: &Candidate) -> Result<Box<dyn Device>> {
            Err(Error::internal("not opened in tests"))
        }
    }

    static EXP: Fake = Fake {
        name: "exp",
        stability: Stability::Experimental,
        matches: true,
    };
    static OTHER: Fake = Fake {
        name: "other",
        stability: Stability::Verified,
        matches: false,
    };
    static VER: Fake = Fake {
        name: "ver",
        stability: Stability::Verified,
        matches: true,
    };

    struct FakeBus {
        table: &'static [&'static dyn Detector],
        gate: LiveGate,
    }

    impl Bus for FakeBus {
        fn name(&self) -> &'static str {
            "fake"
        }
        fn scan(&self) -> Result<Vec<Candidate>> {
            Ok(Vec::new())
        }
        fn detectors(&self) -> &'static [&'static dyn Detector] {
            self.table
        }
        fn gate(&self) -> Arc<DriverGate> {
            self.gate.get()
        }
    }

    fn candidate() -> Candidate {
        let cfg = virt::VirtualConfig {
            enabled: true,
            ..Default::default()
        };
        virt::VirtualBus::new(cfg)
            .scan()
            .expect("virtual scan")
            .into_iter()
            .next()
            .expect("a virtual candidate")
    }

    fn gate(experimental: bool, enable: &[&str], disable: &[&str]) -> DriverGate {
        DriverGate {
            experimental,
            enable: enable.iter().map(|s| (*s).to_owned()).collect(),
            disable: disable.iter().map(|s| (*s).to_owned()).collect(),
        }
    }

    #[test]
    fn gate_rules() {
        let default = DriverGate::default();
        assert!(default.allows(&VER));
        assert!(!default.allows(&EXP));
        assert!(gate(true, &[], &[]).allows(&EXP));
        assert!(gate(false, &["exp"], &[]).allows(&EXP));
        assert!(!gate(true, &["exp"], &["exp"]).allows(&EXP));
        assert!(!gate(false, &[], &["ver"]).allows(&VER));
        assert!(DriverGate::allow_all().allows(&EXP));
    }

    #[test]
    fn claim_prefers_allowed_detector() {
        static TABLE: &[&dyn Detector] = &[&EXP, &OTHER, &VER];
        let c = candidate();
        let bus = FakeBus {
            table: TABLE,
            gate: LiveGate::default(),
        };
        assert!(matches!(find_claim(&bus, &c), Some(Claim::Open(d)) if d.name() == "ver"));
        let bus = FakeBus {
            table: TABLE,
            gate: LiveGate::new(gate(false, &["exp"], &[])),
        };
        assert!(matches!(find_claim(&bus, &c), Some(Claim::Open(d)) if d.name() == "exp"));
        // A gate replaced later counts for the next claim.
        bus.gate.set(DriverGate::default());
        assert!(matches!(find_claim(&bus, &c), Some(Claim::Open(d)) if d.name() == "ver"));
    }

    /// What a fresh install has: untested drivers work, but never instead of one that is
    /// verified or chosen.
    #[test]
    fn untested_drivers_come_last() {
        static TABLE: &[&dyn Detector] = &[&EXP, &OTHER, &VER];
        static ALONE: &[&dyn Detector] = &[&OTHER, &EXP];
        let c = candidate();
        let common = gate(true, &[], &[]);
        assert!(common.allows(&EXP) && !common.prefers(&EXP));
        let claimed = |table, gate: &DriverGate| {
            let bus = FakeBus {
                table,
                gate: LiveGate::new(gate.clone()),
            };
            match find_claim(&bus, &c) {
                Some(Claim::Open(d)) => d.name(),
                _ => "none",
            }
        };
        assert_eq!(claimed(TABLE, &common), "ver");
        assert_eq!(claimed(ALONE, &common), "exp");
        let mut chosen = common.clone();
        chosen.enable.insert("exp".to_owned());
        assert_eq!(claimed(TABLE, &chosen), "exp");
        let mut off = common;
        off.disable.insert("exp".to_owned());
        assert_eq!(claimed(ALONE, &off), "none");
    }

    #[test]
    fn claim_reports_switched_off_driver() {
        static TABLE: &[&dyn Detector] = &[&OTHER, &EXP];
        let c = candidate();
        let bus = FakeBus {
            table: TABLE,
            gate: LiveGate::default(),
        };
        assert!(matches!(find_claim(&bus, &c), Some(Claim::Gated(d)) if d.name() == "exp"));
        assert!(find_detector(&bus, &c).is_none());
        let e = gated_error(&EXP, None);
        assert_eq!(e.reason(), Some(orlum_core::reason::EXPERIMENTAL_DISABLED));
        assert!(
            e.hint()
                .is_some_and(|h| h.contains("orlum driver enable exp"))
        );
        assert_eq!(classify_open_error(&e), Some(DeviceStatus::Unsupported));
        static NONE: &[&dyn Detector] = &[&OTHER];
        let bus = FakeBus {
            table: NONE,
            gate: LiveGate::default(),
        };
        assert!(find_claim(&bus, &c).is_none());
    }
}
