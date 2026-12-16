// SPDX-License-Identifier: GPL-3.0-or-later
//! Device capabilities and full hardware device description.

use std::collections::HashSet;
use std::ops::Range;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::color::OutputFormat;
use crate::error::{Error, Result};
use crate::id::DeviceId;
use crate::kind::DeviceKind;
use crate::mode::ModeInfo;
use crate::property::PropertySpec;
use crate::zone::Zone;

/// Capabilities advertised by a lighting device.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Caps {
    pub direct: bool,
    pub per_led: bool,
    pub hardware_brightness: bool,
    pub resizable_zones: bool,
    pub save_to_flash: bool,
    pub hardware_modes: bool,
    pub output_format: OutputFormat,
}

/// Full static and structural description of a lighting device.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeviceInfo {
    pub id: DeviceId,
    pub kind: DeviceKind,
    pub vendor: String,
    pub name: String,
    pub location: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub serial: Option<String>,
    pub zones: Vec<Zone>,
    #[serde(default)]
    pub modes: Vec<ModeInfo>,
    pub caps: Caps,
    #[serde(rename = "min_frame_interval_ms", with = "duration_ms")]
    pub min_frame_interval: Duration,
    #[serde(
        rename = "keepalive_interval_ms",
        default,
        skip_serializing_if = "Option::is_none",
        with = "option_duration_ms"
    )]
    pub keepalive_interval: Option<Duration>,
    /// Driver-supplied stable model key, set only where bus, VID and PID do not identify
    /// the product (e.g. the motherboard name; add-device-catalog-assets D6).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Firmware version text, when the driver knows it (add-device-capabilities D2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub firmware_version: Option<String>,
    /// Non-lighting capability descriptors (add-device-capabilities D1). Empty for
    /// lighting-only devices.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub properties: Vec<PropertySpec>,
}

impl DeviceInfo {
    /// A description with the required identity fields. Everything else starts empty: no
    /// serial, zones, modes, model, firmware version or properties, default [`Caps`], no
    /// frame interval limit and no keepalive. Set the rest with the `with_*` methods.
    pub fn new(
        id: DeviceId,
        kind: DeviceKind,
        vendor: impl Into<String>,
        name: impl Into<String>,
        location: impl Into<String>,
    ) -> Self {
        Self {
            id,
            kind,
            vendor: vendor.into(),
            name: name.into(),
            location: location.into(),
            serial: None,
            zones: Vec::new(),
            modes: Vec::new(),
            caps: Caps::default(),
            min_frame_interval: Duration::ZERO,
            keepalive_interval: None,
            model: None,
            firmware_version: None,
            properties: Vec::new(),
        }
    }

    /// Set the serial number.
    pub fn with_serial(mut self, serial: Option<String>) -> Self {
        self.serial = serial;
        self
    }

    /// Set the zones, in frame order.
    pub fn with_zones(mut self, zones: Vec<Zone>) -> Self {
        self.zones = zones;
        self
    }

    /// Set the hardware modes.
    pub fn with_modes(mut self, modes: Vec<ModeInfo>) -> Self {
        self.modes = modes;
        self
    }

    /// Set the capabilities.
    pub const fn with_caps(mut self, caps: Caps) -> Self {
        self.caps = caps;
        self
    }

    /// Set the shortest interval between two frames.
    pub const fn with_min_frame_interval(mut self, interval: Duration) -> Self {
        self.min_frame_interval = interval;
        self
    }

    /// Set how often the last frame is resent while nothing changes.
    pub const fn with_keepalive_interval(mut self, interval: Option<Duration>) -> Self {
        self.keepalive_interval = interval;
        self
    }

    /// Set the driver-supplied model key.
    pub fn with_model(mut self, model: Option<String>) -> Self {
        self.model = model;
        self
    }

    /// Set the firmware version text.
    pub fn with_firmware_version(mut self, version: Option<String>) -> Self {
        self.firmware_version = version;
        self
    }

    /// Set the non-lighting property descriptors.
    pub fn with_properties(mut self, properties: Vec<PropertySpec>) -> Self {
        self.properties = properties;
        self
    }

    /// Total LED count across all zones in zone order.
    pub fn led_count(&self) -> usize {
        self.zones.iter().map(|z| z.leds().len()).sum()
    }

    /// Starting LED offset in the concatenated device frame for each zone.
    pub fn zone_offsets(&self) -> Vec<usize> {
        let mut offset = 0usize;
        let mut offsets = Vec::with_capacity(self.zones.len());
        for zone in &self.zones {
            offsets.push(offset);
            offset += zone.leds().len();
        }
        offsets
    }

    /// Look up a zone by exact name, failing with `not_found` if absent.
    pub fn zone_by_name(&self, name: &str) -> Result<&Zone> {
        self.zones.iter().find(|z| z.name() == name).ok_or_else(|| {
            Error::not_found(format!("zone '{name}' not found on device '{}'", self.id))
        })
    }

    /// Look up the concatenated frame LED index range of a zone by exact name.
    pub fn zone_range(&self, name: &str) -> Result<Range<usize>> {
        let mut offset = 0usize;
        for zone in &self.zones {
            let len = zone.leds().len();
            if zone.name() == name {
                return Ok(offset..offset + len);
            }
            offset += len;
        }
        Err(Error::not_found(format!(
            "zone '{name}' not found on device '{}'",
            self.id
        )))
    }

    /// Look up a hardware mode by exact name, returning `(index, &ModeInfo)`.
    pub fn mode_by_name(&self, name: &str) -> Result<(usize, &ModeInfo)> {
        self.modes
            .iter()
            .enumerate()
            .find(|(_, m)| m.name == name)
            .ok_or_else(|| {
                Error::not_found(format!("mode '{name}' not found on device '{}'", self.id))
            })
    }

    /// Look up a hardware mode by name case-insensitively, returning `(index, &ModeInfo)`.
    pub fn mode_by_name_ignore_case(&self, name: &str) -> Result<(usize, &ModeInfo)> {
        self.modes
            .iter()
            .enumerate()
            .find(|(_, m)| m.name.eq_ignore_ascii_case(name))
            .ok_or_else(|| {
                Error::not_found(format!("mode '{name}' not found on device '{}'", self.id))
            })
    }

    /// `true` for a device without zones: not a lighting target (phase 2 device model).
    pub fn is_zoneless(&self) -> bool {
        self.zones.is_empty()
    }

    /// Look up a property descriptor by id.
    pub fn property(&self, id: &str) -> Option<&PropertySpec> {
        self.properties.iter().find(|p| p.id == id)
    }

    /// Validate all structural invariants of this device description.
    pub fn validate(&self) -> Result<()> {
        let mut seen_zones = HashSet::with_capacity(self.zones.len());
        for zone in &self.zones {
            zone.validate()?;
            if !seen_zones.insert(zone.name()) {
                return Err(Error::invalid_params(format!(
                    "duplicate zone name '{}' on device '{}'",
                    zone.name(),
                    self.id
                )));
            }
        }

        if let Some(keepalive) = self.keepalive_interval
            && keepalive < self.min_frame_interval
        {
            return Err(Error::invalid_params(format!(
                "keepalive_interval ({} ms) must not be shorter than min_frame_interval ({} ms) on device '{}'",
                keepalive.as_millis(),
                self.min_frame_interval.as_millis(),
                self.id
            )));
        }

        let mut seen_props = HashSet::with_capacity(self.properties.len());
        for p in &self.properties {
            p.check()?;
            if !seen_props.insert(p.id.as_str()) {
                return Err(Error::invalid_params(format!(
                    "duplicate property id '{}' on device '{}'",
                    p.id, self.id
                )));
            }
        }

        if self.caps.direct && !self.modes.is_empty() && self.modes[0].name != "Direct" {
            return Err(Error::invalid_params(format!(
                "device '{}' supports direct frames, so mode 0 must be named 'Direct' (found '{}')",
                self.id, self.modes[0].name
            )));
        }

        Ok(())
    }
}

mod duration_ms {
    use std::time::Duration;

    use serde::{Deserialize, Deserializer, Serializer};

    pub(super) fn serialize<S: Serializer>(
        duration: &Duration,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        let ms = u64::try_from(duration.as_millis()).unwrap_or(u64::MAX);
        serializer.serialize_u64(ms)
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Duration, D::Error> {
        let ms = u64::deserialize(deserializer)?;
        Ok(Duration::from_millis(ms))
    }
}

mod option_duration_ms {
    use std::time::Duration;

    use serde::{Deserialize, Deserializer, Serializer};

    pub(super) fn serialize<S: Serializer>(
        duration: &Option<Duration>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        match duration {
            Some(d) => {
                let ms = u64::try_from(d.as_millis()).unwrap_or(u64::MAX);
                serializer.serialize_some(&ms)
            }
            None => serializer.serialize_none(),
        }
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<Duration>, D::Error> {
        let ms = Option::<u64>::deserialize(deserializer)?;
        Ok(ms.map(Duration::from_millis))
    }
}
