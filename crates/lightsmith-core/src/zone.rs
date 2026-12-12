// SPDX-License-Identifier: GPL-3.0-or-later
//! LED positions, LED metadata, and validated zone geometry.

use std::fmt;
use std::ops::RangeInclusive;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

/// 2D LED coordinate (origin top-left, +y down).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct LedPos {
    pub x: f32,
    pub y: f32,
}

impl LedPos {
    /// Construct a validated position, rejecting non-finite coordinates.
    pub fn new(x: f32, y: f32) -> Result<Self> {
        if !x.is_finite() || !y.is_finite() {
            return Err(Error::invalid_params(format!(
                "LED position ({x}, {y}) must have finite coordinates"
            )));
        }
        Ok(Self { x, y })
    }

    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }
}

/// Single addressable LED within a zone.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Led {
    pub name: String,
    pub local_pos: LedPos,
}

/// Structural layout shape of a zone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ZoneShape {
    Single,
    Linear,
    Matrix,
}

impl ZoneShape {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Single => "single",
            Self::Linear => "linear",
            Self::Matrix => "matrix",
        }
    }
}

impl fmt::Display for ZoneShape {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for ZoneShape {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self> {
        match s {
            "single" => Ok(Self::Single),
            "linear" => Ok(Self::Linear),
            "matrix" => Ok(Self::Matrix),
            _ => Err(Error::invalid_params(format!("unknown zone shape '{s}'"))
                .with_hint("Valid zone shapes: single, linear, matrix.")),
        }
    }
}

/// Row-major cell map for a matrix zone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatrixMap {
    pub width: usize,
    pub height: usize,
    /// `width * height` cells in row-major order; each cell is empty or holds a distinct LED index.
    pub cells: Vec<Option<usize>>,
}

/// A lighting zone with validated shape, LEDs, and optional linear resize bounds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Zone {
    name: String,
    shape: ZoneShape,
    leds: Vec<Led>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    resizable: Option<RangeInclusive<usize>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    matrix: Option<MatrixMap>,
    /// Driver default LED count of a resizable zone (used when nothing is configured).
    /// Not part of the wire or file formats.
    #[serde(skip)]
    default_led_count: Option<usize>,
}

impl Zone {
    /// Construct a single-LED zone at `(0, 0)`.
    pub fn single(name: impl Into<String>) -> Result<Self> {
        let name = name.into();
        if name.trim().is_empty() {
            return Err(Error::invalid_params("zone name cannot be empty"));
        }
        let led = Led {
            name: name.clone(),
            local_pos: LedPos { x: 0.0, y: 0.0 },
        };
        Ok(Self {
            name,
            shape: ZoneShape::Single,
            leds: vec![led],
            resizable: None,
            matrix: None,
            default_led_count: None,
        })
    }

    /// Construct a linear zone with `count` LEDs placed at `(0, 0) .. (count - 1, 0)`.
    pub fn linear(
        name: impl Into<String>,
        count: usize,
        resizable: Option<RangeInclusive<usize>>,
    ) -> Result<Self> {
        let name = name.into();
        if name.trim().is_empty() {
            return Err(Error::invalid_params("zone name cannot be empty"));
        }
        if let Some(ref range) = resizable {
            if range.start() > range.end() {
                return Err(Error::invalid_params(format!(
                    "zone '{name}' has invalid resizable range {}..={}",
                    range.start(),
                    range.end()
                )));
            }
            if !range.contains(&count) {
                return Err(Error::invalid_params(format!(
                    "zone '{name}' initial length {count} is outside resizable range {}..={}",
                    range.start(),
                    range.end()
                ))
                .with_hint(format!(
                    "Valid length range is {}-{}.",
                    range.start(),
                    range.end()
                )));
            }
        }
        let leds = build_linear_leds(&name, count);
        Ok(Self {
            name,
            shape: ZoneShape::Linear,
            leds,
            resizable,
            matrix: None,
            default_led_count: None,
        })
    }

    /// Construct a non-resizable linear zone using driver-supplied LED positions verbatim.
    pub fn linear_at(name: impl Into<String>, leds: Vec<(String, LedPos)>) -> Result<Self> {
        let name = name.into();
        if name.trim().is_empty() {
            return Err(Error::invalid_params("zone name cannot be empty"));
        }
        let mut built = Vec::with_capacity(leds.len());
        for (idx, (led_name, pos)) in leds.into_iter().enumerate() {
            if !pos.is_finite() {
                return Err(Error::invalid_params(format!(
                    "zone '{name}' LED {idx} has non-finite position ({}, {})",
                    pos.x, pos.y
                )));
            }
            built.push(Led {
                name: led_name,
                local_pos: pos,
            });
        }
        Ok(Self {
            name,
            shape: ZoneShape::Linear,
            leds: built,
            resizable: None,
            matrix: None,
            default_led_count: None,
        })
    }

    /// Construct a non-resizable matrix zone of size `width x height`.
    ///
    /// Each entry in `map` (row-major, length `width * height`) is either empty (`None`) or
    /// a unique index into `led_names`. LED positions are set to their `(col, row)` cell coordinates.
    pub fn matrix(
        name: impl Into<String>,
        width: usize,
        height: usize,
        map: Vec<Option<usize>>,
        led_names: Vec<String>,
    ) -> Result<Self> {
        let name = name.into();
        if name.trim().is_empty() {
            return Err(Error::invalid_params("zone name cannot be empty"));
        }
        if width == 0 || height == 0 {
            return Err(Error::invalid_params(format!(
                "matrix zone '{name}' dimensions {width}x{height} must be non-zero"
            )));
        }
        let expected_cells = width.checked_mul(height).ok_or_else(|| {
            Error::invalid_params(format!(
                "matrix zone '{name}' dimensions {width}x{height} overflow"
            ))
        })?;
        if map.len() != expected_cells {
            return Err(Error::invalid_params(format!(
                "matrix zone '{name}' map has {} cells, expected {expected_cells} ({width}x{height})",
                map.len()
            )));
        }

        let led_count = led_names.len();
        let mut positions: Vec<Option<LedPos>> = vec![None; led_count];
        for (cell_idx, cell) in map.iter().enumerate() {
            if let Some(led_idx) = *cell {
                if led_idx >= led_count {
                    return Err(Error::invalid_params(format!(
                        "matrix zone '{name}' references LED index {led_idx}, but only {led_count} LEDs exist"
                    )));
                }
                if positions[led_idx].is_some() {
                    return Err(Error::invalid_params(format!(
                        "matrix zone '{name}' has duplicate LED index {led_idx} in cell map"
                    )));
                }
                let col = (cell_idx % width) as f32;
                let row = (cell_idx / width) as f32;
                positions[led_idx] = Some(LedPos { x: col, y: row });
            }
        }

        let leds = led_names
            .into_iter()
            .zip(positions)
            .map(|(led_name, pos)| Led {
                name: led_name,
                local_pos: pos.unwrap_or(LedPos { x: 0.0, y: 0.0 }),
            })
            .collect();

        Ok(Self {
            name,
            shape: ZoneShape::Matrix,
            leds,
            resizable: None,
            matrix: Some(MatrixMap {
                width,
                height,
                cells: map,
            }),
            default_led_count: None,
        })
    }

    /// Construct a zone from raw parts and validate every invariant.
    pub fn from_parts(
        name: impl Into<String>,
        shape: ZoneShape,
        leds: Vec<Led>,
        resizable: Option<RangeInclusive<usize>>,
        matrix: Option<MatrixMap>,
    ) -> Result<Self> {
        let zone = Self {
            name: name.into(),
            shape,
            leds,
            resizable,
            matrix,
            default_led_count: None,
        };
        zone.validate()?;
        Ok(zone)
    }

    /// Attach a resizable range to a zone. Fails with `invalid_params` on non-linear zones.
    pub fn with_resizable(mut self, range: RangeInclusive<usize>) -> Result<Self> {
        if self.shape != ZoneShape::Linear {
            return Err(Error::invalid_params(format!(
                "zone '{}' of shape '{}' cannot be resizable; only linear zones may be resizable",
                self.name, self.shape
            )));
        }
        self.resizable = Some(range);
        self.validate()?;
        Ok(self)
    }

    /// Validate all structural invariants of this zone.
    pub fn validate(&self) -> Result<()> {
        if self.name.trim().is_empty() {
            return Err(Error::invalid_params("zone name cannot be empty"));
        }
        for (idx, led) in self.leds.iter().enumerate() {
            if !led.local_pos.is_finite() {
                return Err(Error::invalid_params(format!(
                    "zone '{}' LED {idx} has non-finite position ({}, {})",
                    self.name, led.local_pos.x, led.local_pos.y
                )));
            }
        }
        match self.shape {
            ZoneShape::Single => {
                if self.leds.len() != 1 {
                    return Err(Error::invalid_params(format!(
                        "single zone '{}' must have exactly 1 LED, got {}",
                        self.name,
                        self.leds.len()
                    )));
                }
                if self.resizable.is_some() {
                    return Err(Error::invalid_params(format!(
                        "single zone '{}' cannot be resizable",
                        self.name
                    )));
                }
                if self.matrix.is_some() {
                    return Err(Error::invalid_params(format!(
                        "single zone '{}' cannot have a matrix map",
                        self.name
                    )));
                }
            }
            ZoneShape::Linear => {
                if self.matrix.is_some() {
                    return Err(Error::invalid_params(format!(
                        "linear zone '{}' cannot have a matrix map",
                        self.name
                    )));
                }
                if let Some(ref range) = self.resizable {
                    if range.start() > range.end() {
                        return Err(Error::invalid_params(format!(
                            "linear zone '{}' has invalid resizable range {}..={}",
                            self.name,
                            range.start(),
                            range.end()
                        )));
                    }
                    if !range.contains(&self.leds.len()) {
                        return Err(Error::invalid_params(format!(
                            "linear zone '{}' LED count {} is outside resizable range {}..={}",
                            self.name,
                            self.leds.len(),
                            range.start(),
                            range.end()
                        )));
                    }
                }
            }
            ZoneShape::Matrix => {
                if self.resizable.is_some() {
                    return Err(Error::invalid_params(format!(
                        "matrix zone '{}' cannot be resizable",
                        self.name
                    )));
                }
                let Some(ref m) = self.matrix else {
                    return Err(Error::invalid_params(format!(
                        "matrix zone '{}' is missing its cell map",
                        self.name
                    )));
                };
                if m.width == 0 || m.height == 0 {
                    return Err(Error::invalid_params(format!(
                        "matrix zone '{}' dimensions {}x{} must be non-zero",
                        self.name, m.width, m.height
                    )));
                }
                let expected = m.width.checked_mul(m.height).ok_or_else(|| {
                    Error::invalid_params(format!(
                        "matrix zone '{}' dimensions {}x{} overflow",
                        self.name, m.width, m.height
                    ))
                })?;
                if m.cells.len() != expected {
                    return Err(Error::invalid_params(format!(
                        "matrix zone '{}' map has {} cells, expected {expected} ({}x{})",
                        self.name,
                        m.cells.len(),
                        m.width,
                        m.height
                    )));
                }
                let mut seen = vec![false; self.leds.len()];
                for cell in &m.cells {
                    if let Some(led_idx) = *cell {
                        if led_idx >= self.leds.len() {
                            return Err(Error::invalid_params(format!(
                                "matrix zone '{}' references LED index {led_idx}, but only {} LEDs exist",
                                self.name,
                                self.leds.len()
                            )));
                        }
                        if seen[led_idx] {
                            return Err(Error::invalid_params(format!(
                                "matrix zone '{}' has duplicate LED index {led_idx} in cell map",
                                self.name
                            )));
                        }
                        seen[led_idx] = true;
                    }
                }
            }
        }
        Ok(())
    }

    /// Resize a resizable linear zone and regenerate LED names and positions.
    ///
    /// Leaves the zone unchanged on error.
    pub fn resize(&mut self, new_len: usize) -> Result<()> {
        let Some(ref range) = self.resizable else {
            return Err(Error::unsupported(format!(
                "zone '{}' is not resizable",
                self.name
            )));
        };
        if !range.contains(&new_len) {
            return Err(Error::invalid_params(format!(
                "zone '{}' length {new_len} is out of range ({}..={})",
                self.name,
                range.start(),
                range.end()
            ))
            .with_hint(format!(
                "Valid length range is {}-{}.",
                range.start(),
                range.end()
            )));
        }
        self.leds = build_linear_leds(&self.name, new_len);
        Ok(())
    }

    /// Set the driver default LED count of a resizable zone. Fails with `invalid_params`
    /// when the zone is not resizable or `count` is outside its resizable range.
    pub fn with_default_led_count(mut self, count: usize) -> Result<Self> {
        match self.resizable {
            Some(ref range) if range.contains(&count) => {
                self.default_led_count = Some(count);
                Ok(self)
            }
            Some(ref range) => Err(Error::invalid_params(format!(
                "zone '{}' default length {count} is outside resizable range {}..={}",
                self.name,
                range.start(),
                range.end()
            ))),
            None => Err(Error::invalid_params(format!(
                "zone '{}' is not resizable and cannot have a default length",
                self.name
            ))),
        }
    }

    /// Driver default LED count of a resizable zone, if the driver set one.
    pub fn default_led_count(&self) -> Option<usize> {
        self.default_led_count
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn shape(&self) -> ZoneShape {
        self.shape
    }

    pub fn leds(&self) -> &[Led] {
        &self.leds
    }

    pub fn len(&self) -> usize {
        self.leds.len()
    }

    pub fn is_empty(&self) -> bool {
        self.leds.is_empty()
    }

    pub fn resizable(&self) -> Option<RangeInclusive<usize>> {
        self.resizable.clone()
    }

    pub fn matrix_layout(&self) -> Option<&MatrixMap> {
        self.matrix.as_ref()
    }

    pub fn matrix_width(&self) -> Option<usize> {
        self.matrix.as_ref().map(|m| m.width)
    }

    pub fn matrix_height(&self) -> Option<usize> {
        self.matrix.as_ref().map(|m| m.height)
    }

    pub fn matrix_map(&self) -> Option<&[Option<usize>]> {
        self.matrix.as_ref().map(|m| m.cells.as_slice())
    }
}

fn build_linear_leds(zone_name: &str, count: usize) -> Vec<Led> {
    (0..count)
        .map(|i| Led {
            name: format!("{zone_name} {i}"),
            local_pos: LedPos {
                x: i as f32,
                y: 0.0,
            },
        })
        .collect()
}
