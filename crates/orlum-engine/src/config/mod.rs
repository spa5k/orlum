// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! `config.toml` loader: typed sections, lenient validation and warnings (design D9).
//!
//! Loading never fails. A bad value falls back to its default with `config_invalid`, an
//! unknown key gives `config_unknown_key`, unparseable TOML gives `config_parse_error` with
//! all defaults, and a newer `schema` gives `config_unsupported_schema` with all defaults.
//!
//! One file per section; the typed readers they share (and the warnings) are in [`field`].

use std::collections::BTreeMap;
use std::path::Path;

use orlum_core::{Error, Result};
use orlum_drivers::hid::HidConfig;
use orlum_drivers::hid::rongyuan::RongyuanConfig;
use orlum_drivers::net::WledConfig;
use orlum_drivers::net::hue::HueConfig;
use orlum_drivers::net::lights::{LightsConfig, NetLightConfig};
use orlum_drivers::net::openrgb::OpenRgbConfig;
use orlum_drivers::smbus::SmbusConfig;
use orlum_drivers::virt::VirtualConfig;
use orlum_proto::types::Warning;

mod buses;
mod daemon;
mod drivers;
pub(crate) mod field;
mod gigabyte_gpu;
mod hid;
mod hue;
mod net_light;
mod on_exit;
mod openrgb;
#[cfg(not(windows))]
mod platform;
mod rongyuan;
mod sensors;
mod smbus;
#[cfg(test)]
mod tests;
mod virt;
mod wled;
mod zones;

pub use self::buses::BusesConfig;
pub use self::daemon::DaemonConfig;
pub use self::drivers::DriversSection;
use self::field::{WithHint, invalid, unknown, warning};
pub use self::gigabyte_gpu::GigabyteGpuConfig;
pub use self::on_exit::{OnExit, OnExitConfig};
pub use self::sensors::{SENSORS_DEFAULT_INTERVAL_MS, SENSORS_MIN_INTERVAL_MS, SensorsConfig};
pub use self::zones::ZonesConfig;

/// Highest `config.toml` schema this build understands.
pub const SUPPORTED_SCHEMA: i64 = 1;

/// Top-level sections owned by later changes. They are kept raw (no unknown-key warnings);
/// their owners validate them through [`EngineConfig::section`].
pub const RAW_SECTIONS: &[&str] = &["hid", "wled", "effects"];

/// `[engine]`: reserved for engine tuning knobs (none defined yet).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EngineSection {}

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
            let position = err.span().map_or_default(|span| {
                let (line, col) = line_col(text, span.start);
                format!(" at line {line}, column {col}")
            });
            let detail = err.message().trim().to_owned();
            warnings.push(
                warning(
                    "config_parse_error",
                    format!(
                        "config.toml is not valid TOML{position}: {detail}; using all defaults"
                    ),
                )
                .with_hint("Fix the file and restart Orlum."),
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
            "buses" => buses::load(value, &mut cfg.buses, &mut warnings),
            "engine" => {
                if let Some(t) = field::table("engine", value, &mut warnings) {
                    for k in t.keys() {
                        warnings.push(unknown(&format!("engine.{k}")));
                    }
                }
            }
            "daemon" => daemon::load(value, &mut cfg.daemon, &mut warnings),
            "on_exit" => on_exit::load(value, &mut cfg.on_exit, &mut warnings),
            "virtual" => virt::load(value, &mut cfg.r#virtual, &mut warnings),
            "zones" => zones::load(value, &mut cfg.zones, &mut warnings),
            "sensors" => sensors::load(value, &mut cfg.sensors, &mut warnings),
            "drivers" => drivers::load(value, &mut cfg.drivers, &mut warnings),
            "openrgb" => openrgb::load(value, &mut cfg.openrgb, &mut warnings),
            "govee" => net_light::load("govee", value, &mut cfg.govee, &mut warnings),
            "elgato" => net_light::load("elgato", value, &mut cfg.elgato, &mut warnings),
            "nanoleaf" => net_light::load("nanoleaf", value, &mut cfg.nanoleaf, &mut warnings),
            "gigabyte_gpu" => gigabyte_gpu::load(value, &mut cfg.gigabyte_gpu, &mut warnings),
            "rongyuan" => rongyuan::load(value, &mut cfg.rongyuan, &mut warnings),
            "hue" => hue::load(value, &mut cfg.hue, &mut warnings),
            "smbus" => smbus::load(value, &mut cfg.smbus, &mut warnings),
            name if LightsConfig::LAN_SECTIONS.contains(&name) => {
                if let Some(out) = cfg.lan_lights.section_mut(name) {
                    net_light::load(name, value, out, &mut warnings);
                }
            }
            "bridges" => crate::bridge::config::load(value, &mut cfg.bridges, &mut warnings),
            name if RAW_SECTIONS.contains(&name) => {
                match name {
                    "hid" => hid::load(value, &mut cfg.hid, &mut warnings),
                    "wled" => wled::load(value, &mut cfg.wled, &mut warnings),
                    _ => {}
                }
                cfg.raw_sections.insert(name.to_owned(), value.clone());
            }
            other => warnings.push(unknown(other)),
        }
    }
    #[cfg(not(windows))]
    platform::windows_only(&cfg, &mut warnings);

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
        hue: hue::default_hue(),
        ..EngineConfig::default()
    }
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
