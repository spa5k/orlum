// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Built-in `ripple` effect: rings that spread from the middle of the layout.

use std::sync::LazyLock;

use orlum_core::{EffectInfo, LedPos, LinearRgb, ParamValue, Result, Rgb};

use crate::Effect;
use crate::builtin::params::{self, Range};
use crate::builtin::pattern::{cycles, fract, mix, smooth, xy};
use crate::builtin::unknown_param;

const COLOR: Rgb = Rgb::new(0, 183, 255);
const BACKGROUND: Rgb = Rgb::new(0, 10, 30);
const PERIOD: Range = Range {
    min: 0.5,
    max: 20.0,
    step: 0.1,
    default: 2.5,
};
const WIDTH: Range = Range {
    min: 0.1,
    max: 1.0,
    step: 0.05,
    default: 0.35,
};

static INFO: LazyLock<EffectInfo> = LazyLock::new(|| EffectInfo {
    id: "ripple".to_owned(),
    name: "Ripple".to_owned(),
    description: "Rings that spread from the middle of the layout.".to_owned(),
    animated: true,
    params: vec![
        params::color("color", "Color", "Color of the rings.", COLOR),
        params::background(BACKGROUND),
        params::period("Time between two rings in seconds.", &PERIOD),
        params::number(
            "width",
            "Width",
            "Thickness of a ring relative to the layout.",
            &WIDTH,
            None,
        ),
    ],
});

pub(crate) struct RippleEffect {
    color: LinearRgb,
    background: LinearRgb,
    period_s: f64,
    width: f64,
}

impl Default for RippleEffect {
    fn default() -> Self {
        Self {
            color: COLOR.to_linear(),
            background: BACKGROUND.to_linear(),
            period_s: PERIOD.default,
            width: WIDTH.default,
        }
    }
}

impl Effect for RippleEffect {
    fn info(&self) -> &EffectInfo {
        &INFO
    }

    fn set_param(&mut self, key: &str, value: &ParamValue) -> Result<()> {
        match key {
            "color" => self.color = params::read_color(key, value)?,
            "background" => self.background = params::read_color(key, value)?,
            "period_s" => self.period_s = PERIOD.read(key, value)?,
            "width" => self.width = WIDTH.read(key, value)?,
            _ => return Err(unknown_param(&INFO, key)),
        }
        Ok(())
    }

    fn is_animated(&self) -> bool {
        true
    }

    fn render(&mut self, t: f64, layout: &[LedPos], out: &mut [LinearRgb]) {
        let at = fract(cycles(t, self.period_s) + 0.4);
        let radius = at * (1.2 + self.width);
        let strength = 1.0 - 0.6 * at;
        for (pos, dst) in layout.iter().zip(out.iter_mut()) {
            let (x, y) = xy(*pos);
            let away = 2.0 * (x - 0.5).hypot(y - 0.5);
            let lit = smooth(1.0 - (away - radius).abs() / self.width);
            *dst = mix(self.background, self.color, lit * strength);
        }
    }
}
