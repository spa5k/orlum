// SPDX-License-Identifier: GPL-3.0-or-later
//! Driver contracts (`Device`, `Detector`, `Bus`, `Transport`) and device drivers.

#[cfg(feature = "hid")]
pub mod hid;
#[cfg(feature = "net")]
pub mod net;
#[cfg(all(windows, feature = "os-sensors"))]
pub mod os;
pub mod transport;
#[cfg(feature = "virtual")]
pub mod virt;

use std::fmt;
use std::time::Duration;

use lightsmith_core::{
    DeviceId, DeviceInfo, DeviceStatus, Error, ModeSettings, OutputFormat, ParamValue,
    PropertySpec, Result, Rgb, Rgbw,
};

/// Borrowed device pixel frame in either RGB or RGBW format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Frame<'a> {
    Rgb(&'a [Rgb]),
    Rgbw(&'a [Rgbw]),
}

impl<'a> Frame<'a> {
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
    #[cfg(all(windows, feature = "os-sensors"))]
    Os(os::OsCandidate),
}

impl Candidate {
    /// Human-readable location string identifying this candidate.
    pub fn label(&self) -> String {
        match self {
            #[cfg(feature = "virtual")]
            Self::Virtual(c) => c.label(),
            #[cfg(feature = "hid")]
            Self::Hid(c) => c.label(),
            #[cfg(feature = "net")]
            Self::Net(c) => c.label(),
            #[cfg(all(windows, feature = "os-sensors"))]
            Self::Os(c) => c.label(),
            #[cfg(not(any(feature = "virtual", feature = "hid", feature = "net")))]
            _ => match *self {},
        }
    }
}

/// Matches bus candidates and opens live [`Device`] instances.
pub trait Detector: Sync {
    /// Stable driver/detector name.
    fn name(&self) -> &'static str;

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
}

/// Bus that enumerates [`Candidate`]s and exposes an ordered static table of [`Detector`]s.
pub trait Bus: Send + Sync {
    /// Bus name (e.g. `"virtual"`, `"hid"`, `"net"`).
    fn name(&self) -> &'static str;

    /// Enumerate all candidates currently visible on this bus.
    fn scan(&self) -> Result<Vec<Candidate>>;

    /// Ordered static detector table; the first matching detector wins.
    fn detectors(&self) -> &'static [&'static dyn Detector];

    /// Give the bus a callback to invoke (from any thread, cheaply) when its
    /// candidate set may have changed (hotplug, network discovery). The engine
    /// answers with a rescan. Buses without change events ignore it.
    fn set_change_notifier(&self, notify: std::sync::Arc<dyn Fn() + Send + Sync>) {
        let _ = notify;
    }
}

/// Return the first detector on `bus` that matches `c`.
pub fn find_detector(bus: &dyn Bus, c: &Candidate) -> Option<&'static dyn Detector> {
    bus.detectors().iter().copied().find(|d| d.matches(c))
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
            let Some(detector) = find_detector(bus, candidate) else {
                continue;
            };
            let device_id = detector.identify(candidate);
            match detector.open(candidate) {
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

/// Classify a driver open error into a [`DeviceStatus`] using its machine-readable `reason` tag.
///
/// Drivers set `Error::with_reason` to `"busy"`, `"access_denied"`, `"offline"`, or
/// `"unsupported"` when they want a failed open published with a specific device status.
pub fn classify_open_error(e: &Error) -> Option<DeviceStatus> {
    match e.reason()? {
        "busy" => Some(DeviceStatus::Busy),
        "access_denied" => Some(DeviceStatus::AccessDenied),
        "offline" => Some(DeviceStatus::Offline),
        "unsupported" => Some(DeviceStatus::Unsupported),
        _ => None,
    }
}

/// Driver bus configuration passed to [`buses`].
#[non_exhaustive]
#[derive(Debug, Clone, Default)]
pub struct DriversConfig {
    #[cfg(feature = "virtual")]
    pub virt: Option<virt::VirtualConfig>,
    /// `Some` enables the HID bus.
    #[cfg(feature = "hid")]
    pub hid: Option<hid::HidConfig>,
    /// `Some` enables the WLED network bus.
    #[cfg(feature = "net")]
    pub wled: Option<net::WledConfig>,
    /// `Some` enables the read-only `os` sensor bus (`[sensors]`, Windows only).
    #[cfg(all(windows, feature = "os-sensors"))]
    pub sensors: Option<os::OsConfig>,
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

/// Construct all enabled driver buses according to `cfg` and compiled cargo features.
pub fn buses(cfg: &DriversConfig) -> Vec<Box<dyn Bus>> {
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
    if let Some(wled_cfg) = &cfg.wled {
        list.push(net::bus(wled_cfg));
    }
    #[cfg(all(windows, feature = "os-sensors"))]
    if let Some(os_cfg) = &cfg.sensors {
        list.push(Box::new(os::OsBus::new(os_cfg.clone())));
    }
    let _ = cfg;
    list
}
