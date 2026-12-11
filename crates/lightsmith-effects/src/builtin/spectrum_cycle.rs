// SPDX-License-Identifier: GPL-3.0-or-later
//! Built-in `spectrum-cycle` effect: all LEDs cycling HSV hue together.

use std::sync::OnceLock;

use lightsmith_core::{EffectInfo, LedPos, LinearRgb, ParamKind, ParamSpec, ParamValue, Result};

use crate::Effect;
use crate::builtin::{expect_number, unknown_param};
use crate::color_math::hsv_hue_to_linear;

const PERIOD_MIN: f64 = 1.0;
const PERIOD_MAX: f64 = 120.0;
const PERIOD_STEP: f64 = 0.5;
const PERIOD_DEFAULT: f64 = 10.0;

static INFO: OnceLock<EffectInfo> = OnceLock::new();

pub(crate) struct SpectrumCycleEffect {
    period_s: f64,
}

impl SpectrumCycleEffect {
    pub(crate) fn effect_info() -> &'static EffectInfo {
        INFO.get_or_init(|| EffectInfo {
            id: "spectrum-cycle".to_owned(),
            name: "Spectrum Cycle".to_owned(),
            description: "Cycle all LEDs smoothly through the full color spectrum together."
                .to_owned(),
            animated: true,
            params: vec![ParamSpec {
                key: "period_s".to_owned(),
                label: "Period".to_owned(),
                description: Some("Duration of one full hue cycle in seconds.".to_owned()),
                default: ParamValue::Number(PERIOD_DEFAULT),
                kind: ParamKind::Number {
                    min: PERIOD_MIN,
                    max: PERIOD_MAX,
                    step: PERIOD_STEP,
                    unit: Some("s".to_owned()),
                },
            }],
        })
    }

    pub(crate) fn new() -> Self {
        Self {
            period_s: PERIOD_DEFAULT,
        }
    }
}

impl Effect for SpectrumCycleEffect {
    fn info(&self) -> &EffectInfo {
        Self::effect_info()
    }

    fn set_param(&mut self, key: &str, value: &ParamValue) -> Result<()> {
        match key {
            "period_s" => {
                self.period_s = expect_number(key, value, PERIOD_MIN, PERIOD_MAX)?;
                Ok(())
            }
            _ => Err(unknown_param(self.info(), key)),
        }
    }

    fn is_animated(&self) -> bool {
        true
    }

    fn render(&mut self, t: f64, _layout: &[LedPos], out: &mut [LinearRgb]) {
        let t = if t.is_finite() { t } else { 0.0 };
        let hue = (t / self.period_s).rem_euclid(1.0) as f32;
        out.fill(hsv_hue_to_linear(hue));
    }
}
