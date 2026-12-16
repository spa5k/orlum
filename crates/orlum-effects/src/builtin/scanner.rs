// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Built-in `scanner` effect: a glow that sweeps from one end to the other and back.

use std::sync::LazyLock;

use orlum_core::{EffectInfo, LedPos, LinearRgb, ParamValue, Result, Rgb};

use crate::Effect;
use crate::builtin::params::{self, Heading, Range, TWO_WAYS};
use crate::builtin::pattern::{along, cycles, fract, mix};
use crate::builtin::unknown_param;

const COLOR: Rgb = Rgb::new(255, 20, 20);
const BACKGROUND: Rgb = Rgb::BLACK;
const PERIOD: Range = Range {
    min: 1.0,
    max: 30.0,
    step: 0.1,
    default: 3.0,
};
const WIDTH: Range = Range {
    min: 0.05,
    max: 1.0,
    step: 0.05,
    default: 0.25,
};

static INFO: LazyLock<EffectInfo> = LazyLock::new(|| EffectInfo {
    id: "scanner".to_owned(),
    name: "Scanner".to_owned(),
    description: "A glow that sweeps back and forth across the layout.".to_owned(),
    animated: true,
    params: vec![
        params::color("color", "Color", "Color of the glow.", COLOR),
        params::background(BACKGROUND),
        params::period("Time there and back in seconds.", &PERIOD),
        params::number(
            "width",
            "Width",
            "Reach of the glow to each side, relative to the layout.",
            &WIDTH,
            None,
        ),
        params::direction("Axis the glow sweeps along.", TWO_WAYS, "horizontal"),
    ],
});

pub(crate) struct ScannerEffect {
    color: LinearRgb,
    background: LinearRgb,
    period_s: f64,
    width: f64,
    heading: Heading,
}

impl Default for ScannerEffect {
    fn default() -> Self {
        Self {
            color: COLOR.to_linear(),
            background: BACKGROUND.to_linear(),
            period_s: PERIOD.default,
            width: WIDTH.default,
            heading: Heading::Right,
        }
    }
}

impl Effect for ScannerEffect {
    fn info(&self) -> &EffectInfo {
        &INFO
    }

    fn set_param(&mut self, key: &str, value: &ParamValue) -> Result<()> {
        match key {
            "color" => self.color = params::read_color(key, value)?,
            "background" => self.background = params::read_color(key, value)?,
            "period_s" => self.period_s = PERIOD.read(key, value)?,
            "width" => self.width = WIDTH.read(key, value)?,
            "direction" => self.heading = Heading::read(key, value, TWO_WAYS)?,
            _ => return Err(unknown_param(&INFO, key)),
        }
        Ok(())
    }

    fn is_animated(&self) -> bool {
        true
    }

    fn render(&mut self, t: f64, layout: &[LedPos], out: &mut [LinearRgb]) {
        let at = fract(cycles(t, self.period_s) + 0.25);
        let center = 1.0 - (2.0 * at - 1.0).abs();
        for (pos, dst) in layout.iter().zip(out.iter_mut()) {
            let away = (along(self.heading, *pos) - center).abs();
            let lit = (1.0 - away / self.width).max(0.0);
            *dst = mix(self.background, self.color, lit * lit);
        }
    }
}
