// SPDX-License-Identifier: GPL-3.0-or-later
//! HID bus: enumeration, interface merging, stable ids, hotplug and the generic LampArray
//! driver (openspec change mvp-03-hardware, design D1–D7).
//!
//! The OS parts are hidapi plus CfgMgr32 on Windows and hidapi plus the IORegistry on macOS
//! (add-macos-app D9); on other OSes the bus scans nothing.

pub(crate) mod by_relay;
pub(crate) mod corsair;
pub mod descriptor;
#[cfg(windows)]
mod devnode;
#[cfg(windows)]
mod enumerate;
#[cfg(target_os = "macos")]
mod enumerate_macos;
#[cfg(target_os = "macos")]
mod hidapi_macos;
#[cfg(windows)]
mod hotplug;
#[cfg(target_os = "macos")]
mod hotplug_macos;
#[cfg(target_os = "macos")]
mod iokit;
pub(crate) mod lamparray;
pub(crate) mod logitech_hidpp;
pub mod msi_mysticlight;
pub(crate) mod msi_mysticlight_legacy;
pub mod pack;
pub(crate) mod qmk_via;
pub mod rongyuan;
pub mod transport;

use serde::{Deserialize, Serialize};

use orlum_core::{DeviceId, Result};

use crate::{Bus, Candidate, Detector};

/// HID usage page "Lighting and Illumination".
pub const LIGHTING_PAGE: u16 = 0x59;
/// LampArray application collection usage on [`LIGHTING_PAGE`].
pub const LAMPARRAY_USAGE: u16 = 0x01;

/// `[hid]` section of config.toml.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HidConfig {
    /// Hotplug debounce in milliseconds.
    pub debounce_ms: u64,
    /// `[hid.msi_mysticlight]`: LED count per ARGB header zone (e.g. `"JARGB 1" = 30`).
    /// Legacy fallback: `[zones."<device-id>"]` wins; headers listed in neither get the
    /// driver default (the engine resolves the count, zone-resize design D4).
    pub msi_mysticlight: std::collections::BTreeMap<String, usize>,
    /// User protocol pack folder (`<data_root>\protocols`). Set by the engine only when
    /// `[drivers] user_packs = true`; `None` reads no user packs.
    #[serde(skip)]
    pub user_packs_dir: Option<std::path::PathBuf>,
    /// `[rongyuan]`: per-VID:PID colour-source flag overrides (default empty).
    #[serde(skip)]
    pub rongyuan: rongyuan::RongyuanConfig,
}

impl Default for HidConfig {
    fn default() -> Self {
        Self {
            debounce_ms: 500,
            msi_mysticlight: std::collections::BTreeMap::new(),
            user_packs_dir: None,
            rongyuan: rongyuan::RongyuanConfig::default(),
        }
    }
}

/// One HID interface (top-level collection) of a physical device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HidInterface {
    /// OS device path used to open this collection.
    pub path: String,
    /// USB interface number (`-1` when unknown, e.g. Bluetooth).
    pub interface_number: i32,
    pub usage_page: u16,
    pub usage: u16,
    /// Declared input reports as `(report_id, byte_len)` including the report-id byte
    /// (read passively from OS-cached preparsed data during enumeration; empty when unknown).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub input_reports: Vec<(u8, usize)>,
    /// Declared output reports as `(report_id, byte_len)` including the report-id byte
    /// (read passively from OS-cached preparsed data during enumeration; empty when unknown).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub output_reports: Vec<(u8, usize)>,
    /// Declared feature reports as `(report_id, byte_len)`, as above.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub feature_reports: Vec<(u8, usize)>,
}

impl HidInterface {
    /// Whether this collection declares an input report with `id` and total length `len`
    /// (including the report-id byte).
    pub fn has_input_report(&self, id: u8, len: usize) -> bool {
        self.input_reports.contains(&(id, len))
    }

    /// Whether this collection declares an output report with `id` and total length `len`
    /// (including the report-id byte).
    pub fn has_output_report(&self, id: u8, len: usize) -> bool {
        self.output_reports.contains(&(id, len))
    }
}

/// One physical HID device with all its interfaces merged (design D2).
#[derive(Debug, Clone, Serialize)]
pub struct HidCandidate {
    /// Stable id derived from enumeration data alone.
    #[serde(serialize_with = "ser_display")]
    pub id: DeviceId,
    pub vid: u16,
    pub pid: u16,
    pub manufacturer: Option<String>,
    pub product: Option<String>,
    /// Usable serial (trimmed; empty/whitespace/all-zero serials are `None`).
    pub serial: Option<String>,
    /// Instance id of the physical device devnode (grouping key).
    pub instance_id: String,
    /// Port chain (`DEVPKEY_Device_LocationPaths[0]`), else the instance id.
    pub location: String,
    pub interfaces: Vec<HidInterface>,
}

fn ser_display<S: serde::Serializer>(id: &DeviceId, s: S) -> std::result::Result<S::Ok, S::Error> {
    s.collect_str(id)
}

impl HidCandidate {
    /// Human-readable location string identifying this candidate.
    pub fn label(&self) -> String {
        match &self.product {
            Some(p) => format!("{} ({p}) at {}", self.id, self.location),
            None => format!("{} at {}", self.id, self.location),
        }
    }

    /// Interfaces with the given usage page.
    pub fn interfaces_on_page(&self, usage_page: u16) -> impl Iterator<Item = &HidInterface> {
        self.interfaces
            .iter()
            .filter(move |i| i.usage_page == usage_page)
    }

    /// The LampArray top-level collection (usage page 0x59, usage 0x01), if any.
    pub fn lamparray_interface(&self) -> Option<&HidInterface> {
        self.interfaces_on_page(LIGHTING_PAGE)
            .find(|i| i.usage == LAMPARRAY_USAGE)
    }
}

/// Open the HID collection `iface` of `h` read/write for a driver. `label` names it in
/// errors as "<label> interface of <device id>". Fails with `unsupported` off Windows and macOS.
pub fn open_device(
    h: &HidCandidate,
    iface: &HidInterface,
    label: &str,
) -> Result<transport::HidTransport> {
    transport::open_interface(&iface.path, &format!("{label} interface of {}", h.id))
}

/// Code (Rust) detectors for one specific device family, alphabetical. Add a new one here,
/// one line each; they are matched before the protocol packs. Exception: the experimental
/// `msi_mysticlight_legacy` comes before the verified `msi_mysticlight` so that it can claim
/// the legacy `0db0:0076` controllers when enabled; while it is off the claim falls through.
pub static CODE_DETECTORS: &[&dyn Detector] = &[
    &by_relay::DETECTOR,
    &corsair::bragi::DETECTOR,
    &corsair::commander_core::DETECTOR,
    &corsair::hydro_platinum::DETECTOR,
    &corsair::icue_link::DETECTOR,
    &corsair::legacy::DETECTOR,
    &msi_mysticlight_legacy::DETECTOR,
    &msi_mysticlight::DETECTOR,
    &rongyuan::DETECTOR,
];

/// Generic code detectors that claim whole device classes (any VIA keyboard, any Logitech
/// HID++ device). They come after the protocol packs so that a pack written for a specific
/// VID:PID wins, and before LampArray.
pub static GENERIC_DETECTORS: &[&dyn Detector] = &[&logitech_hidpp::DETECTOR, &qmk_via::DETECTOR];

/// Ordered detector table of the repository drivers: [`CODE_DETECTORS`], then one detector
/// per embedded protocol pack in id order, then [`GENERIC_DETECTORS`], then LampArray. Built
/// on first use.
pub static HID_DETECTORS: std::sync::LazyLock<&'static [&'static dyn Detector]> =
    std::sync::LazyLock::new(|| pack::build_table(&[], None, None));

/// Enumerate and merge all present HID devices without opening them for I/O.
pub fn scan_candidates() -> Result<Vec<HidCandidate>> {
    #[cfg(windows)]
    {
        enumerate::scan()
    }
    #[cfg(target_os = "macos")]
    {
        enumerate_macos::scan()
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        Ok(Vec::new())
    }
}

struct HidBus {
    #[cfg_attr(not(windows), allow(dead_code))]
    cfg: HidConfig,
    packs: pack::PackTable,
    #[cfg(windows)]
    hotplug: std::sync::Mutex<Option<hotplug::Hotplug>>,
    #[cfg(target_os = "macos")]
    hotplug: std::sync::Mutex<Option<hotplug_macos::Hotplug>>,
}

impl Bus for HidBus {
    fn name(&self) -> &'static str {
        "hid"
    }

    fn scan(&self) -> Result<Vec<Candidate>> {
        Ok(scan_candidates()?.into_iter().map(Candidate::Hid).collect())
    }

    fn detectors(&self) -> &'static [&'static dyn Detector] {
        self.packs.detectors()
    }

    fn packs(&self) -> Option<&pack::PackTable> {
        Some(&self.packs)
    }

    fn set_change_notifier(&self, notify: std::sync::Arc<dyn Fn() + Send + Sync>) {
        #[cfg(windows)]
        {
            let mut slot = self
                .hotplug
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            // Drop any previous subscription before registering the new one.
            slot.take();
            let debounce = std::time::Duration::from_millis(self.cfg.debounce_ms);
            match hotplug::Hotplug::start(debounce, notify) {
                Ok(h) => *slot = Some(h),
                Err(error) => tracing::warn!(bus = "hid", %error, "HID hotplug unavailable"),
            }
        }
        #[cfg(target_os = "macos")]
        {
            let mut slot = self
                .hotplug
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            // Stop any previous watcher before starting the new one.
            slot.take();
            match hotplug_macos::Hotplug::start(notify) {
                Ok(h) => *slot = Some(h),
                Err(error) => tracing::warn!(bus = "hid", %error, "HID hotplug unavailable"),
            }
        }
        #[cfg(not(any(windows, target_os = "macos")))]
        let _ = notify;
    }
}

/// Build the HID bus. With a user pack folder its detector table includes the valid user
/// packs (see [`pack::load_report`] for the rejected ones).
pub fn bus(cfg: &HidConfig) -> Box<dyn Bus> {
    Box::new(HidBus {
        cfg: cfg.clone(),
        packs: pack::PackTable::new(cfg),
        #[cfg(windows)]
        hotplug: std::sync::Mutex::new(None),
        #[cfg(target_os = "macos")]
        hotplug: std::sync::Mutex::new(None),
    })
}
