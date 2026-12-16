// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Built-in `confetti` effect: single lights that pop up in random colors and fade.

use std::sync::LazyLock;

use orlum_core::{EffectInfo, LedPos, LinearRgb, ParamValue, Result, Rgb};

use crate::Effect;
use crate::builtin::params::{self, Range};
use crate::builtin::pattern::{cell, cycles, dim, fract, hash, smooth, turn};
use crate::builtin::unknown_param;

const COLORS: [Rgb; 5] = [
    Rgb::new(255, 45, 85),
    Rgb::new(255, 204, 0),
    Rgb::new(52, 199, 89),
    Rgb::new(10, 132, 255),
    Rgb::new(175, 82, 222),
];
const PERIOD: Range = Range {
    min: 0.5,
    max: 20.0,
    step: 0.1,
    default: 1.5,
};
const DENSITY: Range = Range {
    min: 0.05,
    max: 1.0,
    step: 0.05,
    default: 0.6,
};
/// Share of its time in which a light comes up; the rest is the fade.
const POP: f64 = 0.15;

static INFO: LazyLock<EffectInfo> = LazyLock::new(|| EffectInfo {
    id: "confetti".to_owned(),
    name: "Confetti".to_owned(),
    description: "Single lights that pop up in random colors and fade.".to_owned(),
    animated: true,
    params: vec![
        params::colors("The colors of the confetti.", &COLORS),
        params::period("Time one light takes in seconds.", &PERIOD),
        params::number(
            "density",
            "Density",
            "Share of the lights that are lit at once.",
            &DENSITY,
            None,
        ),
    ],
});

pub(crate) struct ConfettiEffect {
    colors: Vec<LinearRgb>,
    period_s: f64,
    density: f64,
}

impl Default for ConfettiEffect {
    fn default() -> Self {
        Self {
            colors: params::linear(&COLORS),
            period_s: PERIOD.default,
            density: DENSITY.default,
        }
    }
}

impl Effect for ConfettiEffect {
    fn info(&self) -> &EffectInfo {
        &INFO
    }

    fn set_param(&mut self, key: &str, value: &ParamValue) -> Result<()> {
        match key {
            "colors" => self.colors = params::read_colors(key, value)?,
            "period_s" => self.period_s = PERIOD.read(key, value)?,
            "density" => self.density = DENSITY.read(key, value)?,
            _ => return Err(unknown_param(&INFO, key)),
        }
        Ok(())
    }

    fn is_animated(&self) -> bool {
        true
    }

    fn render(&mut self, t: f64, _layout: &[LedPos], out: &mut [LinearRgb]) {
        let at = cycles(t, self.period_s);
        let count = self.colors.len() as f64;
        for (led, dst) in (0u32..).zip(out.iter_mut()) {
            let pops = at + hash(led, 0, 61);
            if hash(led, cell(pops), 62) >= self.density {
                *dst = LinearRgb::BLACK;
                continue;
            }
            let passed = fract(pops);
            let level = if passed < POP {
                smooth(passed / POP)
            } else {
                let left = (1.0 - passed) / (1.0 - POP);
                left * left
            };
            let color = turn(&self.colors, hash(led, cell(pops), 63) * count);
            *dst = dim(color, level);
        }
    }
}
