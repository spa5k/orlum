// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Built-in `aurora` effect: slow curtains of color that drift and glow.

use std::sync::LazyLock;

use orlum_core::{EffectInfo, LedPos, LinearRgb, ParamValue, Result, Rgb};

use crate::Effect;
use crate::builtin::params::{self, Range};
use crate::builtin::pattern::{cycles, dim, noise, ring, smooth, xy};
use crate::builtin::unknown_param;
use crate::color_math::Oklab;

const COLORS: [Rgb; 3] = [
    Rgb::new(0, 255, 135),
    Rgb::new(0, 195, 255),
    Rgb::new(122, 0, 255),
];
const PERIOD: Range = Range {
    min: 2.0,
    max: 120.0,
    step: 0.5,
    default: 12.0,
};

static INFO: LazyLock<EffectInfo> = LazyLock::new(|| EffectInfo {
    id: "aurora".to_owned(),
    name: "Aurora".to_owned(),
    description: "Soft curtains of 2–8 colors that drift slowly across the layout.".to_owned(),
    animated: true,
    params: vec![
        params::colors("The colors that drift into each other.", &COLORS),
        params::period("Pace of the drift in seconds.", &PERIOD),
    ],
});

pub(crate) struct AuroraEffect {
    stops: Vec<Oklab>,
    period_s: f64,
}

impl Default for AuroraEffect {
    fn default() -> Self {
        Self {
            stops: params::oklab(&COLORS),
            period_s: PERIOD.default,
        }
    }
}

impl Effect for AuroraEffect {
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

    fn render(&mut self, t: f64, layout: &[LedPos], out: &mut [LinearRgb]) {
        let at = cycles(t, self.period_s);
        for (pos, dst) in layout.iter().zip(out.iter_mut()) {
            let (x, y) = xy(*pos);
            let drift = x * 0.5 + 1.5 * noise(x * 2.0, at * 2.0, 31) + at * 0.5;
            let glow = smooth(noise(x * 3.0, y * 2.0 + at * 3.0, 32));
            *dst = dim(ring(&self.stops, drift), 0.2 + 0.8 * glow);
        }
    }
}
