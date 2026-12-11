// SPDX-License-Identifier: GPL-3.0-or-later
//! Built-in `static` effect: uniform solid color.

use std::sync::OnceLock;

use lightsmith_core::{
    EffectInfo, LedPos, LinearRgb, ParamKind, ParamSpec, ParamValue, Result, Rgb,
};

use crate::Effect;
use crate::builtin::{expect_color, unknown_param};

const DEFAULT_COLOR: Rgb = Rgb::WHITE;

static INFO: OnceLock<EffectInfo> = OnceLock::new();

pub(crate) struct StaticEffect {
    linear_color: LinearRgb,
}

impl StaticEffect {
    pub(crate) fn effect_info() -> &'static EffectInfo {
        INFO.get_or_init(|| EffectInfo {
            id: "static".to_owned(),
            name: "Static".to_owned(),
            description: "Display a single solid color across all LEDs.".to_owned(),
            animated: false,
            params: vec![ParamSpec {
                key: "color".to_owned(),
                label: "Color".to_owned(),
                description: Some("Solid fill color.".to_owned()),
                default: ParamValue::Color(DEFAULT_COLOR),
                kind: ParamKind::Color,
            }],
        })
    }

    pub(crate) fn new() -> Self {
        Self {
            linear_color: DEFAULT_COLOR.to_linear(),
        }
    }
}

impl Effect for StaticEffect {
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
            _ => Err(unknown_param(self.info(), key)),
        }
    }

    fn is_animated(&self) -> bool {
        false
    }

    fn render(&mut self, _t: f64, _layout: &[LedPos], out: &mut [LinearRgb]) {
        out.fill(self.linear_color);
    }
}
