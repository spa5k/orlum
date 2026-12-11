// SPDX-License-Identifier: GPL-3.0-or-later
//! Validation, type coercion, step snapping, and default filling for effect parameters.

use std::collections::BTreeMap;

use lightsmith_core::{
    EffectInfo, Error, ParamKind, ParamSpec, ParamValue, Result, Rgb, parse_color,
};
use serde_json::Value;

use crate::NormalizedParams;

/// Validate and normalize raw JSON parameters against an [`EffectInfo`].
///
/// - Rejects unknown keys with `invalid_params` (hint lists the valid keys).
/// - Coerces string values for color, color_list, number, and bool parameters (CLI `--param k=v`).
/// - Rejects wrong types, out-of-range numbers, unknown enum options, and out-of-bounds color lists.
/// - Snaps in-range numbers to their declared step.
/// - Fills omitted parameters with their spec defaults.
pub fn validate(info: &EffectInfo, raw: &BTreeMap<String, Value>) -> Result<NormalizedParams> {
    // Reject unknown keys first.
    for key in raw.keys() {
        if !info.params.iter().any(|spec| spec.key == *key) {
            return Err(unknown_key_error(info, key));
        }
    }

    let mut normalized = BTreeMap::new();
    for spec in &info.params {
        let value = match raw.get(&spec.key) {
            Some(raw_val) => validate_one(spec, raw_val)?,
            None => spec.default.clone(),
        };
        normalized.insert(spec.key.clone(), value);
    }

    Ok(normalized)
}

fn unknown_key_error(info: &EffectInfo, key: &str) -> Error {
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

fn validate_one(spec: &ParamSpec, val: &Value) -> Result<ParamValue> {
    match &spec.kind {
        ParamKind::Color => validate_color(spec, val),
        ParamKind::ColorList { min_len, max_len } => {
            validate_color_list(spec, val, *min_len, *max_len)
        }
        ParamKind::Number { min, max, step, .. } => validate_number(spec, val, *min, *max, *step),
        ParamKind::Enum { options } => validate_enum(spec, val, options),
        ParamKind::Bool => validate_bool(spec, val),
    }
}

fn validate_color(spec: &ParamSpec, val: &Value) -> Result<ParamValue> {
    let Some(s) = val.as_str() else {
        return Err(Error::invalid_params(format!(
            "parameter '{}' must be a color string, got {}",
            spec.key,
            json_type_name(val)
        ))
        .with_hint(
            "Accepted color formats: #rgb, #rrggbb, rrggbb, rgb(...), hsl(...), CSS named colors, Kelvin (1000k-40000k), or off.",
        ));
    };

    let rgb = parse_color_for_param(&spec.key, None, s)?;
    Ok(ParamValue::Color(rgb))
}

fn validate_color_list(
    spec: &ParamSpec,
    val: &Value,
    min_len: usize,
    max_len: usize,
) -> Result<ParamValue> {
    let colors: Vec<Rgb> = match val {
        Value::Array(items) => {
            if !(min_len..=max_len).contains(&items.len()) {
                return Err(Error::invalid_params(format!(
                    "parameter '{}' requires {min_len}..={max_len} colors, got {}",
                    spec.key,
                    items.len()
                )));
            }
            let mut out = Vec::with_capacity(items.len());
            for (idx, item) in items.iter().enumerate() {
                let Some(s) = item.as_str() else {
                    return Err(Error::invalid_params(format!(
                        "parameter '{}' item {idx} must be a color string, got {}",
                        spec.key,
                        json_type_name(item)
                    )));
                };
                out.push(parse_color_for_param(&spec.key, Some(idx), s)?);
            }
            out
        }
        Value::String(s) => {
            let tokens = parse_color_list_string(&spec.key, s)?;
            if !(min_len..=max_len).contains(&tokens.len()) {
                return Err(Error::invalid_params(format!(
                    "parameter '{}' requires {min_len}..={max_len} colors, got {}",
                    spec.key,
                    tokens.len()
                )));
            }
            let mut out = Vec::with_capacity(tokens.len());
            for (idx, token) in tokens.iter().enumerate() {
                out.push(parse_color_for_param(&spec.key, Some(idx), token)?);
            }
            out
        }
        _ => {
            return Err(Error::invalid_params(format!(
                "parameter '{}' must be a list of {min_len}..={max_len} colors, got {}",
                spec.key,
                json_type_name(val)
            )));
        }
    };

    Ok(ParamValue::ColorList(colors))
}

fn parse_color_list_string(key: &str, raw: &str) -> Result<Vec<String>> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    if trimmed.starts_with('[') && trimmed.ends_with(']') {
        let parsed: Vec<String> = serde_json::from_str(trimmed).map_err(|_| {
            Error::invalid_params(format!(
                "parameter '{key}' could not be parsed as a list of color strings"
            ))
        })?;
        return Ok(parsed);
    }

    // Split on top-level commas so functional colors like `rgb(255, 0, 0), rgb(0, 0, 255)` work.
    let mut parts = Vec::new();
    let mut depth: usize = 0;
    let mut start = 0;
    for (idx, ch) in trimmed.char_indices() {
        match ch {
            '(' => depth = depth.saturating_add(1),
            ')' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                parts.push(trimmed[start..idx].trim().to_owned());
                start = idx + 1;
            }
            _ => {}
        }
    }
    parts.push(trimmed[start..].trim().to_owned());
    Ok(parts)
}

fn parse_color_for_param(key: &str, index: Option<usize>, input: &str) -> Result<Rgb> {
    parse_color(input).map_err(|err| {
        let msg = match index {
            Some(idx) => format!("parameter '{key}' item {idx}: {}", err.message()),
            None => format!("parameter '{key}': {}", err.message()),
        };
        let mut wrapped = Error::invalid_params(msg);
        if let Some(hint) = err.hint() {
            wrapped = wrapped.with_hint(hint);
        }
        wrapped
    })
}

fn validate_number(
    spec: &ParamSpec,
    val: &Value,
    min: f64,
    max: f64,
    step: f64,
) -> Result<ParamValue> {
    let parsed = match val {
        Value::Number(n) => n.as_f64().ok_or_else(|| {
            Error::invalid_params(format!(
                "parameter '{}' must be a finite number in range {min}..={max}",
                spec.key
            ))
        })?,
        Value::String(s) => s.trim().parse::<f64>().map_err(|_| {
            Error::invalid_params(format!(
                "parameter '{}' must be a number in range {min}..={max}, got '{s}'",
                spec.key
            ))
        })?,
        _ => {
            return Err(Error::invalid_params(format!(
                "parameter '{}' must be a number in range {min}..={max}, got {}",
                spec.key,
                json_type_name(val)
            )));
        }
    };

    if !parsed.is_finite() || !(min..=max).contains(&parsed) {
        return Err(Error::invalid_params(format!(
            "parameter '{}' value {parsed} is outside allowed range {min}..={max}",
            spec.key
        )));
    }

    let snapped = if step.is_finite() && step > 0.0 {
        snap_to_step(parsed, min, max, step)
    } else if parsed == 0.0 {
        0.0
    } else {
        parsed
    };

    Ok(ParamValue::Number(snapped))
}

fn validate_enum(spec: &ParamSpec, val: &Value, options: &[String]) -> Result<ParamValue> {
    let Some(s) = val.as_str() else {
        return Err(Error::invalid_params(format!(
            "parameter '{}' must be one of [{}], got {}",
            spec.key,
            options.join(", "),
            json_type_name(val)
        )));
    };

    if options.iter().any(|opt| opt == s) {
        Ok(ParamValue::Enum(s.to_owned()))
    } else {
        Err(Error::invalid_params(format!(
            "invalid value '{s}' for parameter '{}' (allowed: {})",
            spec.key,
            options.join(", ")
        ))
        .with_hint(format!(
            "Allowed values for '{}': {}.",
            spec.key,
            options.join(", ")
        )))
    }
}

fn validate_bool(spec: &ParamSpec, val: &Value) -> Result<ParamValue> {
    match val {
        Value::Bool(b) => Ok(ParamValue::Bool(*b)),
        Value::String(s) => match s.trim().to_ascii_lowercase().as_str() {
            "true" => Ok(ParamValue::Bool(true)),
            "false" => Ok(ParamValue::Bool(false)),
            _ => Err(Error::invalid_params(format!(
                "parameter '{}' must be a boolean (true or false), got '{s}'",
                spec.key
            ))),
        },
        _ => Err(Error::invalid_params(format!(
            "parameter '{}' must be a boolean (true or false), got {}",
            spec.key,
            json_type_name(val)
        ))),
    }
}

fn snap_to_step(v: f64, min: f64, max: f64, step: f64) -> f64 {
    let steps = ((v - min) / step).round();
    let decimal_scale = match (decimal_places(min), decimal_places(step)) {
        (Some(p_min), Some(p_step)) => Some(10_f64.powi(p_min.max(p_step))),
        _ => None,
    };

    let clean = |x: f64| match decimal_scale {
        Some(scale) => (x * scale).round() / scale,
        None => x,
    };

    let mut snapped = clean(min + steps * step);
    if snapped > max {
        let prev = clean(min + (steps - 1.0) * step);
        snapped = if prev >= min { prev } else { max };
    }
    snapped = snapped.clamp(min, max);
    if snapped == 0.0 { 0.0 } else { snapped }
}

fn decimal_places(x: f64) -> Option<i32> {
    for p in 0..=9 {
        let scale = 10_f64.powi(p);
        let scaled = x * scale;
        if (scaled - scaled.round()).abs() <= 1e-9 * scaled.abs().max(1.0) {
            return Some(p);
        }
    }
    None
}

fn json_type_name(val: &Value) -> &'static str {
    match val {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}
