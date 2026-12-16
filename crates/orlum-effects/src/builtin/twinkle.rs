// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Built-in `twinkle` effect: single lights that glow up and fade like stars.

use std::sync::LazyLock;

use orlum_core::{EffectInfo, LedPos, LinearRgb, ParamValue, Result, Rgb};

use crate::Effect;
use crate::builtin::params::{self, Range};
use crate::builtin::pattern::{cell, cycles, fract, hash, mix, smooth};
use crate::builtin::unknown_param;

const COLOR: Rgb = Rgb::WHITE;
const BACKGROUND: Rgb = Rgb::new(2, 8, 40);
const PERIOD: Range = Range {
    min: 0.5,
    max: 20.0,
    step: 0.1,
    default: 3.0,
};
const DENSITY: Range = Range {
    min: 0.05,
    max: 1.0,
    step: 0.05,
    default: 0.35,
};

static INFO: LazyLock<EffectInfo> = LazyLock::new(|| EffectInfo {
    id: "twinkle".to_owned(),
    name: "Twinkle".to_owned(),
    description: "Single lights that glow up and fade like stars.".to_owned(),
    animated: true,
    params: vec![
        params::color("color", "Color", "Color of the stars.", COLOR),
        params::background(BACKGROUND),
        params::period("Time one star shines in seconds.", &PERIOD),
        params::number(
            "density",
            "Density",
            "Share of the lights that shine at once.",
            &DENSITY,
            None,
        ),
    ],
});

pub(crate) struct TwinkleEffect {
    color: LinearRgb,
    background: LinearRgb,
    period_s: f64,
    density: f64,
}

impl Default for TwinkleEffect {
    fn default() -> Self {
        Self {
            color: COLOR.to_linear(),
            background: BACKGROUND.to_linear(),
            period_s: PERIOD.default,
            density: DENSITY.default,
        }
    }
}

impl Effect for TwinkleEffect {
    fn info(&self) -> &EffectInfo {
        &INFO
    }

    fn set_param(&mut self, key: &str, value: &ParamValue) -> Result<()> {
        match key {
            "color" => self.color = params::read_color(key, value)?,
            "background" => self.background = params::read_color(key, value)?,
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
        for (led, dst) in (0u32..).zip(out.iter_mut()) {
            let shines = at + hash(led, 0, 51);
            let lit = if hash(led, cell(shines), 52) < self.density {
                smooth(1.0 - (2.0 * fract(shines) - 1.0).abs())
            } else {
                0.0
            };
            *dst = mix(self.background, self.color, lit);
        }
    }
}
