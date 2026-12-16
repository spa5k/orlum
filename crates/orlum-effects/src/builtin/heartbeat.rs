// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Built-in `heartbeat` effect: two quick pulses and a rest.

use std::sync::LazyLock;

use orlum_core::{EffectInfo, LedPos, LinearRgb, ParamValue, Result, Rgb};

use crate::Effect;
use crate::builtin::params::{self, Range};
use crate::builtin::pattern::{cycles, dim, fract, smooth};
use crate::builtin::unknown_param;

const COLOR: Rgb = Rgb::new(255, 30, 60);
/// At the fastest the lights pulse 2.5 times a second: under the three a second that can
/// trouble people with photosensitive epilepsy.
const PERIOD: Range = Range {
    min: 0.8,
    max: 10.0,
    step: 0.1,
    default: 1.4,
};
const MIN_LEVEL: Range = Range {
    min: 0.0,
    max: 1.0,
    step: 0.01,
    default: 0.08,
};

static INFO: LazyLock<EffectInfo> = LazyLock::new(|| EffectInfo {
    id: "heartbeat".to_owned(),
    name: "Heartbeat".to_owned(),
    description: "Pulse a color twice, then rest, like a heart.".to_owned(),
    animated: true,
    params: vec![
        params::color("color", "Color", "Color of the beat.", COLOR),
        params::period("Duration of one heartbeat in seconds.", &PERIOD),
        params::number(
            "min_level",
            "Minimum Level",
            "Linear brightness between beats.",
            &MIN_LEVEL,
            None,
        ),
    ],
});

pub(crate) struct HeartbeatEffect {
    color: LinearRgb,
    period_s: f64,
    min_level: f64,
}

impl Default for HeartbeatEffect {
    fn default() -> Self {
        Self {
            color: COLOR.to_linear(),
            period_s: PERIOD.default,
            min_level: MIN_LEVEL.default,
        }
    }
}

impl Effect for HeartbeatEffect {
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

    fn render(&mut self, t: f64, _layout: &[LedPos], out: &mut [LinearRgb]) {
        // Starts at the top of the first beat, so a still picture of it is lit.
        let at = fract(cycles(t, self.period_s) + 0.12);
        let pulse = |center: f64, width: f64| smooth(1.0 - (at - center).abs() / width);
        let beat = pulse(0.12, 0.12).max(0.55 * pulse(0.38, 0.16));
        out.fill(dim(
            self.color,
            self.min_level + (1.0 - self.min_level) * beat,
        ));
    }
}
