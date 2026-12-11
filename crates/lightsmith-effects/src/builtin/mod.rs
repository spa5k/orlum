// SPDX-License-Identifier: GPL-3.0-or-later
//! Built-in software lighting effects and shared parameter helpers.

mod breathing;
mod gradient;
mod rainbow_wave;
mod spectrum_cycle;
mod static_effect;

use lightsmith_core::{EffectInfo, Error, ParamValue, Result, Rgb};

use crate::Registry;

use breathing::BreathingEffect;
use gradient::GradientEffect;
use rainbow_wave::RainbowWaveEffect;
use spectrum_cycle::SpectrumCycleEffect;
use static_effect::StaticEffect;

/// Register the five built-in effects in contract order:
/// `static`, `breathing`, `spectrum-cycle`, `rainbow-wave`, `gradient`.
pub(crate) fn register_builtins(reg: &mut Registry) {
    reg.register(StaticEffect::effect_info().clone(), || {
        Box::new(StaticEffect::new())
    });
    reg.register(BreathingEffect::effect_info().clone(), || {
        Box::new(BreathingEffect::new())
    });
    reg.register(SpectrumCycleEffect::effect_info().clone(), || {
        Box::new(SpectrumCycleEffect::new())
    });
    reg.register(RainbowWaveEffect::effect_info().clone(), || {
        Box::new(RainbowWaveEffect::new())
    });
    reg.register(GradientEffect::effect_info().clone(), || {
        Box::new(GradientEffect::new())
    });
}

pub(crate) fn unknown_param(info: &EffectInfo, key: &str) -> Error {
    let err = Error::invalid_params(format!(
        "unknown parameter '{key}' for effect '{}'",
        info.id
    ));
    if info.params.is_empty() {
        err.with_hint(format!("Effect '{}' takes no parameters.", info.id))
    } else {
        let keys: Vec<&str> = info.params.iter().map(|p| p.key.as_str()).collect();
        err.with_hint(format!("Valid parameters: {}.", keys.join(", ")))
    }
}

pub(crate) fn expect_color(key: &str, value: &ParamValue) -> Result<Rgb> {
    match value {
        ParamValue::Color(rgb) => Ok(*rgb),
        _ => Err(Error::invalid_params(format!(
            "parameter '{key}' expects a color value"
        ))),
    }
}

pub(crate) fn expect_color_list<'a>(
    key: &str,
    value: &'a ParamValue,
    min_len: usize,
    max_len: usize,
) -> Result<&'a [Rgb]> {
    match value {
        ParamValue::ColorList(colors) => {
            if !(min_len..=max_len).contains(&colors.len()) {
                return Err(Error::invalid_params(format!(
                    "parameter '{key}' requires {min_len}..={max_len} colors, got {}",
                    colors.len()
                )));
            }
            Ok(colors.as_slice())
        }
        _ => Err(Error::invalid_params(format!(
            "parameter '{key}' expects a list of {min_len}..={max_len} colors"
        ))),
    }
}

pub(crate) fn expect_number(key: &str, value: &ParamValue, min: f64, max: f64) -> Result<f64> {
    match value {
        ParamValue::Number(v) => {
            if !v.is_finite() || !(min..=max).contains(v) {
                return Err(Error::invalid_params(format!(
                    "parameter '{key}' value {v} is outside allowed range {min}..={max}"
                )));
            }
            Ok(*v)
        }
        _ => Err(Error::invalid_params(format!(
            "parameter '{key}' expects a number in range {min}..={max}"
        ))),
    }
}

pub(crate) fn expect_enum<'a>(
    key: &str,
    value: &'a ParamValue,
    options: &[&str],
) -> Result<&'a str> {
    match value {
        ParamValue::Enum(s) => {
            if options.contains(&s.as_str()) {
                Ok(s.as_str())
            } else {
                Err(Error::invalid_params(format!(
                    "invalid value '{s}' for parameter '{key}' (allowed: {})",
                    options.join(", ")
                ))
                .with_hint(format!(
                    "Allowed values for '{key}': {}.",
                    options.join(", ")
                )))
            }
        }
        _ => Err(Error::invalid_params(format!(
            "parameter '{key}' expects one of [{}]",
            options.join(", ")
        ))),
    }
}
