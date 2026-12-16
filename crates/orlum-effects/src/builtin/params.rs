// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Short constructors for effect parameter specs, with the matching readers.

use orlum_core::{LinearRgb, ParamKind, ParamSpec, ParamValue, Result, Rgb};

use crate::builtin::{expect_color, expect_color_list, expect_enum, expect_number};
use crate::color_math::Oklab;

const COLORS_MIN: usize = 2;
const COLORS_MAX: usize = 8;

pub(crate) const FOUR_WAYS: &[&str] = &["left", "right", "up", "down"];
pub(crate) const TWO_WAYS: &[&str] = &["horizontal", "vertical"];

/// Bounds, step and default of a number parameter.
pub(crate) struct Range {
    pub min: f64,
    pub max: f64,
    pub step: f64,
    pub default: f64,
}

impl Range {
    /// Check `value` against the bounds.
    pub(crate) fn read(&self, key: &str, value: &ParamValue) -> Result<f64> {
        expect_number(key, value, self.min, self.max)
    }
}

fn spec(
    key: &str,
    label: &str,
    description: &str,
    default: ParamValue,
    kind: ParamKind,
) -> ParamSpec {
    ParamSpec {
        key: key.to_owned(),
        label: label.to_owned(),
        description: Some(description.to_owned()),
        default,
        kind,
    }
}

pub(crate) fn number(
    key: &str,
    label: &str,
    description: &str,
    range: &Range,
    unit: Option<&str>,
) -> ParamSpec {
    let kind = ParamKind::Number {
        min: range.min,
        max: range.max,
        step: range.step,
        unit: unit.map(str::to_owned),
    };
    spec(
        key,
        label,
        description,
        ParamValue::Number(range.default),
        kind,
    )
}

/// The `period_s` parameter; `description` says what one period is.
pub(crate) fn period(description: &str, range: &Range) -> ParamSpec {
    number("period_s", "Period", description, range, Some("s"))
}

pub(crate) fn color(key: &str, label: &str, description: &str, default: Rgb) -> ParamSpec {
    spec(
        key,
        label,
        description,
        ParamValue::Color(default),
        ParamKind::Color,
    )
}

/// The `background` parameter: the color of lights the pattern does not touch.
pub(crate) fn background(default: Rgb) -> ParamSpec {
    color(
        "background",
        "Background",
        "Color of the lights the pattern does not touch.",
        default,
    )
}

/// The `colors` parameter: 2 to 8 colors.
pub(crate) fn colors(description: &str, default: &[Rgb]) -> ParamSpec {
    let kind = ParamKind::ColorList {
        min_len: COLORS_MIN,
        max_len: COLORS_MAX,
    };
    spec(
        "colors",
        "Colors",
        description,
        ParamValue::ColorList(default.to_vec()),
        kind,
    )
}

/// The `direction` parameter.
pub(crate) fn direction(description: &str, options: &[&str], default: &str) -> ParamSpec {
    let kind = ParamKind::Enum {
        options: options.iter().map(|s| (*s).to_owned()).collect(),
    };
    spec(
        "direction",
        "Direction",
        description,
        ParamValue::Enum(default.to_owned()),
        kind,
    )
}

pub(crate) fn read_color(key: &str, value: &ParamValue) -> Result<LinearRgb> {
    Ok(expect_color(key, value)?.to_linear())
}

pub(crate) fn read_colors(key: &str, value: &ParamValue) -> Result<Vec<LinearRgb>> {
    expect_color_list(key, value, COLORS_MIN, COLORS_MAX).map(linear)
}

pub(crate) fn read_oklab_colors(key: &str, value: &ParamValue) -> Result<Vec<Oklab>> {
    expect_color_list(key, value, COLORS_MIN, COLORS_MAX).map(oklab)
}

pub(crate) fn linear(colors: &[Rgb]) -> Vec<LinearRgb> {
    colors.iter().map(|c| c.to_linear()).collect()
}

pub(crate) fn oklab(colors: &[Rgb]) -> Vec<Oklab> {
    colors
        .iter()
        .map(|c| Oklab::from_linear(c.to_linear()))
        .collect()
}

/// The way a pattern travels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Heading {
    Left,
    Right,
    Up,
    Down,
}

impl Heading {
    /// Read a `direction` value; `horizontal` is right and `vertical` is down.
    pub(crate) fn read(key: &str, value: &ParamValue, options: &[&str]) -> Result<Self> {
        Ok(match expect_enum(key, value, options)? {
            "left" => Self::Left,
            "up" => Self::Up,
            "down" | "vertical" => Self::Down,
            _ => Self::Right,
        })
    }
}
