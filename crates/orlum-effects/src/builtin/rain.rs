// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Built-in `rain` effect: drops that fall down the layout in random columns.

use std::sync::LazyLock;

use orlum_core::{EffectInfo, LedPos, LinearRgb, ParamValue, Result, Rgb};

use crate::Effect;
use crate::builtin::params::{self, Range};
use crate::builtin::pattern::{cell, cycles, fract, hash, mix, tail, xy};
use crate::builtin::unknown_param;

const COLOR: Rgb = Rgb::new(74, 168, 255);
const BACKGROUND: Rgb = Rgb::new(0, 8, 24);
/// Faster drops would make a short strip flicker as a whole.
const PERIOD: Range = Range {
    min: 1.0,
    max: 10.0,
    step: 0.1,
    default: 1.6,
};
const DENSITY: Range = Range {
    min: 0.05,
    max: 1.0,
    step: 0.05,
    default: 0.5,
};
/// Columns across the layout that drops fall in.
const COLUMNS: f64 = 28.0;
/// Length of the streak behind a drop.
const TRAIL: f64 = 0.6;

static INFO: LazyLock<EffectInfo> = LazyLock::new(|| EffectInfo {
    id: "rain".to_owned(),
    name: "Rain".to_owned(),
    description: "Drops that fall down the layout.".to_owned(),
    animated: true,
    params: vec![
        params::color("color", "Color", "Color of the drops.", COLOR),
        params::background(BACKGROUND),
        params::period("Time a drop takes to fall in seconds.", &PERIOD),
        params::number(
            "density",
            "Density",
            "How much of the layout has a drop at once.",
            &DENSITY,
            None,
        ),
    ],
});

pub(crate) struct RainEffect {
    color: LinearRgb,
    background: LinearRgb,
    period_s: f64,
    density: f64,
}

impl Default for RainEffect {
    fn default() -> Self {
        Self {
            color: COLOR.to_linear(),
            background: BACKGROUND.to_linear(),
            period_s: PERIOD.default,
            density: DENSITY.default,
        }
    }
}

impl Effect for RainEffect {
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

    fn render(&mut self, t: f64, layout: &[LedPos], out: &mut [LinearRgb]) {
        let at = cycles(t, self.period_s);
        for (pos, dst) in layout.iter().zip(out.iter_mut()) {
            let (x, y) = xy(*pos);
            let column = cell(x * COLUMNS);
            // Each column has its own pace and start.
            let falls = at * (0.7 + 0.6 * hash(column, 0, 41)) + hash(column, 1, 41);
            let lit = if hash(column, cell(falls), 42) < self.density {
                tail(fract(falls) * (1.0 + TRAIL) - y, TRAIL)
            } else {
                0.0
            };
            *dst = mix(self.background, self.color, lit);
        }
    }
}
