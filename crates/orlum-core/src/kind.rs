// SPDX-License-Identifier: GPL-3.0-or-later
//! Device kind taxonomy.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

const VALID_KINDS_HINT: &str = "Valid device kinds: motherboard, dram, gpu, keyboard, mouse, mousepad, headset, cooler, fan_hub, led_strip, light, speaker, microphone, system, other.";

/// Category of a lighting device.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceKind {
    Motherboard,
    Dram,
    Gpu,
    Keyboard,
    Mouse,
    Mousepad,
    Headset,
    Cooler,
    FanHub,
    LedStrip,
    Light,
    Speaker,
    Microphone,
    /// The computer itself ("This PC"): host sensors, no lights.
    System,
    Other,
}

impl DeviceKind {
    /// All known device kinds in canonical contract order.
    pub const ALL: &'static [Self] = &[
        Self::Motherboard,
        Self::Dram,
        Self::Gpu,
        Self::Keyboard,
        Self::Mouse,
        Self::Mousepad,
        Self::Headset,
        Self::Cooler,
        Self::FanHub,
        Self::LedStrip,
        Self::Light,
        Self::Speaker,
        Self::Microphone,
        Self::System,
        Self::Other,
    ];

    /// Snake_case wire name for this device kind.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Motherboard => "motherboard",
            Self::Dram => "dram",
            Self::Gpu => "gpu",
            Self::Keyboard => "keyboard",
            Self::Mouse => "mouse",
            Self::Mousepad => "mousepad",
            Self::Headset => "headset",
            Self::Cooler => "cooler",
            Self::FanHub => "fan_hub",
            Self::LedStrip => "led_strip",
            Self::Light => "light",
            Self::Speaker => "speaker",
            Self::Microphone => "microphone",
            Self::System => "system",
            Self::Other => "other",
        }
    }

    /// Hint text listing every valid device kind.
    pub const fn valid_kinds_hint() -> &'static str {
        VALID_KINDS_HINT
    }
}

impl fmt::Display for DeviceKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for DeviceKind {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self> {
        match s {
            "motherboard" => Ok(Self::Motherboard),
            "dram" => Ok(Self::Dram),
            "gpu" => Ok(Self::Gpu),
            "keyboard" => Ok(Self::Keyboard),
            "mouse" => Ok(Self::Mouse),
            "mousepad" => Ok(Self::Mousepad),
            "headset" => Ok(Self::Headset),
            "cooler" => Ok(Self::Cooler),
            "fan_hub" => Ok(Self::FanHub),
            "led_strip" => Ok(Self::LedStrip),
            "light" => Ok(Self::Light),
            "speaker" => Ok(Self::Speaker),
            "microphone" => Ok(Self::Microphone),
            "system" => Ok(Self::System),
            "other" => Ok(Self::Other),
            _ => Err(Error::invalid_params(format!("unknown device kind '{s}'"))
                .with_hint(VALID_KINDS_HINT)),
        }
    }
}
