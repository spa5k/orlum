// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Built-in `candle` effect: a warm light that flickers softly.

use std::sync::LazyLock;

use orlum_core::{EffectInfo, LedPos, LinearRgb, ParamValue, Result, Rgb};

use crate::Effect;
use crate::builtin::params::{self, Range};
use crate::builtin::pattern::{cycles, dim, noise, xy};
use crate::builtin::unknown_param;

const COLOR: Rgb = Rgb::new(255, 138, 43);
const PERIOD: Range = Range {
    min: 1.0,
    max: 20.0,
    step: 0.1,
    default: 3.0,
};
const MIN_LEVEL: Range = Range {
    min: 0.0,
    max: 1.0,
    step: 0.01,
    default: 0.35,
};

static INFO: LazyLock<EffectInfo> = LazyLock::new(|| EffectInfo {
    id: "candle".to_owned(),
    name: "Candle".to_owned(),
    description: "A soft, uneven flicker like candlelight.".to_owned(),
    animated: true,
    params: vec![
        params::color("color", "Color", "Color of the flame.", COLOR),
        params::period("Pace of the flicker in seconds.", &PERIOD),
        params::number(
            "min_level",
            "Minimum Level",
            "Linear brightness when the flame is lowest.",
            &MIN_LEVEL,
            None,
        ),
    ],
});

pub(crate) struct CandleEffect {
    color: LinearRgb,
    period_s: f64,
    min_level: f64,
}

impl Default for CandleEffect {
    fn default() -> Self {
        Self {
            color: COLOR.to_linear(),
            period_s: PERIOD.default,
            min_level: MIN_LEVEL.default,
        }
    }
}

impl Effect for CandleEffect {
    fn info(&self) -> &EffectInfo {
        &INFO
    }

    fn set_param(&mut self, key: &str, value: &ParamValue) -> Result<()> {
        match key {
            "color" => self.color = params::read_color(key, value)?,
            "period_s" => self.period_s = PERIOD.read(key, value)?,
            "min_level" => self.min_level = MIN_LEVEL.read(key, value)?,
            _ => return Err(unknown_param(&INFO, key)),
        }
        Ok(())
    }

    fn is_animated(&self) -> bool {
        true
    }

    fn render(&mut self, t: f64, layout: &[LedPos], out: &mut [LinearRgb]) {
        let at = cycles(t, self.period_s);
        let sway = noise(at * 3.0, 0.5, 11);
        for (pos, dst) in layout.iter().zip(out.iter_mut()) {
            let (x, _) = xy(*pos);
            let flicker = 0.75 * sway + 0.25 * noise(x * 3.0, at * 6.0, 12);
            *dst = dim(
                self.color,
                self.min_level + (1.0 - self.min_level) * flicker,
            );
        }
    }
}
