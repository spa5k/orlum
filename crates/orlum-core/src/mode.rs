// SPDX-License-Identifier: GPL-3.0-or-later
//! Hardware mode descriptions, parameter schemas, and validated settings.

use std::fmt;
use std::ops::RangeInclusive;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::color::Rgb;
use crate::error::{Error, Result};

/// Direction parameter supported by hardware modes and directional effects.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    Left,
    Right,
    Up,
    Down,
    Horizontal,
    Vertical,
    Clockwise,
    CounterClockwise,
    Inward,
    Outward,
}

impl Direction {
    /// All known direction values.
    pub const ALL: &'static [Self] = &[
        Self::Left,
        Self::Right,
        Self::Up,
        Self::Down,
        Self::Horizontal,
        Self::Vertical,
        Self::Clockwise,
        Self::CounterClockwise,
        Self::Inward,
        Self::Outward,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
            Self::Up => "up",
            Self::Down => "down",
            Self::Horizontal => "horizontal",
            Self::Vertical => "vertical",
            Self::Clockwise => "clockwise",
            Self::CounterClockwise => "counter_clockwise",
            Self::Inward => "inward",
            Self::Outward => "outward",
        }
    }
}

impl fmt::Display for Direction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Direction {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self> {
        match s {
            "left" => Ok(Self::Left),
            "right" => Ok(Self::Right),
            "up" => Ok(Self::Up),
            "down" => Ok(Self::Down),
            "horizontal" => Ok(Self::Horizontal),
            "vertical" => Ok(Self::Vertical),
            "clockwise" => Ok(Self::Clockwise),
            "counter_clockwise" => Ok(Self::CounterClockwise),
            "inward" => Ok(Self::Inward),
            "outward" => Ok(Self::Outward),
            _ => Err(Error::invalid_params(format!("unknown direction '{s}'")).with_hint(
                "Valid directions: left, right, up, down, horizontal, vertical, clockwise, counter_clockwise, inward, outward.",
            )),
        }
    }
}

/// Parameter schema accepted by a hardware mode.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModeParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed: Option<RangeInclusive<u32>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brightness: Option<RangeInclusive<u32>>,
    pub colors: RangeInclusive<u8>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub directions: Vec<Direction>,
}

impl Default for ModeParams {
    fn default() -> Self {
        Self {
            speed: None,
            brightness: None,
            colors: 0..=0,
            directions: Vec::new(),
        }
    }
}

impl ModeParams {
    /// Validate concrete [`ModeSettings`] against this mode's parameter schema.
    pub fn validate(&self, settings: &ModeSettings) -> Result<()> {
        if let Some(speed) = settings.speed {
            match &self.speed {
                None => {
                    return Err(Error::invalid_params(
                        "speed parameter is not supported by this mode",
                    ));
                }
                Some(range) if !range.contains(&speed) => {
                    return Err(Error::invalid_params(format!(
                        "speed {speed} is out of range ({}..={})",
                        range.start(),
                        range.end()
                    )));
                }
                Some(_) => {}
            }
        }

        if let Some(brightness) = settings.brightness {
            match &self.brightness {
                None => {
                    return Err(Error::invalid_params(
                        "brightness parameter is not supported by this mode",
                    ));
                }
                Some(range) if !range.contains(&brightness) => {
                    return Err(Error::invalid_params(format!(
                        "brightness {brightness} is out of range ({}..={})",
                        range.start(),
                        range.end()
                    )));
                }
                Some(_) => {}
            }
        }

        let min_colors = usize::from(*self.colors.start());
        let max_colors = usize::from(*self.colors.end());
        let count = settings.colors.len();
        if count < min_colors || count > max_colors {
            return Err(Error::invalid_params(format!(
                "mode requires between {min_colors} and {max_colors} colors, got {count}"
            ))
            .with_hint(if max_colors == 0 {
                "This mode takes no color; leave it out.".to_owned()
            } else {
                "Give each color with `--color`, for example `--color red`.".to_owned()
            }));
        }

        if let Some(dir) = settings.direction {
            if self.directions.is_empty() {
                return Err(Error::invalid_params(
                    "direction parameter is not supported by this mode",
                ));
            }
            if !self.directions.contains(&dir) {
                let allowed = self
                    .directions
                    .iter()
                    .map(|d| d.as_str())
                    .collect::<Vec<_>>()
                    .join(", ");
                return Err(Error::invalid_params(format!(
                    "direction '{dir}' is not supported by this mode"
                ))
                .with_hint(format!("Allowed directions: {allowed}.")));
            }
        }

        Ok(())
    }
}

/// Concrete parameter values for a hardware mode.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ModeSettings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brightness: Option<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub colors: Vec<Rgb>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction: Option<Direction>,
}

/// Description of one hardware mode exposed by a device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModeInfo {
    pub name: String,
    #[serde(default)]
    pub params: ModeParams,
}

impl ModeInfo {
    pub fn new(name: impl Into<String>, params: ModeParams) -> Self {
        Self {
            name: name.into(),
            params,
        }
    }
}
