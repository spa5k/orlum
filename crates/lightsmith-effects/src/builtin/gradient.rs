// SPDX-License-Identifier: GPL-3.0-or-later
//! Built-in `gradient` effect: 2–8 colors interpolated across the layout in Oklab.

use std::sync::OnceLock;

use lightsmith_core::{
    EffectInfo, LedPos, LinearRgb, ParamKind, ParamSpec, ParamValue, Result, Rgb,
};

use crate::Effect;
use crate::builtin::{expect_color_list, expect_enum, expect_number, unknown_param};
use crate::color_math::Oklab;

const COLORS_MIN_LEN: usize = 2;
const COLORS_MAX_LEN: usize = 8;
const DEFAULT_COLORS: [Rgb; 2] = [Rgb::new(255, 0, 0), Rgb::new(0, 0, 255)];

const DIRECTION_OPTIONS: &[&str] = &["horizontal", "vertical"];
const DIRECTION_DEFAULT: &str = "horizontal";

const SPEED_MIN: f64 = 0.0;
const SPEED_MAX: f64 = 2.0;
const SPEED_STEP: f64 = 0.05;
const SPEED_DEFAULT: f64 = 0.0;

static INFO: OnceLock<EffectInfo> = OnceLock::new();

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GradientDirection {
    Horizontal,
    Vertical,
}

pub(crate) struct GradientEffect {
    oklab_stops: Vec<Oklab>,
    direction: GradientDirection,
    speed: f64,
}

impl GradientEffect {
    pub(crate) fn effect_info() -> &'static EffectInfo {
        INFO.get_or_init(|| EffectInfo {
            id: "gradient".to_owned(),
            name: "Gradient".to_owned(),
            description: "Interpolate 2–8 colors smoothly across the layout in Oklab.".to_owned(),
            animated: false,
            params: vec![
                ParamSpec {
                    key: "colors".to_owned(),
                    label: "Colors".to_owned(),
                    description: Some("2 to 8 color stops along the gradient.".to_owned()),
                    default: ParamValue::ColorList(DEFAULT_COLORS.to_vec()),
                    kind: ParamKind::ColorList {
                        min_len: COLORS_MIN_LEN,
                        max_len: COLORS_MAX_LEN,
                    },
                },
                ParamSpec {
                    key: "direction".to_owned(),
                    label: "Direction".to_owned(),
                    description: Some("Axis along which colors are interpolated.".to_owned()),
                    default: ParamValue::Enum(DIRECTION_DEFAULT.to_owned()),
                    kind: ParamKind::Enum {
                        options: DIRECTION_OPTIONS.iter().map(|s| (*s).to_owned()).collect(),
                    },
                },
                ParamSpec {
                    key: "speed".to_owned(),
                    label: "Speed".to_owned(),
                    description: Some(
                        "Scroll speed in cycles per second (0 for a static gradient).".to_owned(),
                    ),
                    default: ParamValue::Number(SPEED_DEFAULT),
                    kind: ParamKind::Number {
                        min: SPEED_MIN,
                        max: SPEED_MAX,
                        step: SPEED_STEP,
                        unit: Some("cycles/s".to_owned()),
                    },
                },
            ],
        })
    }

    pub(crate) fn new() -> Self {
        Self {
            oklab_stops: DEFAULT_COLORS
                .iter()
                .map(|c| Oklab::from_linear(c.to_linear()))
                .collect(),
            direction: GradientDirection::Horizontal,
            speed: SPEED_DEFAULT,
        }
    }
}

impl Effect for GradientEffect {
    fn info(&self) -> &EffectInfo {
        Self::effect_info()
    }

    fn set_param(&mut self, key: &str, value: &ParamValue) -> Result<()> {
        match key {
            "colors" => {
                let colors = expect_color_list(key, value, COLORS_MIN_LEN, COLORS_MAX_LEN)?;
                self.oklab_stops = colors
                    .iter()
                    .map(|c| Oklab::from_linear(c.to_linear()))
                    .collect();
                Ok(())
            }
            "direction" => {
                self.direction = match expect_enum(key, value, DIRECTION_OPTIONS)? {
                    "horizontal" => GradientDirection::Horizontal,
                    "vertical" => GradientDirection::Vertical,
                    _ => unreachable!(),
                };
                Ok(())
            }
            "speed" => {
                self.speed = expect_number(key, value, SPEED_MIN, SPEED_MAX)?;
                Ok(())
            }
            _ => Err(unknown_param(self.info(), key)),
        }
    }

    fn is_animated(&self) -> bool {
        self.speed > 0.0
    }

    fn render(&mut self, t: f64, layout: &[LedPos], out: &mut [LinearRgb]) {
        let n = self.oklab_stops.len();
        if n == 0 {
            out.fill(LinearRgb::BLACK);
            return;
        }
        if n == 1 {
            out.fill(self.oklab_stops[0].to_linear());
            return;
        }

        if self.speed > 0.0 {
            // Cyclic wrap across all stops (stop[0] -> ... -> stop[n-1] -> stop[0]) for seamless scrolling.
            let t = if t.is_finite() { t } else { 0.0 };
            let phase = (t * self.speed).rem_euclid(1.0) as f32;
            let n_f = n as f32;

            for (pos, dst) in layout.iter().zip(out.iter_mut()) {
                let coord = match self.direction {
                    GradientDirection::Horizontal => pos.x,
                    GradientDirection::Vertical => pos.y,
                };
                let coord = if coord.is_finite() { coord } else { 0.0 };
                let u = (coord - phase).rem_euclid(1.0);
                let scaled = u * n_f;
                let floor = scaled.floor();
                let idx = (floor as usize) % n;
                let next = (idx + 1) % n;
                let frac = scaled - floor;
                *dst = self.oklab_stops[idx]
                    .lerp(self.oklab_stops[next], frac)
                    .to_linear();
            }
        } else {
            // Open interpolation from stop[0] at 0.0 to stop[n-1] at 1.0.
            let segments = (n - 1) as f32;
            let last_seg = n - 2;

            for (pos, dst) in layout.iter().zip(out.iter_mut()) {
                let coord = match self.direction {
                    GradientDirection::Horizontal => pos.x,
                    GradientDirection::Vertical => pos.y,
                };
                let u = if coord.is_finite() {
                    coord.clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let scaled = u * segments;
                let idx = (scaled.floor() as usize).min(last_seg);
                let frac = scaled - idx as f32;
                *dst = self.oklab_stops[idx]
                    .lerp(self.oklab_stops[idx + 1], frac)
                    .to_linear();
            }
        }
    }
}
