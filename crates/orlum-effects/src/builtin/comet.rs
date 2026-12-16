// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Built-in `comet` effect: a bright dot with a fading tail that crosses the layout.

use std::sync::LazyLock;

use orlum_core::{EffectInfo, LedPos, LinearRgb, ParamValue, Result, Rgb};

use crate::Effect;
use crate::builtin::params::{self, FOUR_WAYS, Heading, Range};
use crate::builtin::pattern::{along, cycles, fract, mix, tail};
use crate::builtin::unknown_param;

const COLOR: Rgb = Rgb::new(0, 200, 255);
const BACKGROUND: Rgb = Rgb::BLACK;
const PERIOD: Range = Range {
    min: 0.5,
    max: 30.0,
    step: 0.1,
    default: 2.5,
};
const TAIL: Range = Range {
    min: 0.1,
    max: 1.0,
    step: 0.05,
    default: 0.4,
};

static INFO: LazyLock<EffectInfo> = LazyLock::new(|| EffectInfo {
    id: "comet".to_owned(),
    name: "Comet".to_owned(),
    description: "A bright dot with a fading tail that crosses the layout.".to_owned(),
    animated: true,
    params: vec![
        params::color("color", "Color", "Color of the comet.", COLOR),
        params::background(BACKGROUND),
        params::period("Time for one crossing in seconds.", &PERIOD),
        params::number(
            "tail",
            "Tail",
            "Length of the tail relative to the layout.",
            &TAIL,
            None,
        ),
        params::direction("Direction the comet flies.", FOUR_WAYS, "right"),
    ],
});

pub(crate) struct CometEffect {
    color: LinearRgb,
    background: LinearRgb,
    period_s: f64,
    tail: f64,
    heading: Heading,
}

impl Default for CometEffect {
    fn default() -> Self {
        Self {
            color: COLOR.to_linear(),
            background: BACKGROUND.to_linear(),
            period_s: PERIOD.default,
            tail: TAIL.default,
            heading: Heading::Right,
        }
    }
}

impl Effect for CometEffect {
    fn info(&self) -> &EffectInfo {
        &INFO
    }

    fn set_param(&mut self, key: &str, value: &ParamValue) -> Result<()> {
        match key {
            "color" => self.color = params::read_color(key, value)?,
            "background" => self.background = params::read_color(key, value)?,
            "period_s" => self.period_s = PERIOD.read(key, value)?,
            "tail" => self.tail = TAIL.read(key, value)?,
            "direction" => self.heading = Heading::read(key, value, FOUR_WAYS)?,
            _ => return Err(unknown_param(&INFO, key)),
        }
        Ok(())
    }

    fn is_animated(&self) -> bool {
        true
    }

    fn render(&mut self, t: f64, layout: &[LedPos], out: &mut [LinearRgb]) {
        // Starts part way across, so a still picture of it shows the comet.
        let head = fract(cycles(t, self.period_s) + 0.55) * (1.0 + self.tail);
        for (pos, dst) in layout.iter().zip(out.iter_mut()) {
            let lit = tail(head - along(self.heading, *pos), self.tail);
            *dst = mix(self.background, self.color, lit);
        }
    }
}
