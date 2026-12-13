// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! `config.toml` loader: typed sections, lenient validation and warnings (design D9).
//!
//! Loading never fails. A bad value falls back to its default with `config_invalid`, an
//! unknown key gives `config_unknown_key`, unparseable TOML gives `config_parse_error` with
//! all defaults, and a newer `schema` gives `config_unsupported_schema` with all defaults.

use std::collections::BTreeMap;
use std::fmt;
use std::path::Path;
use std::str::FromStr;

use lightsmith_core::{DeviceId, Error, Result};
use lightsmith_drivers::hid::HidConfig;
use lightsmith_drivers::hid::rongyuan::RongyuanConfig;
use lightsmith_drivers::net::hue::{HueBridgeConfig, HueConfig};
use lightsmith_drivers::net::lights::{LightsConfig, NetLightConfig, NetLightDeviceConfig};
use lightsmith_drivers::net::openrgb::OpenRgbConfig;
use lightsmith_drivers::net::{WledConfig, WledDeviceConfig};
use lightsmith_drivers::smbus::SmbusConfig;
use lightsmith_drivers::virt::VirtualConfig;
use lightsmith_proto::types::Warning;
use serde::Deserialize;

/// Highest `config.toml` schema this build understands.
pub const SUPPORTED_SCHEMA: i64 = 1;

/// Top-level sections owned by later changes. They are kept raw (no unknown-key warnings);
/// their owners validate them through [`EngineConfig::section`].
pub const RAW_SECTIONS: &[&str] = &["hid", "wled", "effects"];

/// `[buses]`: which driver buses are scanned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BusesConfig {
    pub r#virtual: bool,
    pub hid: bool,
    pub wled: bool,
}

impl Default for BusesConfig {
    fn default() -> Self {
        Self {
            r#virtual: false,
            hid: true,
            wled: true,
        }
    }
}

/// `[engine]`: reserved for engine tuning knobs (none defined yet).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EngineSection {}

/// `[daemon]`: daemon host settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DaemonConfig {
    /// Default log filter (overridden by `--log-level` and `LIGHTSMITH_LOG`).
    pub log_level: String,
}

impl Default for DaemonConfig {
    fn default() -> Self {
        Self {
            log_level: "info".to_owned(),
        }
    }
}

/// What a device does when the engine shuts down.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum OnExit {
    /// Leave the device as it is.
    #[default]
    Keep,
    /// Turn the device off (black frame or "Off" mode).
    Off,
    /// Switch to the named hardware mode.
    Mode(String),
}

impl fmt::Display for OnExit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Keep => f.write_str("keep"),
            Self::Off => f.write_str("off"),
            Self::Mode(name) => write!(f, "mode:{name}"),
        }
    }
}

impl FromStr for OnExit {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self> {
        match s.trim() {
            "keep" => Ok(Self::Keep),
            "off" => Ok(Self::Off),
            other => match other.strip_prefix("mode:") {
                Some(name) if !name.trim().is_empty() => Ok(Self::Mode(name.trim().to_owned())),
                _ => Err(
                    Error::invalid_params(format!("invalid on-exit behavior '{s}'"))
                        .with_hint("Valid values: keep, off, mode:<name>."),
                ),
            },
        }
    }
}

/// `[on_exit]`: default behavior plus per-device overrides.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OnExitConfig {
    pub default: OnExit,
    pub devices: BTreeMap<DeviceId, OnExit>,
}

impl OnExitConfig {
    /// Effective on-exit behavior for one device.
    pub fn for_device(&self, id: &DeviceId) -> &OnExit {
        self.devices.get(id).unwrap_or(&self.default)
    }
}

/// Default `[sensors] interval_ms`.
pub const SENSORS_DEFAULT_INTERVAL_MS: u64 = 2000;
/// Floor for `[sensors] interval_ms`.
pub const SENSORS_MIN_INTERVAL_MS: u64 = 1000;

/// `[sensors]`: the read-only `os` bus (add-device-capabilities design D10).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SensorsConfig {
    /// `enabled` as written; `None` when absent. Absent means on, except in a named test
    /// instance, which scans the `os` bus only when `enabled = true` is written explicitly.
    pub enabled: Option<bool>,
    /// Read NVIDIA GPUs through the system's NVML library.
    pub nvml: bool,
    /// Look for NVIDIA illumination zones through the system's NVAPI library (experimental
    /// driver `nvapi_illum`; also needs `[drivers]` to allow it).
    pub nvapi: bool,
    /// Look for AMD GPUs through the system's ADLX library (experimental driver `adlx`; also
    /// needs `[drivers]` to allow `adlx` or a GPU I2C lighting driver).
    pub adlx: bool,
    /// Sensor poll interval in milliseconds (at least 1000).
    pub interval_ms: u64,
}

impl Default for SensorsConfig {
    fn default() -> Self {
        Self {
            enabled: None,
            nvml: true,
            nvapi: true,
            adlx: true,
            interval_ms: SENSORS_DEFAULT_INTERVAL_MS,
        }
    }
}

impl SensorsConfig {
    /// Whether the `os` bus is scanned (`named_instance`: a `LIGHTSMITH_INSTANCE` test run).
    pub fn is_enabled(&self, named_instance: bool) -> bool {
        self.enabled.unwrap_or(!named_instance)
    }
}

/// `[drivers]`: which drivers may open devices (add-broad-device-support design D2).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DriversSection {
    /// Allow every experimental driver.
    pub experimental: bool,
    /// Experimental drivers allowed by name.
    pub enable: Vec<String>,
    /// Drivers never used (verified ones too). Wins over `enable`.
    pub disable: Vec<String>,
    /// Load protocol packs from `<data_root>\protocols\*.toml`.
    pub user_packs: bool,
}

impl DriversSection {
    /// The driver gate the buses apply.
    pub fn gate(&self) -> lightsmith_drivers::DriverGate {
        lightsmith_drivers::DriverGate {
            experimental: self.experimental,
            enable: self.enable.iter().cloned().collect(),
            disable: self.disable.iter().cloned().collect(),
        }
    }
}

/// `[gigabyte_gpu]`: the experimental Gigabyte graphics-card lighting driver.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GigabyteGpuConfig {
    /// `[gigabyte_gpu.layout]`: `"<svid>:<ssid>" = "<layout>"`, valid entries only.
    pub layouts: lightsmith_drivers::gpu_i2c::gigabyte::LayoutOverrides,
}

/// `[zones."<device-id>"]` tables: device id (as written, unknown ids kept) to zone name
/// to LED count. Counts are kept as written; the engine clamps them to the zone's range.
pub type ZonesConfig = BTreeMap<String, BTreeMap<String, usize>>;

/// Typed, validated `config.toml`.
#[derive(Debug, Clone, Default)]
pub struct EngineConfig {
    pub schema: i64,
    pub buses: BusesConfig,
    pub engine: EngineSection,
    pub daemon: DaemonConfig,
    pub on_exit: OnExitConfig,
    pub r#virtual: VirtualConfig,
    /// `[hid]`, validated (defaults when absent or invalid).
    pub hid: HidConfig,
    /// `[wled]`, validated (defaults when absent; entries with an empty host dropped).
    pub wled: WledConfig,
    /// `[zones."<device-id>"]`: configured LED count per zone name (zone-resize D2).
    pub zones: ZonesConfig,
    /// `[sensors]` (add-device-capabilities).
    pub sensors: SensorsConfig,
    /// `[drivers]` (add-broad-device-support).
    pub drivers: DriversSection,
    /// `[openrgb]`: the OpenRGB bridge (add-broad-device-support D7).
    pub openrgb: OpenRgbConfig,
    /// `[govee]`: Govee LAN lights (add-broad-device-support D9).
    pub govee: NetLightConfig,
    /// `[elgato]`: Elgato lights (add-broad-device-support D9).
    pub elgato: NetLightConfig,
    /// `[nanoleaf]`: Nanoleaf panels (add-broad-device-support D9).
    pub nanoleaf: NetLightConfig,
    /// `[gigabyte_gpu]`: layout overrides for Gigabyte graphics-card lighting.
    pub gigabyte_gpu: GigabyteGpuConfig,
    /// `[rongyuan]`: per-VID:PID colour-source flag overrides for `rongyuan_keyboard`.
    pub rongyuan: RongyuanConfig,
    /// `[hue]`: Philips Hue bridges. Pairing (`hue.*`) works while `enabled` is false.
    pub hue: HueConfig,
    /// `[smbus]`: the experimental SMBus (DRAM / motherboard) bus through PawnIO.
    pub smbus: SmbusConfig,
    /// `[lifx]`, `[wiz]`, `[yeelight]`, `[kasa]`, `[twinkly]` (add-native-drivers-round-3 D5);
    /// its `govee`, `elgato` and `nanoleaf` stay default (they have their own fields).
    pub lan_lights: LightsConfig,
    /// `[bridges.<name>]`: SDK bridge ownership settings (add-sdk-bridges D4).
    pub bridges: crate::bridge::BridgesConfig,
    raw_sections: BTreeMap<String, toml::Value>,
}

impl EngineConfig {
    /// Raw table of a section owned by a later change (`hid`, `wled`, `effects`).
    pub fn section(&self, name: &str) -> Option<&toml::Value> {
        self.raw_sections.get(name)
    }

    /// Whether the virtual bus is enabled by configuration alone (`[buses] virtual` or
    /// `[virtual] enabled`).
    pub fn virtual_enabled(&self) -> bool {
        self.buses.r#virtual || self.r#virtual.enabled
    }
}

/// Load `config.toml` from `path`. A missing file yields defaults with no warnings.
pub fn load(path: &Path) -> (EngineConfig, Vec<Warning>) {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return (defaults(), Vec::new());
        }
        Err(err) => {
            let w = warning(
                "config_parse_error",
                format!("cannot read {}: {err}; using defaults", path.display()),
            );
            log_warnings(std::slice::from_ref(&w));
            return (defaults(), vec![w]);
        }
    };
    let (cfg, warnings) = load_str(&text);
    log_warnings(&warnings);
    (cfg, warnings)
}

/// Parse and validate `config.toml` text.
pub fn load_str(text: &str) -> (EngineConfig, Vec<Warning>) {
    let mut warnings = Vec::new();
    let table: toml::Table = match toml::from_str(text) {
        Ok(t) => t,
        Err(err) => {
            let position = err
                .span()
                .map(|span| {
                    let (line, col) = line_col(text, span.start);
                    format!(" at line {line}, column {col}")
                })
                .unwrap_or_default();
            let detail = err.message().trim().to_owned();
            warnings.push(
                warning(
                    "config_parse_error",
                    format!(
                        "config.toml is not valid TOML{position}: {detail}; using all defaults"
                    ),
                )
                .with_hint("Fix the file and restart Lightsmith."),
            );
            return (defaults(), warnings);
        }
    };

    let mut cfg = defaults();

    if let Some(value) = table.get("schema") {
        match value.as_integer() {
            Some(schema) if schema > SUPPORTED_SCHEMA => {
                warnings.push(warning(
                    "config_unsupported_schema",
                    format!(
                        "config.toml schema {schema} is newer than the supported schema {SUPPORTED_SCHEMA}; using all defaults"
                    ),
                ));
                return (defaults(), warnings);
            }
            Some(schema) if schema >= 1 => cfg.schema = schema,
            _ => warnings.push(invalid("schema", value, "a positive integer", "1")),
        }
    }

    for (key, value) in &table {
        match key.as_str() {
            "schema" => {}
            "buses" => load_buses(value, &mut cfg.buses, &mut warnings),
            "engine" => {
                if let Some(t) = expect_table("engine", value, &mut warnings) {
                    for k in t.keys() {
                        warnings.push(unknown(&format!("engine.{k}")));
                    }
                }
            }
            "daemon" => load_daemon(value, &mut cfg.daemon, &mut warnings),
            "on_exit" => load_on_exit(value, &mut cfg.on_exit, &mut warnings),
            "virtual" => load_virtual(value, &mut cfg.r#virtual, &mut warnings),
            "zones" => load_zones(value, &mut cfg.zones, &mut warnings),
            "sensors" => load_sensors(value, &mut cfg.sensors, &mut warnings),
            "drivers" => load_drivers(value, &mut cfg.drivers, &mut warnings),
            "openrgb" => load_openrgb(value, &mut cfg.openrgb, &mut warnings),
            "govee" => load_net_light("govee", value, &mut cfg.govee, &mut warnings),
            "elgato" => load_net_light("elgato", value, &mut cfg.elgato, &mut warnings),
            "nanoleaf" => load_net_light("nanoleaf", value, &mut cfg.nanoleaf, &mut warnings),
            "gigabyte_gpu" => load_gigabyte_gpu(value, &mut cfg.gigabyte_gpu, &mut warnings),
            "rongyuan" => load_rongyuan(value, &mut cfg.rongyuan, &mut warnings),
            "hue" => load_hue(value, &mut cfg.hue, &mut warnings),
            "smbus" => load_smbus(value, &mut cfg.smbus, &mut warnings),
            name if LightsConfig::LAN_SECTIONS.contains(&name) => {
                if let Some(out) = cfg.lan_lights.section_mut(name) {
                    load_net_light(name, value, out, &mut warnings);
                }
            }
            "bridges" => crate::bridge::config::load(value, &mut cfg.bridges, &mut warnings),
            name if RAW_SECTIONS.contains(&name) => {
                match name {
                    "hid" => load_hid(value, &mut cfg.hid, &mut warnings),
                    "wled" => load_wled(value, &mut cfg.wled, &mut warnings),
                    _ => {}
                }
                cfg.raw_sections.insert(name.to_owned(), value.clone());
            }
            other => warnings.push(unknown(other)),
        }
    }

    (cfg, warnings)
}

/// Validate a test instance name (`[a-z0-9-]{1,32}`).
pub fn validate_instance(name: &str) -> Result<()> {
    let ok = !name.is_empty()
        && name.len() <= 32
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    if ok {
        Ok(())
    } else {
        Err(
            Error::invalid_params(format!("invalid instance name '{name}'"))
                .with_hint("Instance names use 1-32 characters from a-z, 0-9 and '-'."),
        )
    }
}

fn defaults() -> EngineConfig {
    EngineConfig {
        schema: SUPPORTED_SCHEMA,
        hue: default_hue(),
        ..EngineConfig::default()
    }
}

/// `[hue]` as documented. `HueConfig`'s derived `Default` gives `discovery = false`, which
/// is not the documented default; the key store folder is set by the engine.
fn default_hue() -> HueConfig {
    HueConfig {
        enabled: false,
        discovery: true,
        bridges: Vec::new(),
        store_dir: Default::default(),
    }
}

/// `[hue]`: Philips Hue bridges (add-smbus-gpu-hue-devices).
fn load_hue(value: &toml::Value, out: &mut HueConfig, warnings: &mut Vec<Warning>) {
    let Some(t) = expect_table("hue", value, warnings) else {
        return;
    };
    for (k, v) in t {
        match k.as_str() {
            "enabled" => match v.as_bool() {
                Some(b) => out.enabled = b,
                None => warnings.push(invalid("hue.enabled", v, "a boolean", "false")),
            },
            "discovery" => match v.as_bool() {
                Some(b) => out.discovery = b,
                None => warnings.push(invalid("hue.discovery", v, "a boolean", "true")),
            },
            "bridge" => {
                let Some(entries) = v.as_array() else {
                    warnings.push(invalid("hue.bridge", v, "an array of tables", "none"));
                    continue;
                };
                for (i, entry) in entries.iter().enumerate() {
                    if let Some(b) = load_hue_bridge(i, entry, warnings) {
                        out.bridges.push(b);
                    }
                }
            }
            _ => warnings.push(unknown(&format!("hue.{k}"))),
        }
    }
}

fn load_hue_bridge(
    index: usize,
    value: &toml::Value,
    warnings: &mut Vec<Warning>,
) -> Option<HueBridgeConfig> {
    let key = format!("hue.bridge[{index}]");
    let t = expect_table(&key, value, warnings)?;
    let host = match t.get("host").map(|h| h.as_str().map(str::trim)) {
        Some(Some(h)) if !h.is_empty() => h.to_owned(),
        _ => {
            warnings.push(
                warning(
                    "config_invalid",
                    format!("{key}.host: missing or empty host; entry ignored"),
                )
                .with_hint("Each [[hue.bridge]] needs host = \"<ip-or-hostname>\"."),
            );
            return None;
        }
    };
    for k in t.keys() {
        if k != "host" {
            warnings.push(unknown(&format!("{key}.{k}")));
        }
    }
    Some(HueBridgeConfig { host })
}

fn load_buses(value: &toml::Value, out: &mut BusesConfig, warnings: &mut Vec<Warning>) {
    let Some(t) = expect_table("buses", value, warnings) else {
        return;
    };
    for (k, v) in t {
        let (slot, default) = match k.as_str() {
            "virtual" => (&mut out.r#virtual, false),
            "hid" => (&mut out.hid, true),
            "wled" => (&mut out.wled, true),
            _ => {
                warnings.push(unknown(&format!("buses.{k}")));
                continue;
            }
        };
        match v.as_bool() {
            Some(b) => *slot = b,
            None => warnings.push(invalid(
                &format!("buses.{k}"),
                v,
                "a boolean",
                &default.to_string(),
            )),
        }
    }
}

fn load_sensors(value: &toml::Value, out: &mut SensorsConfig, warnings: &mut Vec<Warning>) {
    let Some(t) = expect_table("sensors", value, warnings) else {
        return;
    };
    for (k, v) in t {
        match k.as_str() {
            "enabled" => match v.as_bool() {
                Some(b) => out.enabled = Some(b),
                None => warnings.push(invalid("sensors.enabled", v, "a boolean", "true")),
            },
            "nvml" => match v.as_bool() {
                Some(b) => out.nvml = b,
                None => warnings.push(invalid("sensors.nvml", v, "a boolean", "true")),
            },
            "nvapi" => match v.as_bool() {
                Some(b) => out.nvapi = b,
                None => warnings.push(invalid("sensors.nvapi", v, "a boolean", "true")),
            },
            "adlx" => match v.as_bool() {
                Some(b) => out.adlx = b,
                None => warnings.push(invalid("sensors.adlx", v, "a boolean", "true")),
            },
            "interval_ms" => match v.as_integer().and_then(|n| u64::try_from(n).ok()) {
                Some(n) if n >= SENSORS_MIN_INTERVAL_MS => out.interval_ms = n,
                Some(n) => {
                    out.interval_ms = SENSORS_MIN_INTERVAL_MS;
                    warnings.push(
                        warning(
                            "config_invalid",
                            format!(
                                "sensors.interval_ms: {n} is below the minimum {SENSORS_MIN_INTERVAL_MS}; using {SENSORS_MIN_INTERVAL_MS}"
                            ),
                        )
                        .with_hint("Set [sensors] interval_ms to 1000 or more."),
                    );
                }
                None => warnings.push(invalid(
                    "sensors.interval_ms",
                    v,
                    "a whole number of milliseconds",
                    &SENSORS_DEFAULT_INTERVAL_MS.to_string(),
                )),
            },
            _ => warnings.push(unknown(&format!("sensors.{k}"))),
        }
    }
}

fn load_gigabyte_gpu(
    value: &toml::Value,
    out: &mut GigabyteGpuConfig,
    warnings: &mut Vec<Warning>,
) {
    use lightsmith_drivers::gpu_i2c::{gigabyte::LayoutChoice, parse_subsystem};
    let Some(t) = expect_table("gigabyte_gpu", value, warnings) else {
        return;
    };
    for (k, v) in t {
        if k != "layout" {
            warnings.push(unknown(&format!("gigabyte_gpu.{k}")));
            continue;
        }
        let Some(layouts) = expect_table("gigabyte_gpu.layout", v, warnings) else {
            continue;
        };
        for (sub, layout) in layouts {
            let key = format!("gigabyte_gpu.layout.\"{sub}\"");
            let Ok(id) = parse_subsystem(sub) else {
                warnings.push(
                    warning(
                        "config_invalid",
                        format!("{key}: not a PCI subsystem id; entry ignored"),
                    )
                    .with_hint(
                        "Keys are subsystem ids such as \"1458:4183\" (see the GPU's model).",
                    ),
                );
                continue;
            };
            match layout.as_str().and_then(LayoutChoice::from_name) {
                Some(choice) => {
                    out.layouts.insert(id, choice);
                }
                None => warnings.push(
                    invalid(&key, layout, "a layout name", "the built-in layout")
                        .with_hint(&format!("Layouts: {}.", LayoutChoice::names())),
                ),
            }
        }
    }
}

fn load_rongyuan(value: &toml::Value, out: &mut RongyuanConfig, warnings: &mut Vec<Warning>) {
    use lightsmith_drivers::hid::rongyuan::parse_vid_pid;
    let Some(t) = expect_table("rongyuan", value, warnings) else {
        return;
    };
    for (k, v) in t {
        if k != "swap_color_flag" {
            warnings.push(unknown(&format!("rongyuan.{k}")));
            continue;
        }
        let Some(entries) = v.as_array() else {
            warnings.push(invalid(
                "rongyuan.swap_color_flag",
                v,
                "an array of \"vid:pid\" strings",
                "[]",
            ));
            continue;
        };
        for (i, entry) in entries.iter().enumerate() {
            let key = format!("rongyuan.swap_color_flag[{i}]");
            match entry.as_str().map(parse_vid_pid) {
                Some(Ok(vp)) => {
                    out.swap_color_flag.insert(vp);
                }
                _ => warnings.push(
                    warning(
                        "config_invalid",
                        format!("{key}: not a USB \"vid:pid\" string; entry ignored"),
                    )
                    .with_hint("Write entries as \"<vid>:<pid>\" in hex, e.g. \"3151:4015\"."),
                ),
            }
        }
    }
}

fn load_openrgb(value: &toml::Value, out: &mut OpenRgbConfig, warnings: &mut Vec<Warning>) {
    let Some(t) = expect_table("openrgb", value, warnings) else {
        return;
    };
    let default = OpenRgbConfig::default();
    for (k, v) in t {
        match k.as_str() {
            "enabled" => match v.as_bool() {
                Some(b) => out.enabled = b,
                None => warnings.push(invalid("openrgb.enabled", v, "a boolean", "false")),
            },
            "host" => match v.as_str().map(str::trim) {
                Some(h) if !h.is_empty() => out.host = h.to_owned(),
                _ => warnings.push(invalid(
                    "openrgb.host",
                    v,
                    "a host name or IP address",
                    &default.host,
                )),
            },
            "port" => match v.as_integer().and_then(|n| u16::try_from(n).ok()) {
                Some(p) if p > 0 => out.port = p,
                _ => warnings.push(invalid(
                    "openrgb.port",
                    v,
                    "a port number from 1 to 65535",
                    &default.port.to_string(),
                )),
            },
            _ => warnings.push(unknown(&format!("openrgb.{k}"))),
        }
    }
}

/// `[smbus]`: `enabled`, `allow_remap`, `piix4_aux_port` (all default false) and
/// `module_dirs` (absolute folders holding the PawnIO SMBus module files).
fn load_smbus(value: &toml::Value, out: &mut SmbusConfig, warnings: &mut Vec<Warning>) {
    let Some(t) = expect_table("smbus", value, warnings) else {
        return;
    };
    for (k, v) in t {
        match k.as_str() {
            "enabled" => match v.as_bool() {
                Some(b) => out.enabled = b,
                None => warnings.push(invalid("smbus.enabled", v, "a boolean", "false")),
            },
            "allow_remap" => match v.as_bool() {
                Some(b) => out.allow_remap = b,
                None => warnings.push(invalid("smbus.allow_remap", v, "a boolean", "false")),
            },
            "piix4_aux_port" => match v.as_bool() {
                Some(b) => out.piix4_aux_port = b,
                None => warnings.push(invalid("smbus.piix4_aux_port", v, "a boolean", "false")),
            },
            "module_dirs" => {
                let dirs: Option<Vec<std::path::PathBuf>> = v.as_array().and_then(|a| {
                    a.iter()
                        .map(|d| {
                            d.as_str()
                                .map(std::path::PathBuf::from)
                                .filter(|p| p.is_absolute())
                        })
                        .collect()
                });
                match dirs {
                    Some(d) => out.module_dirs = d,
                    None => warnings.push(invalid(
                        "smbus.module_dirs",
                        v,
                        "an array of absolute folder paths",
                        "[]",
                    )),
                }
            }
            _ => warnings.push(unknown(&format!("smbus.{k}"))),
        }
    }
}

/// `[govee]`, `[elgato]` or `[nanoleaf]` (add-broad-device-support D9).
fn load_net_light(
    section: &str,
    value: &toml::Value,
    out: &mut NetLightConfig,
    warnings: &mut Vec<Warning>,
) {
    let Some(t) = expect_table(section, value, warnings) else {
        return;
    };
    for (k, v) in t {
        match k.as_str() {
            "enabled" => match v.as_bool() {
                Some(b) => out.enabled = b,
                None => warnings.push(invalid(
                    &format!("{section}.enabled"),
                    v,
                    "a boolean",
                    "false",
                )),
            },
            "discovery" => match v.as_bool() {
                Some(b) => out.discovery = b,
                None => warnings.push(invalid(
                    &format!("{section}.discovery"),
                    v,
                    "a boolean",
                    "true",
                )),
            },
            "device" => {
                let Some(entries) = v.as_array() else {
                    warnings.push(invalid(
                        &format!("{section}.device"),
                        v,
                        "an array of tables",
                        "none",
                    ));
                    continue;
                };
                for (i, entry) in entries.iter().enumerate() {
                    if let Some(d) = load_net_light_device(section, i, entry, warnings) {
                        out.device.push(d);
                    }
                }
            }
            _ => warnings.push(unknown(&format!("{section}.{k}"))),
        }
    }
}

fn load_net_light_device(
    section: &str,
    index: usize,
    value: &toml::Value,
    warnings: &mut Vec<Warning>,
) -> Option<NetLightDeviceConfig> {
    let key = format!("{section}.device[{index}]");
    let t = expect_table(&key, value, warnings)?;
    let host = match t.get("host").map(|h| h.as_str().map(str::trim)) {
        Some(Some(h)) if !h.is_empty() => h.to_owned(),
        _ => {
            warnings.push(
                warning(
                    "config_invalid",
                    format!("{key}.host: missing or empty host; entry ignored"),
                )
                .with_hint(&format!(
                    "Each [[{section}.device]] needs host = \"<ip-or-hostname>\"."
                )),
            );
            return None;
        }
    };
    let mut d = NetLightDeviceConfig {
        host,
        name: None,
        token: None,
    };
    for (k, v) in t {
        match k.as_str() {
            "host" => {}
            "name" => match v.as_str() {
                Some(n) if !n.trim().is_empty() => d.name = Some(n.trim().to_owned()),
                _ => warnings.push(invalid(&format!("{key}.name"), v, "a string", "none")),
            },
            "token" if section == "nanoleaf" => match v.as_str() {
                Some(s) if !s.trim().is_empty() => d.token = Some(s.trim().to_owned()),
                _ => warnings.push(invalid(
                    &format!("{key}.token"),
                    v,
                    "a non-empty string",
                    "none",
                )),
            },
            _ => warnings.push(unknown(&format!("{key}.{k}"))),
        }
    }
    Some(d)
}

fn load_drivers(value: &toml::Value, out: &mut DriversSection, warnings: &mut Vec<Warning>) {
    let Some(t) = expect_table("drivers", value, warnings) else {
        return;
    };
    let names = |key: &str, v: &toml::Value, warnings: &mut Vec<Warning>| -> Vec<String> {
        let list = v.as_array().and_then(|a| {
            a.iter()
                .map(|x| x.as_str().map(|s| s.trim().to_owned()))
                .collect::<Option<Vec<String>>>()
        });
        match list {
            Some(list) => list.into_iter().filter(|s| !s.is_empty()).collect(),
            None => {
                warnings.push(invalid(key, v, "an array of driver names", "none"));
                Vec::new()
            }
        }
    };
    for (k, v) in t {
        match k.as_str() {
            "experimental" => match v.as_bool() {
                Some(b) => out.experimental = b,
                None => warnings.push(invalid("drivers.experimental", v, "a boolean", "false")),
            },
            "user_packs" => match v.as_bool() {
                Some(b) => out.user_packs = b,
                None => warnings.push(invalid("drivers.user_packs", v, "a boolean", "false")),
            },
            "enable" => out.enable = names("drivers.enable", v, warnings),
            "disable" => out.disable = names("drivers.disable", v, warnings),
            _ => warnings.push(unknown(&format!("drivers.{k}"))),
        }
    }
}

fn load_zones(value: &toml::Value, out: &mut ZonesConfig, warnings: &mut Vec<Warning>) {
    let Some(t) = expect_table("zones", value, warnings) else {
        return;
    };
    for (id, zones) in t {
        let key = format!("zones.\"{id}\"");
        let Some(zones) = expect_table(&key, zones, warnings) else {
            continue;
        };
        let entry = out.entry(id.clone()).or_default();
        for (zone, n) in zones {
            match n.as_integer().and_then(|n| usize::try_from(n).ok()) {
                Some(n) => {
                    entry.insert(zone.clone(), n);
                }
                None => warnings.push(invalid(
                    &format!("{key}.\"{zone}\""),
                    n,
                    "a non-negative LED count",
                    "the driver default",
                )),
            }
        }
    }
}

fn load_hid(value: &toml::Value, out: &mut HidConfig, warnings: &mut Vec<Warning>) {
    let Some(t) = expect_table("hid", value, warnings) else {
        return;
    };
    let default = HidConfig::default();
    for (k, v) in t {
        match k.as_str() {
            "debounce_ms" => match v.as_integer().and_then(|n| u64::try_from(n).ok()) {
                Some(n) => out.debounce_ms = n,
                None => warnings.push(invalid(
                    "hid.debounce_ms",
                    v,
                    "a non-negative integer",
                    &default.debounce_ms.to_string(),
                )),
            },
            "msi_mysticlight" => {
                let Some(zones) = expect_table("hid.msi_mysticlight", v, warnings) else {
                    continue;
                };
                for (zone, n) in zones {
                    match n.as_integer().and_then(|n| usize::try_from(n).ok()) {
                        Some(n) if n <= 240 => {
                            out.msi_mysticlight.insert(zone.clone(), n);
                        }
                        _ => warnings.push(invalid(
                            &format!("hid.msi_mysticlight.{zone}"),
                            n,
                            "an LED count from 0 to 240",
                            "the count read from the controller",
                        )),
                    }
                }
            }
            _ => warnings.push(unknown(&format!("hid.{k}"))),
        }
    }
}

fn load_wled(value: &toml::Value, out: &mut WledConfig, warnings: &mut Vec<Warning>) {
    let Some(t) = expect_table("wled", value, warnings) else {
        return;
    };
    for (k, v) in t {
        match k.as_str() {
            "discovery" => match v.as_bool() {
                Some(b) => out.discovery = b,
                None => warnings.push(invalid("wled.discovery", v, "a boolean", "true")),
            },
            "device" => {
                let Some(entries) = v.as_array() else {
                    warnings.push(invalid("wled.device", v, "an array of tables", "none"));
                    continue;
                };
                for (i, entry) in entries.iter().enumerate() {
                    if let Some(d) = load_wled_device(i, entry, warnings) {
                        out.device.push(d);
                    }
                }
            }
            _ => warnings.push(unknown(&format!("wled.{k}"))),
        }
    }
}

fn load_wled_device(
    index: usize,
    value: &toml::Value,
    warnings: &mut Vec<Warning>,
) -> Option<WledDeviceConfig> {
    let key = format!("wled.device[{index}]");
    let t = expect_table(&key, value, warnings)?;
    let host = match t.get("host").map(|h| h.as_str().map(str::trim)) {
        Some(Some(h)) if !h.is_empty() => h.to_owned(),
        _ => {
            warnings.push(
                warning(
                    "config_invalid",
                    format!("{key}.host: missing or empty host; entry ignored"),
                )
                .with_hint("Each [[wled.device]] needs host = \"<ip-or-hostname>\"."),
            );
            return None;
        }
    };
    let mut d = WledDeviceConfig {
        host,
        name: None,
        keepalive_ms: None,
    };
    for (k, v) in t {
        match k.as_str() {
            "host" => {}
            "name" => match v.as_str() {
                Some(n) if !n.trim().is_empty() => d.name = Some(n.trim().to_owned()),
                _ => warnings.push(invalid(&format!("{key}.name"), v, "a string", "none")),
            },
            "keepalive_ms" => match v.as_integer().and_then(|n| u64::try_from(n).ok()) {
                Some(n) if n > 0 => d.keepalive_ms = Some(n),
                _ => warnings.push(invalid(
                    &format!("{key}.keepalive_ms"),
                    v,
                    "a positive integer",
                    "the driver default",
                )),
            },
            _ => warnings.push(unknown(&format!("{key}.{k}"))),
        }
    }
    Some(d)
}

fn load_daemon(value: &toml::Value, out: &mut DaemonConfig, warnings: &mut Vec<Warning>) {
    let Some(t) = expect_table("daemon", value, warnings) else {
        return;
    };
    for (k, v) in t {
        match k.as_str() {
            "log_level" => match v.as_str() {
                Some(s) if !s.trim().is_empty() => out.log_level = s.trim().to_owned(),
                _ => warnings.push(invalid(
                    "daemon.log_level",
                    v,
                    "a log filter string",
                    "info",
                )),
            },
            _ => warnings.push(unknown(&format!("daemon.{k}"))),
        }
    }
}

fn load_on_exit(value: &toml::Value, out: &mut OnExitConfig, warnings: &mut Vec<Warning>) {
    let Some(t) = expect_table("on_exit", value, warnings) else {
        return;
    };
    for (k, v) in t {
        match k.as_str() {
            "default" => match v.as_str().map(OnExit::from_str) {
                Some(Ok(b)) => out.default = b,
                _ => warnings.push(invalid(
                    "on_exit.default",
                    v,
                    "one of keep, off, mode:<name>",
                    "keep",
                )),
            },
            "devices" => {
                let Some(devices) = expect_table("on_exit.devices", v, warnings) else {
                    continue;
                };
                for (id, behavior) in devices {
                    let key = format!("on_exit.devices.\"{id}\"");
                    let Ok(device_id) = DeviceId::from_str(id) else {
                        warnings.push(
                            warning(
                                "config_invalid",
                                format!("{key}: '{id}' is not a valid device id; entry ignored"),
                            )
                            .with_hint("Device ids look like virtual:0000:0001:strip0."),
                        );
                        continue;
                    };
                    match behavior.as_str().map(OnExit::from_str) {
                        Some(Ok(b)) => {
                            out.devices.insert(device_id, b);
                        }
                        _ => warnings.push(invalid(
                            &key,
                            behavior,
                            "one of keep, off, mode:<name>",
                            "the [on_exit] default",
                        )),
                    }
                }
            }
            _ => warnings.push(unknown(&format!("on_exit.{k}"))),
        }
    }
}

fn load_virtual(value: &toml::Value, out: &mut VirtualConfig, warnings: &mut Vec<Warning>) {
    if expect_table("virtual", value, warnings).is_none() {
        return;
    }
    match VirtualConfig::deserialize(value.clone()) {
        Ok(cfg) => match cfg.validate() {
            Ok(()) => *out = cfg,
            Err(err) => warnings.push(warning(
                "config_invalid",
                format!(
                    "virtual: {}; using the default virtual configuration",
                    err.message()
                ),
            )),
        },
        Err(err) => warnings.push(warning(
            "config_invalid",
            format!(
                "virtual: {}; using the default virtual configuration",
                err.to_string().trim()
            ),
        )),
    }
}

fn expect_table<'a>(
    key: &str,
    value: &'a toml::Value,
    warnings: &mut Vec<Warning>,
) -> Option<&'a toml::Table> {
    match value.as_table() {
        Some(t) => Some(t),
        None => {
            warnings.push(invalid(key, value, "a table", "defaults"));
            None
        }
    }
}

fn warning(code: &str, message: String) -> Warning {
    Warning {
        code: code.to_owned(),
        message,
        hint: None,
    }
}

trait WithHint {
    fn with_hint(self, hint: &str) -> Self;
}

impl WithHint for Warning {
    fn with_hint(mut self, hint: &str) -> Self {
        self.hint = Some(hint.to_owned());
        self
    }
}

fn invalid(key: &str, value: &toml::Value, expected: &str, default: &str) -> Warning {
    warning(
        "config_invalid",
        format!(
            "{key}: expected {expected}, got {} {value}; using default {default}",
            value.type_str()
        ),
    )
}

fn unknown(key: &str) -> Warning {
    warning(
        "config_unknown_key",
        format!("unknown config key '{key}' ignored"),
    )
}

fn line_col(text: &str, offset: usize) -> (usize, usize) {
    let prefix = &text[..offset.min(text.len())];
    let line = prefix.matches('\n').count() + 1;
    let col = prefix.rsplit('\n').next().map_or(0, |l| l.chars().count()) + 1;
    (line, col)
}

fn log_warnings(warnings: &[Warning]) {
    for w in warnings {
        tracing::warn!(code = %w.code, "{}", w.message);
    }
}

#[cfg(test)]
mod drivers_tests {
    use super::*;
    use lightsmith_drivers::Stability;

    #[test]
    fn defaults_allow_verified_only() {
        let (cfg, warnings) = load_str("");
        assert!(warnings.is_empty());
        let gate = cfg.drivers.gate();
        assert!(gate.allows_named("msi_mysticlight", Stability::Verified));
        assert!(!gate.allows_named("razer_chroma", Stability::Experimental));
        assert!(!cfg.drivers.user_packs);
    }

    #[test]
    fn enable_disable_and_flags() {
        let (cfg, warnings) = load_str(
            "[drivers]\nenable = [\"razer_chroma\", \" qmk_via \"]\ndisable = [\"lamparray\", \"qmk_via\"]\nuser_packs = true\n",
        );
        assert!(warnings.is_empty(), "{warnings:?}");
        let gate = cfg.drivers.gate();
        assert!(gate.allows_named("razer_chroma", Stability::Experimental));
        assert!(!gate.allows_named("qmk_via", Stability::Experimental));
        assert!(!gate.allows_named("lamparray", Stability::Verified));
        assert!(!gate.allows_named("nzxt_hue2", Stability::Experimental));
        assert!(cfg.drivers.user_packs);
        let (cfg, _) = load_str("[drivers]\nexperimental = true\n");
        assert!(
            cfg.drivers
                .gate()
                .allows_named("nzxt_hue2", Stability::Experimental)
        );
    }

    #[test]
    fn wrong_types_warn_and_fall_back() {
        let (cfg, warnings) =
            load_str("[drivers]\nexperimental = \"yes\"\nenable = \"x\"\nbogus = 1\n");
        assert_eq!(warnings.len(), 3, "{warnings:?}");
        assert_eq!(cfg.drivers, DriversSection::default());
    }
}

#[cfg(test)]
mod openrgb_tests {
    use super::*;

    #[test]
    fn openrgb_defaults_values_and_warnings() {
        let (cfg, _) = load_str("");
        assert_eq!(cfg.openrgb, OpenRgbConfig::default());
        assert!(!cfg.openrgb.enabled);
        let (cfg, warnings) =
            load_str("[openrgb]\nenabled = true\nhost = \" 10.0.0.2 \"\nport = 6743\n");
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(cfg.openrgb.enabled);
        assert_eq!(cfg.openrgb.host, "10.0.0.2");
        assert_eq!(cfg.openrgb.port, 6743);
        let (cfg, warnings) =
            load_str("[openrgb]\nenabled = 1\nhost = \"\"\nport = 70000\nbogus = 1\n");
        assert_eq!(warnings.len(), 4, "{warnings:?}");
        assert_eq!(cfg.openrgb, OpenRgbConfig::default());
    }
}

#[cfg(test)]
mod smbus_tests {
    use super::*;

    #[test]
    fn smbus_is_off_by_default() {
        let (cfg, warnings) = load_str("");
        assert!(warnings.is_empty());
        assert_eq!(cfg.smbus, SmbusConfig::default());
        assert!(!cfg.smbus.enabled);
        assert!(!cfg.smbus.allow_remap);
        assert!(!cfg.smbus.piix4_aux_port);
    }

    #[test]
    fn smbus_values_and_warnings() {
        let dir = if cfg!(windows) {
            "C:\\\\Lightsmith\\\\pawnio"
        } else {
            "/opt/lightsmith/pawnio"
        };
        let (cfg, warnings) = load_str(&format!(
            "[smbus]\nenabled = true\nallow_remap = true\npiix4_aux_port = true\nmodule_dirs = [\"{dir}\"]\n"
        ));
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(cfg.smbus.enabled);
        assert!(cfg.smbus.allow_remap);
        assert!(cfg.smbus.piix4_aux_port);
        assert_eq!(cfg.smbus.module_dirs.len(), 1);
        assert!(cfg.smbus.module_dirs[0].is_absolute());

        let (cfg, warnings) = load_str(
            "[smbus]\nenabled = \"yes\"\nallow_remap = 1\npiix4_aux_port = \"no\"\nmodule_dirs = [\"relative\"]\nbogus = 1\n",
        );
        assert_eq!(warnings.len(), 5, "{warnings:?}");
        assert_eq!(cfg.smbus, SmbusConfig::default());

        let (cfg, warnings) = load_str("smbus = 3\n");
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert_eq!(cfg.smbus, SmbusConfig::default());
    }
}

#[cfg(test)]
mod net_light_tests {
    use super::*;

    #[test]
    fn net_light_sections() {
        let (cfg, warnings) = load_str("");
        assert!(warnings.is_empty());
        for c in [&cfg.govee, &cfg.elgato, &cfg.nanoleaf] {
            assert_eq!(*c, NetLightConfig::default());
            assert!(!c.enabled && c.discovery);
        }
        let (cfg, warnings) = load_str(
            "[nanoleaf]\nenabled = true\ndiscovery = false\n[[nanoleaf.device]]\nhost = \"10.0.0.5\"\nname = \"Wall\"\ntoken = \"abc\"\n[govee]\nenabled = true\n[[govee.device]]\nhost = \"10.0.0.6\"\n",
        );
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(cfg.nanoleaf.enabled && !cfg.nanoleaf.discovery);
        assert_eq!(cfg.nanoleaf.device[0].token.as_deref(), Some("abc"));
        assert_eq!(cfg.nanoleaf.device[0].name.as_deref(), Some("Wall"));
        assert_eq!(cfg.govee.device[0].host, "10.0.0.6");
        let (cfg, warnings) = load_str(
            "[elgato]\nenabled = 1\nbogus = 1\n[[elgato.device]]\nhost = \"\"\n[[elgato.device]]\nhost = \"h\"\ntoken = \"t\"\n",
        );
        assert_eq!(warnings.len(), 4, "{warnings:?}");
        assert!(!cfg.elgato.enabled);
        assert_eq!(cfg.elgato.device.len(), 1);
        assert_eq!(cfg.elgato.device[0].token, None);
    }

    #[test]
    fn lan_light_sections() {
        let (cfg, warnings) = load_str("");
        assert!(warnings.is_empty());
        assert_eq!(cfg.lan_lights, LightsConfig::default());
        let (cfg, warnings) = load_str(
            "[lifx]\nenabled = true\ndiscovery = false\n[[lifx.device]]\nhost = \"10.0.0.7\"\nname = \"Desk\"\n[twinkly]\nenabled = true\ntoken = \"x\"\n",
        );
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(cfg.lan_lights.lifx.enabled && !cfg.lan_lights.lifx.discovery);
        assert_eq!(cfg.lan_lights.lifx.device[0].name.as_deref(), Some("Desk"));
        assert!(cfg.lan_lights.twinkly.enabled);
        assert!(!cfg.lan_lights.wiz.enabled && !cfg.lan_lights.kasa.enabled);
    }
}

#[cfg(test)]
mod gigabyte_gpu_tests {
    use super::*;
    use lightsmith_drivers::gpu_i2c::gigabyte::{Layout, LayoutChoice};

    #[test]
    fn layout_overrides() {
        let (cfg, warnings) = load_str("");
        assert!(warnings.is_empty());
        assert!(cfg.gigabyte_gpu.layouts.is_empty());
        let (cfg, warnings) = load_str(
            "[gigabyte_gpu.layout]\n\"1458:4183\" = \"gaming\"\n\"1458:41CA\" = \"none\"\n",
        );
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(
            cfg.gigabyte_gpu.layouts.get(&(0x1458, 0x4183)),
            Some(&LayoutChoice::Layout(Layout::Gaming))
        );
        assert_eq!(
            cfg.gigabyte_gpu.layouts.get(&(0x1458, 0x41ca)),
            Some(&LayoutChoice::Disabled)
        );
        // Bad keys, bad values and unknown keys warn and are ignored.
        let (cfg, warnings) = load_str(
            "[gigabyte_gpu]\nbogus = 1\n[gigabyte_gpu.layout]\n\"4183\" = \"gaming\"\n\"1458:4183\" = \"rainbow\"\n\"1458:4184\" = 3\n",
        );
        assert_eq!(warnings.len(), 4, "{warnings:?}");
        assert!(cfg.gigabyte_gpu.layouts.is_empty());
        assert!(
            warnings
                .iter()
                .any(|w| w.hint.as_deref().is_some_and(|h| h.contains("all_zones")))
        );
        let (_, warnings) = load_str("[gigabyte_gpu]\nlayout = \"gaming\"\n");
        assert_eq!(warnings.len(), 1, "{warnings:?}");
    }
}

#[cfg(test)]
mod rongyuan_tests {
    use super::*;

    #[test]
    fn swap_color_flag_parsing_and_warnings() {
        let (cfg, warnings) = load_str("");
        assert!(warnings.is_empty());
        assert!(cfg.rongyuan.swap_color_flag.is_empty());

        let (cfg, warnings) =
            load_str("[rongyuan]\nswap_color_flag = [\"3151:4015\", \" 3151:502D \"]\n");
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(cfg.rongyuan.swaps_color_flag(0x3151, 0x4015));
        assert!(cfg.rongyuan.swaps_color_flag(0x3151, 0x502D));
        assert!(!cfg.rongyuan.swaps_color_flag(0x3151, 0x5030));

        // Bad entries and unknown keys warn and are ignored while valid entries stay.
        let (cfg, warnings) = load_str(
            "[rongyuan]\nbogus = 1\nswap_color_flag = [\"3151:4015\", \"bad\", \"3151:40\", 123]\n",
        );
        assert_eq!(warnings.len(), 4, "{warnings:?}");
        assert!(cfg.rongyuan.swaps_color_flag(0x3151, 0x4015));
        assert_eq!(cfg.rongyuan.swap_color_flag.len(), 1);

        let (cfg, warnings) = load_str("[rongyuan]\nswap_color_flag = \"3151:4015\"\n");
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(cfg.rongyuan.swap_color_flag.is_empty());

        let (cfg, warnings) = load_str("rongyuan = true\n");
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(cfg.rongyuan.swap_color_flag.is_empty());
    }
}

#[cfg(test)]
mod adlx_sensor_tests {
    use super::*;

    #[test]
    fn sensors_adlx_key() {
        let (cfg, warnings) = load_str("");
        assert!(warnings.is_empty());
        assert!(cfg.sensors.adlx);
        let (cfg, warnings) = load_str("[sensors]\nadlx = false\n");
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(!cfg.sensors.adlx);
        let (cfg, warnings) = load_str("[sensors]\nadlx = \"no\"\n");
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(cfg.sensors.adlx);
    }
}

#[cfg(test)]
mod hue_tests {
    use super::*;

    #[test]
    fn hue_defaults_values_and_warnings() {
        let (cfg, warnings) = load_str("");
        assert!(warnings.is_empty());
        assert_eq!(cfg.hue, default_hue());
        assert!(!cfg.hue.enabled && cfg.hue.discovery && cfg.hue.bridges.is_empty());

        let (cfg, warnings) = load_str(
            "[hue]\nenabled = true\ndiscovery = false\n[[hue.bridge]]\nhost = \" 192.168.1.2 \"\n[[hue.bridge]]\nhost = \"hue.local\"\n",
        );
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(cfg.hue.enabled && !cfg.hue.discovery);
        assert_eq!(
            cfg.hue.bridges,
            [
                HueBridgeConfig {
                    host: "192.168.1.2".to_owned()
                },
                HueBridgeConfig {
                    host: "hue.local".to_owned()
                },
            ]
        );

        // Wrong types warn and fall back; unknown keys warn. (`toml` tables are iterated in
        // key order, so the warnings are compared regardless of their order.)
        let (cfg, warnings) = load_str(
            "[hue]\nenabled = 1\ndiscovery = \"yes\"\nbogus = 1\n[[hue.bridge]]\nhost = \"\"\n[[hue.bridge]]\nhost = \"h\"\nname = \"Kitchen\"\n",
        );
        assert_eq!(warnings.len(), 5, "{warnings:?}");
        let mut codes: Vec<&str> = warnings.iter().map(|w| w.code.as_str()).collect();
        codes.sort_unstable();
        assert_eq!(
            codes,
            [
                "config_invalid",
                "config_invalid",
                "config_invalid",
                "config_unknown_key",
                "config_unknown_key",
            ]
        );
        let messages: Vec<String> = warnings.iter().map(|w| w.message.clone()).collect();
        for part in [
            "hue.enabled",
            "hue.discovery",
            "hue.bridge[0].host",
            "hue.bridge[1].name",
            "'hue.bogus'",
        ] {
            assert!(
                messages.iter().any(|m| m.contains(part)),
                "no warning mentions {part}: {messages:?}"
            );
        }
        assert_eq!(
            cfg.hue,
            HueConfig {
                bridges: vec![HueBridgeConfig {
                    host: "h".to_owned()
                }],
                ..default_hue()
            }
        );
        assert!(!cfg.hue.enabled && cfg.hue.discovery);

        // A section that is not a table, or a `bridge` that is not an array, keeps the defaults.
        let (cfg, warnings) = load_str("hue = true\n");
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert_eq!(cfg.hue, default_hue());
        let (cfg, warnings) = load_str("[hue]\nbridge = \"192.168.1.2\"\n");
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert_eq!(cfg.hue, default_hue());
    }
}
