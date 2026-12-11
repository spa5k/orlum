// SPDX-License-Identifier: GPL-3.0-or-later
//! Built-in `breathing` effect: smooth linear-luminance pulse between full and `min_level`.

use std::f64::consts::TAU;
use std::sync::OnceLock;

use lightsmith_core::{
    EffectInfo, LedPos, LinearRgb, ParamKind, ParamSpec, ParamValue, Result, Rgb,
};

use crate::Effect;
use crate::builtin::{expect_color, expect_number, unknown_param};

const DEFAULT_COLOR: Rgb = Rgb::WHITE;
const PERIOD_MIN: f64 = 0.5;
const PERIOD_MAX: f64 = 30.0;
const PERIOD_STEP: f64 = 0.1;
const PERIOD_DEFAULT: f64 = 4.0;
const MIN_LEVEL_MIN: f64 = 0.0;
const MIN_LEVEL_MAX: f64 = 1.0;
const MIN_LEVEL_STEP: f64 = 0.01;
const MIN_LEVEL_DEFAULT: f64 = 0.0;

static INFO: OnceLock<EffectInfo> = OnceLock::new();

pub(crate) struct BreathingEffect {
    linear_color: LinearRgb,
    period_s: f64,
    min_level: f64,
}

impl BreathingEffect {
    pub(crate) fn effect_info() -> &'static EffectInfo {
        INFO.get_or_init(|| EffectInfo {
            id: "breathing".to_owned(),
            name: "Breathing".to_owned(),
            description: "Smoothly pulse a color between full brightness and a minimum level."
                .to_owned(),
            animated: true,
            params: vec![
                ParamSpec {
                    key: "color".to_owned(),
                    label: "Color".to_owned(),
                    description: Some("Base color to pulse.".to_owned()),
                    default: ParamValue::Color(DEFAULT_COLOR),
                    kind: ParamKind::Color,
                },
                ParamSpec {
                    key: "period_s".to_owned(),
                    label: "Period".to_owned(),
                    description: Some("Duration of one full breath cycle in seconds.".to_owned()),
                    default: ParamValue::Number(PERIOD_DEFAULT),
                    kind: ParamKind::Number {
                        min: PERIOD_MIN,
                        max: PERIOD_MAX,
                        step: PERIOD_STEP,
                        unit: Some("s".to_owned()),
                    },
                },
                ParamSpec {
                    key: "min_level".to_owned(),
                    label: "Minimum Level".to_owned(),
                    description: Some("Minimum linear brightness scale at the trough.".to_owned()),
                    default: ParamValue::Number(MIN_LEVEL_DEFAULT),
                    kind: ParamKind::Number {
                        min: MIN_LEVEL_MIN,
                        max: MIN_LEVEL_MAX,
                        step: MIN_LEVEL_STEP,
                        unit: None,
                    },
                },
            ],
        })
    }

    pub(crate) fn new() -> Self {
        Self {
            linear_color: DEFAULT_COLOR.to_linear(),
            period_s: PERIOD_DEFAULT,
            min_level: MIN_LEVEL_DEFAULT,
        }
    }
}

impl Effect for BreathingEffect {
    fn info(&self) -> &EffectInfo {
        Self::effect_info()
    }

    fn set_param(&mut self, key: &str, value: &ParamValue) -> Result<()> {
        match key {
            "color" => {
                let rgb = expect_color(key, value)?;
                self.linear_color = rgb.to_linear();
                Ok(())
            }
            "period_s" => {
                self.period_s = expect_number(key, value, PERIOD_MIN, PERIOD_MAX)?;
                Ok(())
            }
            "min_level" => {
                self.min_level = expect_number(key, value, MIN_LEVEL_MIN, MIN_LEVEL_MAX)?;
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
        let phase = (t / self.period_s).rem_euclid(1.0);
        let wave = 0.5 * (1.0 + (TAU * phase).cos());
        let scale = (self.min_level + (1.0 - self.min_level) * wave) as f32;
        let color = LinearRgb::new(
            self.linear_color.r * scale,
            self.linear_color.g * scale,
            self.linear_color.b * scale,
        );
        out.fill(color);
    }
}
