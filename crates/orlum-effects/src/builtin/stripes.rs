// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Built-in `stripes` effect: bands of color that move across the layout.

use std::sync::LazyLock;

use orlum_core::{EffectInfo, LedPos, LinearRgb, ParamValue, Result, Rgb};

use crate::Effect;
use crate::builtin::params::{self, FOUR_WAYS, Heading, Range};
use crate::builtin::pattern::{along, cycles, fract, mix, smooth, turn};
use crate::builtin::unknown_param;

const COLORS: [Rgb; 2] = [Rgb::new(255, 0, 0), Rgb::WHITE];
const PERIOD: Range = Range {
    min: 0.5,
    max: 30.0,
    step: 0.1,
    default: 2.0,
};
const WIDTH: Range = Range {
    min: 0.05,
    max: 1.0,
    step: 0.05,
    default: 0.25,
};
/// Share of a stripe that blends into the next one, so it moves smoothly over few lights.
const BLEND: f64 = 0.2;

static INFO: LazyLock<EffectInfo> = LazyLock::new(|| EffectInfo {
    id: "stripes".to_owned(),
    name: "Stripes".to_owned(),
    description: "Bands of 2–8 colors that move across the layout.".to_owned(),
    animated: true,
    params: vec![
        params::colors("The stripes in order.", &COLORS),
        params::period("Time one stripe takes to pass in seconds.", &PERIOD),
        params::number(
            "width",
            "Width",
            "Width of one stripe relative to the layout.",
            &WIDTH,
            None,
        ),
        params::direction("Direction the stripes move.", FOUR_WAYS, "right"),
    ],
});

pub(crate) struct StripesEffect {
    colors: Vec<LinearRgb>,
    period_s: f64,
    width: f64,
    heading: Heading,
}

impl Default for StripesEffect {
    fn default() -> Self {
        Self {
            colors: params::linear(&COLORS),
            period_s: PERIOD.default,
            width: WIDTH.default,
            heading: Heading::Right,
        }
    }
}

impl Effect for StripesEffect {
    fn info(&self) -> &EffectInfo {
        &INFO
    }

    fn set_param(&mut self, key: &str, value: &ParamValue) -> Result<()> {
        match key {
            "colors" => self.colors = params::read_colors(key, value)?,
            "period_s" => self.period_s = PERIOD.read(key, value)?,
            "width" => self.width = WIDTH.read(key, value)?,
            "direction" => self.heading = Heading::read(key, value, FOUR_WAYS)?,
            _ => return Err(unknown_param(&INFO, key)),
        }
        Ok(())
    }

    fn is_animated(&self) -> bool {
        true
    }

    fn render(&mut self, t: f64, layout: &[LedPos], out: &mut [LinearRgb]) {
        let moved = cycles(t, self.period_s);
        for (pos, dst) in layout.iter().zip(out.iter_mut()) {
            let at = along(self.heading, *pos) / self.width - moved;
            *dst = mix(
                turn(&self.colors, at),
                turn(&self.colors, at + 1.0),
                smooth((fract(at) - (1.0 - BLEND)) / BLEND),
            );
        }
    }
}
