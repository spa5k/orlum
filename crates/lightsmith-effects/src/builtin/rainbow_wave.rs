// SPDX-License-Identifier: GPL-3.0-or-later
//! Built-in `rainbow-wave` effect: spatial HSV rainbow wave moving across the layout.

use std::sync::OnceLock;

use lightsmith_core::{EffectInfo, LedPos, LinearRgb, ParamKind, ParamSpec, ParamValue, Result};

use crate::Effect;
use crate::builtin::{expect_enum, expect_number, unknown_param};
use crate::color_math::hsv_hue_to_linear;

const PERIOD_MIN: f64 = 0.5;
const PERIOD_MAX: f64 = 60.0;
const PERIOD_STEP: f64 = 0.1;
const PERIOD_DEFAULT: f64 = 5.0;

const WAVELENGTH_MIN: f64 = 0.1;
const WAVELENGTH_MAX: f64 = 4.0;
const WAVELENGTH_STEP: f64 = 0.05;
const WAVELENGTH_DEFAULT: f64 = 1.0;

const DIRECTION_OPTIONS: &[&str] = &["left", "right", "up", "down"];
const DIRECTION_DEFAULT: &str = "right";

static INFO: OnceLock<EffectInfo> = OnceLock::new();

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WaveDirection {
    Left,
    Right,
    Up,
    Down,
}

pub(crate) struct RainbowWaveEffect {
    period_s: f64,
    wavelength: f64,
    direction: WaveDirection,
}

impl RainbowWaveEffect {
    pub(crate) fn effect_info() -> &'static EffectInfo {
        INFO.get_or_init(|| EffectInfo {
            id: "rainbow-wave".to_owned(),
            name: "Rainbow Wave".to_owned(),
            description: "A moving rainbow wave flowing across the spatial layout.".to_owned(),
            animated: true,
            params: vec![
                ParamSpec {
                    key: "period_s".to_owned(),
                    label: "Period".to_owned(),
                    description: Some(
                        "Time for one full hue cycle at each LED in seconds.".to_owned(),
                    ),
                    default: ParamValue::Number(PERIOD_DEFAULT),
                    kind: ParamKind::Number {
                        min: PERIOD_MIN,
                        max: PERIOD_MAX,
                        step: PERIOD_STEP,
                        unit: Some("s".to_owned()),
                    },
                },
                ParamSpec {
                    key: "wavelength".to_owned(),
                    label: "Wavelength".to_owned(),
                    description: Some(
                        "Width of one full rainbow cycle relative to the normalized layout."
                            .to_owned(),
                    ),
                    default: ParamValue::Number(WAVELENGTH_DEFAULT),
                    kind: ParamKind::Number {
                        min: WAVELENGTH_MIN,
                        max: WAVELENGTH_MAX,
                        step: WAVELENGTH_STEP,
                        unit: None,
                    },
                },
                ParamSpec {
                    key: "direction".to_owned(),
                    label: "Direction".to_owned(),
                    description: Some("Direction the wave travels across the layout.".to_owned()),
                    default: ParamValue::Enum(DIRECTION_DEFAULT.to_owned()),
                    kind: ParamKind::Enum {
                        options: DIRECTION_OPTIONS.iter().map(|s| (*s).to_owned()).collect(),
                    },
                },
            ],
        })
    }

    pub(crate) fn new() -> Self {
        Self {
            period_s: PERIOD_DEFAULT,
            wavelength: WAVELENGTH_DEFAULT,
            direction: WaveDirection::Right,
        }
    }
}

impl Effect for RainbowWaveEffect {
    fn info(&self) -> &EffectInfo {
        Self::effect_info()
    }

    fn set_param(&mut self, key: &str, value: &ParamValue) -> Result<()> {
        match key {
            "period_s" => {
                self.period_s = expect_number(key, value, PERIOD_MIN, PERIOD_MAX)?;
                Ok(())
            }
            "wavelength" => {
                self.wavelength = expect_number(key, value, WAVELENGTH_MIN, WAVELENGTH_MAX)?;
                Ok(())
            }
            "direction" => {
                self.direction = match expect_enum(key, value, DIRECTION_OPTIONS)? {
                    "left" => WaveDirection::Left,
                    "right" => WaveDirection::Right,
                    "up" => WaveDirection::Up,
                    "down" => WaveDirection::Down,
                    _ => unreachable!(),
                };
                Ok(())
            }
            _ => Err(unknown_param(self.info(), key)),
        }
    }

    fn is_animated(&self) -> bool {
        true
    }

    fn render(&mut self, t: f64, layout: &[LedPos], out: &mut [LinearRgb]) {
        let t = if t.is_finite() { t } else { 0.0 };
        let time_phase = (t / self.period_s).rem_euclid(1.0) as f32;
        let inv_wavelength = (1.0 / self.wavelength) as f32;

        for (pos, dst) in layout.iter().zip(out.iter_mut()) {
            let coord = match self.direction {
                WaveDirection::Right => pos.x,
                WaveDirection::Left => 1.0 - pos.x,
                WaveDirection::Down => pos.y,
                WaveDirection::Up => 1.0 - pos.y,
            };
            let coord = if coord.is_finite() { coord } else { 0.0 };
            let hue = coord * inv_wavelength - time_phase;
            *dst = hsv_hue_to_linear(hue);
        }
    }
}
