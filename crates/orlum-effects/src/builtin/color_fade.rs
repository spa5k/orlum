// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Built-in `color-fade` effect: every light fades together through the chosen colors.

use std::sync::LazyLock;

use orlum_core::{EffectInfo, LedPos, LinearRgb, ParamValue, Result, Rgb};

use crate::Effect;
use crate::builtin::params::{self, Range};
use crate::builtin::pattern::{cycles, fract, narrow, smooth, turn};
use crate::builtin::unknown_param;
use crate::color_math::Oklab;

const COLORS: [Rgb; 3] = [
    Rgb::new(255, 0, 85),
    Rgb::new(122, 0, 255),
    Rgb::new(0, 200, 255),
];
const PERIOD: Range = Range {
    min: 0.5,
    max: 60.0,
    step: 0.1,
    default: 4.0,
};

static INFO: LazyLock<EffectInfo> = LazyLock::new(|| EffectInfo {
    id: "color-fade".to_owned(),
    name: "Color Fade".to_owned(),
    description: "Fade every light together through 2–8 colors.".to_owned(),
    animated: true,
    params: vec![
        params::colors("The colors, one after another.", &COLORS),
        params::period("Time each color takes in seconds.", &PERIOD),
    ],
});

pub(crate) struct ColorFadeEffect {
    stops: Vec<Oklab>,
    period_s: f64,
}

impl Default for ColorFadeEffect {
    fn default() -> Self {
        Self {
            stops: params::oklab(&COLORS),
            period_s: PERIOD.default,
        }
    }
}

impl Effect for ColorFadeEffect {
    fn info(&self) -> &EffectInfo {
        &INFO
    }

    fn set_param(&mut self, key: &str, value: &ParamValue) -> Result<()> {
        match key {
            "colors" => self.stops = params::read_oklab_colors(key, value)?,
            "period_s" => self.period_s = PERIOD.read(key, value)?,
            _ => return Err(unknown_param(&INFO, key)),
        }
        Ok(())
    }

    fn is_animated(&self) -> bool {
        true
    }

    fn render(&mut self, t: f64, _layout: &[LedPos], out: &mut [LinearRgb]) {
        let at = cycles(t, self.period_s);
        let from = turn(&self.stops, at);
        let to = turn(&self.stops, at + 1.0);
        out.fill(from.lerp(to, narrow(smooth(fract(at)))).to_linear());
    }
}
