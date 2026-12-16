// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Built-in `fire` effect: flames that rise from the bottom and die out towards the top.

use std::sync::LazyLock;

use orlum_core::{EffectInfo, LedPos, LinearRgb, ParamValue, Result, Rgb};

use crate::Effect;
use crate::builtin::params::{self, Range};
use crate::builtin::pattern::{cycles, dim, noise, ramp, smooth, xy};
use crate::builtin::unknown_param;
use crate::color_math::Oklab;

const COLORS: [Rgb; 3] = [
    Rgb::new(255, 21, 0),
    Rgb::new(255, 106, 0),
    Rgb::new(255, 194, 58),
];
const PERIOD: Range = Range {
    min: 0.5,
    max: 10.0,
    step: 0.1,
    default: 1.5,
};
const HEIGHT: Range = Range {
    min: 0.1,
    max: 1.0,
    step: 0.05,
    default: 0.7,
};

static INFO: LazyLock<EffectInfo> = LazyLock::new(|| EffectInfo {
    id: "fire".to_owned(),
    name: "Fire".to_owned(),
    description: "Flames that rise from the bottom of the layout.".to_owned(),
    animated: true,
    params: vec![
        params::colors("Flame colors from the coolest to the hottest.", &COLORS),
        params::period("Pace of the flames in seconds.", &PERIOD),
        params::number(
            "height",
            "Height",
            "How far up the flames reach, relative to the layout.",
            &HEIGHT,
            None,
        ),
    ],
});

pub(crate) struct FireEffect {
    stops: Vec<Oklab>,
    period_s: f64,
    height: f64,
}

impl Default for FireEffect {
    fn default() -> Self {
        Self {
            stops: params::oklab(&COLORS),
            period_s: PERIOD.default,
            height: HEIGHT.default,
        }
    }
}

impl Effect for FireEffect {
    fn info(&self) -> &EffectInfo {
        &INFO
    }

    fn set_param(&mut self, key: &str, value: &ParamValue) -> Result<()> {
        match key {
            "colors" => self.stops = params::read_oklab_colors(key, value)?,
            "period_s" => self.period_s = PERIOD.read(key, value)?,
            "height" => self.height = HEIGHT.read(key, value)?,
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
            let flames = 0.65 * noise(x * 7.0, y * 2.5 + at * 2.0, 21)
                + 0.35 * noise(x * 15.0, y * 5.0 + at * 4.5, 22);
            let heat = (flames * 1.1 - 0.15 + (self.height - (1.0 - y)) * 0.9).clamp(0.0, 1.0);
            *dst = dim(ramp(&self.stops, heat), smooth(heat / 0.4));
        }
    }
}
