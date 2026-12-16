// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Built-in `color-wipe` effect: each color fills the layout from one side, over the last.

use std::sync::LazyLock;

use orlum_core::{EffectInfo, LedPos, LinearRgb, ParamValue, Result, Rgb};

use crate::Effect;
use crate::builtin::params::{self, FOUR_WAYS, Heading, Range};
use crate::builtin::pattern::{along, cycles, fract, mix, smooth, turn};
use crate::builtin::unknown_param;

const COLORS: [Rgb; 3] = [
    Rgb::new(255, 0, 85),
    Rgb::new(0, 200, 255),
    Rgb::new(255, 176, 0),
];
const PERIOD: Range = Range {
    min: 0.5,
    max: 30.0,
    step: 0.1,
    default: 2.0,
};
/// Width of the soft front between the two colors.
const EDGE: f64 = 0.08;

static INFO: LazyLock<EffectInfo> = LazyLock::new(|| EffectInfo {
    id: "color-wipe".to_owned(),
    name: "Color Wipe".to_owned(),
    description: "Fill the layout from one side with 2–8 colors in turn.".to_owned(),
    animated: true,
    params: vec![
        params::colors("The colors, one after another.", &COLORS),
        params::period(
            "Time each color takes to fill the layout in seconds.",
            &PERIOD,
        ),
        params::direction("Direction each color fills.", FOUR_WAYS, "right"),
    ],
});

pub(crate) struct ColorWipeEffect {
    colors: Vec<LinearRgb>,
    period_s: f64,
    heading: Heading,
}

impl Default for ColorWipeEffect {
    fn default() -> Self {
        Self {
            colors: params::linear(&COLORS),
            period_s: PERIOD.default,
            heading: Heading::Right,
        }
    }
}

impl Effect for ColorWipeEffect {
    fn info(&self) -> &EffectInfo {
        &INFO
    }

    fn set_param(&mut self, key: &str, value: &ParamValue) -> Result<()> {
        match key {
            "colors" => self.colors = params::read_colors(key, value)?,
            "period_s" => self.period_s = PERIOD.read(key, value)?,
            "direction" => self.heading = Heading::read(key, value, FOUR_WAYS)?,
            _ => return Err(unknown_param(&INFO, key)),
        }
        Ok(())
    }

    fn is_animated(&self) -> bool {
        true
    }

    fn render(&mut self, t: f64, layout: &[LedPos], out: &mut [LinearRgb]) {
        // Starts half filled, so a still picture of it shows two colors.
        let at = cycles(t, self.period_s) + 0.5;
        let front = fract(at) * (1.0 + EDGE);
        let new = turn(&self.colors, at);
        let old = turn(&self.colors, at - 1.0);
        for (pos, dst) in layout.iter().zip(out.iter_mut()) {
            let filled = smooth((front - along(self.heading, *pos)) / EDGE);
            *dst = mix(old, new, filled);
        }
    }
}
