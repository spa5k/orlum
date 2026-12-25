// SPDX-License-Identifier: GPL-3.0-or-later
//! Non-lighting capability descriptors: `PropertySpec`, `PropertyAccess`,
//! `PropertyPersistence` (openspec change add-device-capabilities, design D1-D3).
//!
//! A device publishes a list of [`PropertySpec`]; clients render and validate from the
//! descriptors. Values reuse [`ParamValue`], restricted to `bool`, `number` and `enum`.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::params::ParamValue;

/// Well-known property ids from `openspec/config.yaml` ("Properties"). Drivers use these when
/// the meaning matches and may add others under the same group prefixes.
pub mod ids {
    pub const BATTERY_LEVEL: &str = "battery.level";
    pub const BATTERY_CHARGING: &str = "battery.charging";
    pub const CONNECTION_TYPE: &str = "connection.type";
    pub const CONNECTION_LINK: &str = "connection.link";
    pub const POINTER_DPI: &str = "pointer.dpi";
    pub const POINTER_POLLING_RATE_HZ: &str = "pointer.polling_rate_hz";
    pub const POINTER_SETTINGS_SOURCE: &str = "pointer.settings_source";
    pub const POINTER_SPEED: &str = "pointer.speed";
    pub const POINTER_LIFT_OFF: &str = "pointer.lift_off";
    pub const POINTER_WHEEL_MODE: &str = "pointer.wheel_mode";
    pub const POINTER_WHEEL_FREE_SPIN_AT: &str = "pointer.wheel_free_spin_at";
    pub const POINTER_WHEEL_FORCE: &str = "pointer.wheel_force";
    pub const POINTER_WHEEL_ACCELERATION: &str = "pointer.wheel_acceleration";
    pub const POINTER_WHEEL_SMART_REEL: &str = "pointer.wheel_smart_reel";
    pub const POINTER_WHEEL_INVERTED: &str = "pointer.wheel_inverted";
    pub const POINTER_THUMB_WHEEL_INVERTED: &str = "pointer.thumb_wheel_inverted";
    pub const LIGHTING_BRIGHTNESS: &str = "lighting.brightness";
    pub const LIGHTING_BACKLIGHT_MODE: &str = "lighting.backlight_mode";
    pub const KEYS_MEDIA_FIRST: &str = "keys.media_first";
    pub const KEYS_SWITCH_MODE: &str = "keys.switch_mode";
    pub const AUDIO_SIDETONE: &str = "audio.sidetone";
    pub const AUDIO_SIDETONE_LEVEL: &str = "audio.sidetone_level";
    pub const AUDIO_EQ_PRESET: &str = "audio.eq_preset";
    pub const MIC_GAIN: &str = "mic.gain";
    pub const MIC_MUTE: &str = "mic.mute";
    pub const MIC_MONITOR: &str = "mic.monitor";
    pub const POWER_AUTO_OFF_MINUTES: &str = "power.auto_off_minutes";
    pub const POWER_LOW_BATTERY_PERCENT: &str = "power.low_battery_percent";

    /// `buttons.<n>.action`.
    pub fn button_action(n: u32) -> String {
        format!("buttons.{n}.action")
    }

    /// `audio.eq.band<n>`.
    pub fn eq_band(n: u32) -> String {
        format!("audio.eq.band{n}")
    }

    /// `fan.<n>.rpm`.
    pub fn fan_rpm(n: u32) -> String {
        format!("fan.{n}.rpm")
    }

    /// `fan.<n>.duty` (read-only in this change, design D8).
    pub fn fan_duty(n: u32) -> String {
        format!("fan.{n}.duty")
    }

    /// `temp.<name>`.
    pub fn temp(name: &str) -> String {
        format!("temp.{name}")
    }

    /// `load.<name>`.
    pub fn load(name: &str) -> String {
        format!("load.{name}")
    }

    /// The well-known ids and id patterns, for tool descriptions and docs.
    pub const WELL_KNOWN: &[&str] = &[
        "battery.level",
        "battery.charging",
        "connection.type",
        "connection.link",
        "pointer.dpi",
        "pointer.polling_rate_hz",
        "pointer.settings_source",
        "pointer.speed",
        "pointer.lift_off",
        "pointer.wheel_mode",
        "pointer.wheel_free_spin_at",
        "pointer.wheel_force",
        "pointer.wheel_acceleration",
        "pointer.wheel_smart_reel",
        "pointer.wheel_inverted",
        "pointer.thumb_wheel_inverted",
        "buttons.<n>.action",
        "buttons.<n>.actuation",
        "buttons.<n>.rapid_trigger",
        "buttons.<n>.haptics",
        "keys.media_first",
        "keys.switch_mode",
        "keys.disable_<key>",
        "lighting.brightness",
        "lighting.backlight_mode",
        "audio.sidetone",
        "audio.sidetone_level",
        "audio.eq_preset",
        "audio.eq.band<n>",
        "mic.gain",
        "mic.mute",
        "mic.monitor",
        "power.auto_off_minutes",
        "power.low_battery_percent",
        "fan.<n>.rpm",
        "fan.<n>.duty",
        "temp.<name>",
        "load.<name>",
    ];

    /// `true` for a `buttons.<n>.action` id.
    pub fn is_button_action(id: &str) -> bool {
        id.strip_prefix("buttons.")
            .and_then(|rest| rest.strip_suffix(".action"))
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    }
}

/// Whether a property can be changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PropertyAccess {
    Read,
    ReadWrite,
}

/// Where a written value lives (design D6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PropertyPersistence {
    /// The device stores it in its own memory.
    Device,
    /// Orlum keeps it in `state.toml` and reapplies it after open and resume.
    Daemon,
    /// Momentary; nobody stores it.
    None,
}

/// Value type of a property (the wire key is `type`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PropertyType {
    Bool,
    Number,
    Enum,
}

/// Capability group a property belongs to. A client that meets a group it does not know
/// still renders the property from `label`, `type` and `access`.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PropertyGroup {
    Battery,
    Connection,
    Pointer,
    Buttons,
    Audio,
    Microphone,
    Power,
    Fans,
    Sensors,
    /// Keyboard behaviour (Fn row, keys turned off).
    Keys,
    /// Brightness and backlight kept by the device itself, apart from colours and modes.
    Lighting,
    /// A group from a newer daemon.
    #[serde(other)]
    Unknown,
}

impl PropertyGroup {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Battery => "battery",
            Self::Connection => "connection",
            Self::Pointer => "pointer",
            Self::Buttons => "buttons",
            Self::Audio => "audio",
            Self::Microphone => "microphone",
            Self::Power => "power",
            Self::Fans => "fans",
            Self::Sensors => "sensors",
            Self::Keys => "keys",
            Self::Lighting => "lighting",
            Self::Unknown => "unknown",
        }
    }
}

impl fmt::Display for PropertyGroup {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Unit of a `number` property.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PropertyUnit {
    Percent,
    Celsius,
    Rpm,
    Hz,
    Dpi,
    Db,
    Minutes,
    /// A unit from a newer daemon.
    #[serde(other)]
    Unknown,
}

impl PropertyUnit {
    /// Short display suffix (`%`, `°C`, `rpm`, ...).
    pub const fn suffix(self) -> &'static str {
        match self {
            Self::Percent => "%",
            Self::Celsius => "°C",
            Self::Rpm => "rpm",
            Self::Hz => "Hz",
            Self::Dpi => "dpi",
            Self::Db => "dB",
            Self::Minutes => "min",
            Self::Unknown => "",
        }
    }
}

/// One allowed value of an `enum` property.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PropertyOption {
    /// Stable snake_case value.
    pub value: String,
    /// Plain-English display label.
    pub label: String,
}

impl PropertyOption {
    pub fn new(value: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
        }
    }
}

/// Self-describing descriptor of one non-lighting property.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PropertySpec {
    pub id: String,
    pub group: PropertyGroup,
    pub label: String,
    pub access: PropertyAccess,
    #[serde(rename = "type")]
    pub kind: PropertyType,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<PropertyUnit>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<PropertyOption>,
    #[serde(default)]
    pub volatile: bool,
    pub persistence: PropertyPersistence,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

impl PropertySpec {
    fn base(id: &str, group: PropertyGroup, label: &str, kind: PropertyType) -> Self {
        Self {
            id: id.to_owned(),
            group,
            label: label.to_owned(),
            access: PropertyAccess::Read,
            kind,
            min: None,
            max: None,
            step: None,
            unit: None,
            options: Vec::new(),
            volatile: false,
            persistence: PropertyPersistence::None,
            hint: None,
        }
    }

    /// A read-only `bool` property (use the builder methods to change access etc.).
    pub fn boolean(id: &str, group: PropertyGroup, label: &str) -> Self {
        Self::base(id, group, label, PropertyType::Bool)
    }

    /// A read-only `number` property with an inclusive range.
    pub fn number(id: &str, group: PropertyGroup, label: &str, min: f64, max: f64) -> Self {
        let mut s = Self::base(id, group, label, PropertyType::Number);
        s.min = Some(min);
        s.max = Some(max);
        s
    }

    /// A read-only `enum` property.
    pub fn enumeration(
        id: &str,
        group: PropertyGroup,
        label: &str,
        options: Vec<PropertyOption>,
    ) -> Self {
        let mut s = Self::base(id, group, label, PropertyType::Enum);
        s.options = options;
        s
    }

    /// Make the property writable, stored as `persistence`.
    pub fn writable(mut self, persistence: PropertyPersistence) -> Self {
        self.access = PropertyAccess::ReadWrite;
        self.persistence = persistence;
        self
    }

    pub fn with_unit(mut self, unit: PropertyUnit) -> Self {
        self.unit = Some(unit);
        self
    }

    pub fn with_step(mut self, step: f64) -> Self {
        self.step = Some(step);
        self
    }

    pub fn with_hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// Mark the property as a reading that changes on its own (sensors, battery).
    pub fn volatile(mut self) -> Self {
        self.volatile = true;
        self
    }

    pub fn is_writable(&self) -> bool {
        self.access == PropertyAccess::ReadWrite
    }

    /// Verify that this descriptor is internally consistent.
    pub fn check(&self) -> Result<()> {
        if self.id.trim().is_empty()
            || !self
                .id
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'.' || b == b'_')
        {
            return Err(Error::invalid_params(format!(
                "property id '{}' must be lower-case, dot-separated",
                self.id
            )));
        }
        if self.label.trim().is_empty() {
            return Err(Error::invalid_params(format!(
                "property '{}' label cannot be empty",
                self.id
            )));
        }
        match self.kind {
            PropertyType::Number => {
                let (Some(min), Some(max)) = (self.min, self.max) else {
                    return Err(Error::invalid_params(format!(
                        "number property '{}' must state min and max",
                        self.id
                    )));
                };
                if !min.is_finite() || !max.is_finite() || min > max {
                    return Err(Error::invalid_params(format!(
                        "number property '{}' has an invalid range {min}..={max}",
                        self.id
                    )));
                }
                if let Some(step) = self.step
                    && (!step.is_finite() || step <= 0.0)
                {
                    return Err(Error::invalid_params(format!(
                        "number property '{}' step must be > 0",
                        self.id
                    )));
                }
            }
            PropertyType::Enum => {
                if self.options.is_empty() {
                    return Err(Error::invalid_params(format!(
                        "enum property '{}' must list its options",
                        self.id
                    )));
                }
            }
            PropertyType::Bool => {}
        }
        Ok(())
    }

    /// Plain-language description of the accepted values, for hints.
    pub fn accepted(&self) -> String {
        match self.kind {
            PropertyType::Bool => "true or false (also on/off)".to_owned(),
            PropertyType::Number => {
                let unit = self.unit.map_or_default(|u| format!(" {}", u.suffix()));
                let range = format!(
                    "{} to {}{unit}",
                    fmt_num(self.min.unwrap_or(f64::MIN)),
                    fmt_num(self.max.unwrap_or(f64::MAX))
                );
                match self.step {
                    Some(step) => format!("a number from {range} in steps of {}", fmt_num(step)),
                    None => format!("a number from {range}"),
                }
            }
            PropertyType::Enum => {
                let values: Vec<&str> = self.options.iter().map(|o| o.value.as_str()).collect();
                format!("one of {}", values.join(", "))
            }
        }
    }

    /// Convert a string value (CLI input, or a string sent where a bool or number belongs) to
    /// this property's type, without range checks.
    pub fn parse_value(&self, raw: &str) -> Result<ParamValue> {
        let raw = raw.trim();
        let bad = || {
            Error::invalid_params(format!(
                "'{raw}' is not a valid value for property '{}'",
                self.id
            ))
            .with_hint(format!("{} accepts {}.", self.id, self.accepted()))
        };
        match self.kind {
            PropertyType::Bool => match raw.to_ascii_lowercase().as_str() {
                "true" | "on" | "yes" | "1" => Ok(ParamValue::Bool(true)),
                "false" | "off" | "no" | "0" => Ok(ParamValue::Bool(false)),
                _ => Err(bad()),
            },
            PropertyType::Number => raw
                .parse::<f64>()
                .ok()
                .filter(|v| v.is_finite())
                .map(ParamValue::Number)
                .ok_or_else(bad),
            PropertyType::Enum => Ok(ParamValue::Enum(raw.to_owned())),
        }
    }

    /// Validate a value for a write: access, type, range, step and options (design D4).
    /// Strings are coerced to the descriptor's type first. Returns the normalized value.
    pub fn validate(&self, value: &ParamValue) -> Result<ParamValue> {
        if !self.is_writable() {
            return Err(Error::invalid_params(format!(
                "property '{}' ({}) is read-only",
                self.id, self.label
            ))
            .with_reason(crate::reason::READ_ONLY)
            .with_hint("Only properties with access `read_write` can be set."));
        }
        self.check_value(value)
    }

    /// [`PropertySpec::validate`] without the access check (used for values read back).
    pub fn check_value(&self, value: &ParamValue) -> Result<ParamValue> {
        let value = match value {
            ParamValue::Enum(s) if self.kind != PropertyType::Enum => self.parse_value(s)?,
            // Numeric option values (e.g. a polling rate) may arrive as JSON numbers.
            ParamValue::Number(v) if self.kind == PropertyType::Enum => {
                ParamValue::Enum(fmt_num(*v))
            }
            other => other.clone(),
        };
        let out_of_range = |what: String| {
            Error::invalid_params(format!("property '{}': {what}", self.id))
                .with_reason(crate::reason::OUT_OF_RANGE)
                .with_hint(format!("{} accepts {}.", self.id, self.accepted()))
        };
        match (self.kind, &value) {
            (PropertyType::Bool, ParamValue::Bool(_)) => Ok(value),
            (PropertyType::Number, ParamValue::Number(v)) => {
                let v = *v;
                if !v.is_finite() {
                    return Err(out_of_range(format!("{v} is not a finite number")));
                }
                let min = self.min.unwrap_or(f64::MIN);
                let max = self.max.unwrap_or(f64::MAX);
                if v < min {
                    return Err(out_of_range(format!(
                        "{} is below the minimum {}",
                        fmt_num(v),
                        fmt_num(min)
                    )));
                }
                if v > max {
                    return Err(out_of_range(format!(
                        "{} is above the maximum {}",
                        fmt_num(v),
                        fmt_num(max)
                    )));
                }
                if let Some(step) = self.step {
                    let n = (v - min) / step;
                    if (n - n.round()).abs() > 1e-6 {
                        return Err(out_of_range(format!(
                            "{} is not a multiple of the step {} from {}",
                            fmt_num(v),
                            fmt_num(step),
                            fmt_num(min)
                        )));
                    }
                }
                Ok(value)
            }
            (PropertyType::Enum, ParamValue::Enum(s)) => {
                if self.options.iter().any(|o| &o.value == s) {
                    Ok(value)
                } else {
                    Err(out_of_range(format!("'{s}' is not one of its options")))
                }
            }
            _ => Err(Error::invalid_params(format!(
                "property '{}' expects a {} value",
                self.id,
                match self.kind {
                    PropertyType::Bool => "bool",
                    PropertyType::Number => "number",
                    PropertyType::Enum => "enum",
                }
            ))
            .with_hint(format!("{} accepts {}.", self.id, self.accepted()))),
        }
    }

    /// Display a value with this descriptor's unit or enum label.
    pub fn display(&self, value: &ParamValue) -> String {
        match value {
            ParamValue::Bool(true) => "on".to_owned(),
            ParamValue::Bool(false) => "off".to_owned(),
            ParamValue::Number(v) => match self.unit {
                Some(PropertyUnit::Percent | PropertyUnit::Celsius) => {
                    format!("{}{}", fmt_num(*v), self.unit.map_or("", |u| u.suffix()))
                }
                Some(u) => format!("{} {}", fmt_num(*v), u.suffix()),
                None => fmt_num(*v),
            },
            ParamValue::Enum(s) => self
                .options
                .iter()
                .find(|o| &o.value == s)
                .map_or_else(|| s.clone(), |o| o.label.clone()),
            other => format!("{other:?}"),
        }
    }
}

/// Format a number without a trailing `.0` for whole values.
pub fn fmt_num(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else {
        format!("{v:.1}")
    }
}
