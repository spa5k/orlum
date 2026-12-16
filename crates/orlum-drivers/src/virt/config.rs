// SPDX-License-Identifier: GPL-3.0-or-later
//! Configuration types and validation for the `[virtual]` driver bus.

use std::collections::HashSet;
use std::fmt;
use std::str::FromStr;

use orlum_core::{DeviceId, DeviceKind, Error, OutputFormat, Result};
use serde::{Deserialize, Serialize};

/// Minimum allowed LED count for a virtual strip.
pub const STRIP_MIN_LEDS: usize = 1;
/// Maximum allowed LED count for a virtual strip.
pub const STRIP_MAX_LEDS: usize = 300;
/// Default LED count for a virtual strip.
pub const STRIP_DEFAULT_LEDS: usize = 60;
/// Default number of buttons on a virtual mouse (left, right, wheel, back, forward).
pub(super) const MOUSE_DEFAULT_BUTTONS: u32 = 5;
/// Most buttons a virtual mouse can have (an MMO mouse: three on top and a 12-key side grid).
pub(super) const MOUSE_MAX_BUTTONS: u32 = 16;
/// Default minimum frame interval in milliseconds for virtual devices.
pub const DEFAULT_MIN_FRAME_INTERVAL_MS: u64 = 16;

const VALID_VIRTUAL_KINDS_HINT: &str =
    "Valid virtual device kinds: strip, keyboard, dram, mouse, headset, system, gpu.";

/// Device archetype supported by the virtual driver.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VirtualKind {
    Strip,
    Keyboard,
    Dram,
    Mouse,
    /// Headset with battery, sidetone, equalizer and microphone properties.
    Headset,
    /// "This PC"-style sensor device: no zones, synthetic readings.
    System,
    /// Graphics card: temperature, load, memory and three fans that stop while it is cool.
    Gpu,
}

impl VirtualKind {
    /// All valid virtual device kinds.
    pub const ALL: &'static [Self] = &[
        Self::Strip,
        Self::Keyboard,
        Self::Dram,
        Self::Mouse,
        Self::Headset,
        Self::System,
        Self::Gpu,
    ];

    /// Snake_case name used in `[virtual]` configuration.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Strip => "strip",
            Self::Keyboard => "keyboard",
            Self::Dram => "dram",
            Self::Mouse => "mouse",
            Self::Headset => "headset",
            Self::System => "system",
            Self::Gpu => "gpu",
        }
    }

    /// Synthetic USB PID used in `virtual:0000:<pid4>:<serial>`.
    pub const fn pid(self) -> u16 {
        match self {
            Self::Strip => 0x0001,
            Self::Keyboard => 0x0002,
            Self::Dram => 0x0003,
            Self::Mouse => 0x0004,
            Self::Headset => 0x0005,
            Self::System => 0x0006,
            Self::Gpu => 0x0007,
        }
    }

    /// Prefix used for auto-generated serial numbers (`strip0`, `kbd0`, `dimm0`, `mouse0`).
    pub const fn serial_prefix(self) -> &'static str {
        match self {
            Self::Strip => "strip",
            Self::Keyboard => "kbd",
            Self::Dram => "dimm",
            Self::Mouse => "mouse",
            Self::Headset => "headset",
            Self::System => "system",
            Self::Gpu => "gpu",
        }
    }

    /// Corresponding core [`DeviceKind`].
    pub const fn device_kind(self) -> DeviceKind {
        match self {
            Self::Strip => DeviceKind::LedStrip,
            Self::Keyboard => DeviceKind::Keyboard,
            Self::Dram => DeviceKind::Dram,
            Self::Mouse => DeviceKind::Mouse,
            Self::Headset => DeviceKind::Headset,
            Self::System => DeviceKind::System,
            Self::Gpu => DeviceKind::Gpu,
        }
    }
}

impl fmt::Display for VirtualKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for VirtualKind {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self> {
        match s {
            "strip" => Ok(Self::Strip),
            "keyboard" => Ok(Self::Keyboard),
            "dram" => Ok(Self::Dram),
            "mouse" => Ok(Self::Mouse),
            "headset" => Ok(Self::Headset),
            "system" => Ok(Self::System),
            "gpu" => Ok(Self::Gpu),
            _ => Err(
                Error::invalid_params(format!("unknown virtual device kind '{s}'"))
                    .with_hint(VALID_VIRTUAL_KINDS_HINT),
            ),
        }
    }
}

/// Fault injection mode for a virtual device entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VirtualFault {
    /// Opening the device always fails with `device_io`.
    OpenFails,
    /// Every frame write fails with `device_io`.
    WriteFails,
    /// The first `N` frame writes succeed; subsequent writes fail with `device_io`.
    WriteFailsAfter(u64),
    /// The first `N` frame writes fail with `device_io`; subsequent writes succeed.
    WriteFailsNext(u64),
}

fn default_true() -> bool {
    true
}

fn default_min_frame_interval_ms() -> u64 {
    DEFAULT_MIN_FRAME_INTERVAL_MS
}

/// Form factor of a virtual keyboard: which keys of the full 104-key layout it reports.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum KeyboardLayout {
    /// 104 keys with a number pad.
    #[default]
    #[serde(rename = "full")]
    Full,
    /// 1800-compact: the number pad, without Print Screen, Scroll Lock, Pause, Insert, End and Menu.
    #[serde(rename = "96")]
    Compact96,
    /// Tenkeyless: no number pad (87 keys).
    #[serde(rename = "tkl")]
    Tkl,
    /// 75 %: tenkeyless without Print Screen, Scroll Lock, Pause, Insert and Menu.
    #[serde(rename = "75")]
    Compact75,
    /// 65 %: no function row, Home, End or Menu; Delete, Page Up, Page Down and arrows remain.
    #[serde(rename = "65")]
    Compact65,
    /// 60 %: no function row, arrows or navigation keys.
    #[serde(rename = "60")]
    Compact60,
}

/// Configuration for a single virtual device in `[virtual]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VirtualDeviceSpec {
    pub kind: VirtualKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub serial: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub leds: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<OutputFormat>,
    /// Mouse only: how many buttons it reports (1-16, default 5).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub buttons: Option<u32>,
    /// Keyboard only: form factor (default `full`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<KeyboardLayout>,
    #[serde(default = "default_true")]
    pub direct: bool,
    #[serde(default = "default_min_frame_interval_ms")]
    pub min_frame_interval_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keepalive_ms: Option<u64>,
    #[serde(default)]
    pub open_delay_ms: u64,
    #[serde(default)]
    pub write_latency_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fault: Option<VirtualFault>,
    /// Publish the device as one whose driver is untested.
    #[serde(default)]
    pub experimental: bool,
}

impl VirtualDeviceSpec {
    /// Buttons this device reports: the configured count for a mouse, none for other kinds.
    pub fn button_count(&self) -> u32 {
        match self.kind {
            VirtualKind::Mouse => self.buttons.unwrap_or(MOUSE_DEFAULT_BUTTONS),
            _ => 0,
        }
    }

    /// Construct a virtual device spec with default settings for `kind`.
    pub fn new(kind: VirtualKind) -> Self {
        Self {
            kind,
            serial: None,
            name: None,
            leds: None,
            format: None,
            buttons: None,
            layout: None,
            direct: true,
            min_frame_interval_ms: DEFAULT_MIN_FRAME_INTERVAL_MS,
            keepalive_ms: None,
            open_delay_ms: 0,
            write_latency_ms: 0,
            fault: None,
            experimental: false,
        }
    }
}

/// Configuration table for `[virtual]` in `config.toml`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct VirtualConfig {
    pub enabled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub devices: Option<Vec<VirtualDeviceSpec>>,
}

impl VirtualConfig {
    /// Return the default 9-device virtual set: 1 strip, 1 keyboard, 4 DIMMs, 1 mouse,
    /// 1 headset and 1 system sensor device.
    pub fn default_devices() -> Vec<VirtualDeviceSpec> {
        vec![
            VirtualDeviceSpec::new(VirtualKind::Strip),
            VirtualDeviceSpec::new(VirtualKind::Keyboard),
            VirtualDeviceSpec::new(VirtualKind::Dram),
            VirtualDeviceSpec::new(VirtualKind::Dram),
            VirtualDeviceSpec::new(VirtualKind::Dram),
            VirtualDeviceSpec::new(VirtualKind::Dram),
            VirtualDeviceSpec::new(VirtualKind::Mouse),
            VirtualDeviceSpec::new(VirtualKind::Headset),
            VirtualDeviceSpec::new(VirtualKind::System),
        ]
    }

    /// Return the effective device specs: the configured list if present, otherwise the default 9.
    pub fn effective_devices(&self) -> Vec<VirtualDeviceSpec> {
        self.devices.clone().unwrap_or_else(Self::default_devices)
    }

    /// Validate all cross-field rules in this virtual configuration.
    pub fn validate(&self) -> Result<()> {
        let Some(ref specs) = self.devices else {
            return Ok(());
        };

        let mut seen_ids = HashSet::with_capacity(specs.len());
        let mut kind_ordinals = KindOrdinals::default();

        for (idx, spec) in specs.iter().enumerate() {
            let ordinal = kind_ordinals.next(spec.kind);

            if let Some(buttons) = spec.buttons {
                if spec.kind != VirtualKind::Mouse {
                    return Err(Error::invalid_params(format!(
                        "virtual device entry {idx} (kind '{}'): 'buttons' is only valid for kind 'mouse'",
                        spec.kind
                    )));
                }
                if !(1..=MOUSE_MAX_BUTTONS).contains(&buttons) {
                    return Err(Error::invalid_params(format!(
                        "virtual mouse entry {idx}: buttons {buttons} is out of range (1-{MOUSE_MAX_BUTTONS})"
                    ))
                    .with_hint(format!("A virtual mouse has 1 to {MOUSE_MAX_BUTTONS} buttons.")));
                }
            }

            if spec.layout.is_some() && spec.kind != VirtualKind::Keyboard {
                return Err(Error::invalid_params(format!(
                    "virtual device entry {idx} (kind '{}'): 'layout' is only valid for kind 'keyboard'",
                    spec.kind
                )));
            }

            if spec.kind != VirtualKind::Strip {
                if spec.leds.is_some() {
                    return Err(Error::invalid_params(format!(
                        "virtual device entry {idx} (kind '{}'): 'leds' is only valid for kind 'strip'",
                        spec.kind
                    )));
                }
                if spec.format.is_some() {
                    return Err(Error::invalid_params(format!(
                        "virtual device entry {idx} (kind '{}'): 'format' is only valid for kind 'strip'",
                        spec.kind
                    )));
                }
            } else if let Some(leds) = spec.leds
                && !(STRIP_MIN_LEDS..=STRIP_MAX_LEDS).contains(&leds)
            {
                return Err(Error::invalid_params(format!(
                    "virtual strip entry {idx}: leds {leds} is out of range ({STRIP_MIN_LEDS}-{STRIP_MAX_LEDS})"
                ))
                .with_hint(format!(
                    "Strip LED count must be between {STRIP_MIN_LEDS} and {STRIP_MAX_LEDS}."
                )));
            }

            if let Some(ref name) = spec.name
                && name.trim().is_empty()
            {
                return Err(Error::invalid_params(format!(
                    "virtual device entry {idx}: name cannot be empty"
                )));
            }

            let serial = spec
                .serial
                .clone()
                .unwrap_or_else(|| format!("{}{ordinal}", spec.kind.serial_prefix()));
            let id = DeviceId::new("virtual", 0x0000, spec.kind.pid(), &serial)?;

            if !seen_ids.insert(id.clone()) {
                return Err(Error::invalid_params(format!(
                    "duplicate virtual device id '{id}'"
                )));
            }

            if let Some(keepalive) = spec.keepalive_ms
                && keepalive < spec.min_frame_interval_ms
            {
                return Err(Error::invalid_params(format!(
                    "virtual device '{id}': keepalive_ms ({keepalive}) must not be shorter than min_frame_interval_ms ({})",
                    spec.min_frame_interval_ms
                )));
            }
        }

        Ok(())
    }
}

#[derive(Default)]
pub(crate) struct KindOrdinals {
    strip: usize,
    keyboard: usize,
    dram: usize,
    mouse: usize,
    headset: usize,
    system: usize,
    gpu: usize,
}

impl KindOrdinals {
    pub(crate) fn next(&mut self, kind: VirtualKind) -> usize {
        let counter = match kind {
            VirtualKind::Strip => &mut self.strip,
            VirtualKind::Keyboard => &mut self.keyboard,
            VirtualKind::Dram => &mut self.dram,
            VirtualKind::Mouse => &mut self.mouse,
            VirtualKind::Headset => &mut self.headset,
            VirtualKind::System => &mut self.system,
            VirtualKind::Gpu => &mut self.gpu,
        };
        let current = *counter;
        *counter += 1;
        current
    }
}
