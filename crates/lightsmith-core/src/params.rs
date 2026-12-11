// SPDX-License-Identifier: GPL-3.0-or-later
//! Effect parameter wire types (`ParamValue`, `ParamKind`, `ParamSpec`, `EffectInfo`).

use std::collections::HashSet;
use std::fmt;

use serde::de::{SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::color::{Rgb, parse_strict_hex6};
use crate::error::{Error, Result};

/// Untagged parameter value used by effects in IPC, `state.toml`, and profiles.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub enum ParamValue {
    Bool(bool),
    Number(f64),
    Color(Rgb),
    ColorList(Vec<Rgb>),
    Enum(String),
}

impl Serialize for ParamValue {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        match self {
            Self::Bool(v) => serializer.serialize_bool(*v),
            Self::Number(v) => serializer.serialize_f64(*v),
            Self::Color(c) => c.serialize(serializer),
            Self::ColorList(list) => list.serialize(serializer),
            Self::Enum(s) => serializer.serialize_str(s),
        }
    }
}

impl<'de> Deserialize<'de> for ParamValue {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        struct ParamValueVisitor;

        impl<'de> Visitor<'de> for ParamValueVisitor {
            type Value = ParamValue;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a boolean, number, string, #rrggbb color, or list of colors")
            }

            fn visit_bool<E: serde::de::Error>(
                self,
                v: bool,
            ) -> std::result::Result<Self::Value, E> {
                Ok(ParamValue::Bool(v))
            }

            fn visit_i64<E: serde::de::Error>(self, v: i64) -> std::result::Result<Self::Value, E> {
                Ok(ParamValue::Number(v as f64))
            }

            fn visit_u64<E: serde::de::Error>(self, v: u64) -> std::result::Result<Self::Value, E> {
                Ok(ParamValue::Number(v as f64))
            }

            fn visit_f64<E: serde::de::Error>(self, v: f64) -> std::result::Result<Self::Value, E> {
                Ok(ParamValue::Number(v))
            }

            fn visit_str<E: serde::de::Error>(
                self,
                v: &str,
            ) -> std::result::Result<Self::Value, E> {
                if let Some(rgb) = parse_strict_hex6(v) {
                    Ok(ParamValue::Color(rgb))
                } else {
                    Ok(ParamValue::Enum(v.to_owned()))
                }
            }

            fn visit_string<E: serde::de::Error>(
                self,
                v: String,
            ) -> std::result::Result<Self::Value, E> {
                if let Some(rgb) = parse_strict_hex6(&v) {
                    Ok(ParamValue::Color(rgb))
                } else {
                    Ok(ParamValue::Enum(v))
                }
            }

            fn visit_seq<A: SeqAccess<'de>>(
                self,
                mut seq: A,
            ) -> std::result::Result<Self::Value, A::Error> {
                let mut colors = Vec::with_capacity(seq.size_hint().unwrap_or(0));
                while let Some(color) = seq.next_element::<Rgb>()? {
                    colors.push(color);
                }
                Ok(ParamValue::ColorList(colors))
            }
        }

        deserializer.deserialize_any(ParamValueVisitor)
    }
}

/// Type and constraints of an effect parameter, tagged by `type` on the wire.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ParamKind {
    Color,
    ColorList {
        min_len: usize,
        max_len: usize,
    },
    Number {
        min: f64,
        max: f64,
        step: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        unit: Option<String>,
    },
    Enum {
        options: Vec<String>,
    },
    Bool,
}

/// Self-describing parameter specification advertised by an effect.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParamSpec {
    pub key: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub default: ParamValue,
    #[serde(flatten)]
    pub kind: ParamKind,
}

impl ParamSpec {
    /// Verify that this parameter spec is internally consistent (bounds, step, options, default).
    pub fn check(&self) -> Result<()> {
        if self.key.trim().is_empty() {
            return Err(Error::invalid_params("parameter spec key cannot be empty"));
        }
        if self.label.trim().is_empty() {
            return Err(Error::invalid_params(format!(
                "parameter spec '{}' label cannot be empty",
                self.key
            )));
        }

        match &self.kind {
            ParamKind::Color => {
                if !matches!(self.default, ParamValue::Color(_)) {
                    return Err(Error::invalid_params(format!(
                        "parameter '{}' of type color must have a color default",
                        self.key
                    )));
                }
            }
            ParamKind::ColorList { min_len, max_len } => {
                if min_len > max_len {
                    return Err(Error::invalid_params(format!(
                        "parameter '{}' has invalid color_list length bounds ({min_len}..={max_len})",
                        self.key
                    )));
                }
                match &self.default {
                    ParamValue::ColorList(colors) => {
                        if !(*min_len..=*max_len).contains(&colors.len()) {
                            return Err(Error::invalid_params(format!(
                                "parameter '{}' default has {} colors, outside range {min_len}..={max_len}",
                                self.key,
                                colors.len()
                            )));
                        }
                    }
                    _ => {
                        return Err(Error::invalid_params(format!(
                            "parameter '{}' of type color_list must have a color_list default",
                            self.key
                        )));
                    }
                }
            }
            ParamKind::Number { min, max, step, .. } => {
                if !min.is_finite() || !max.is_finite() || !step.is_finite() {
                    return Err(Error::invalid_params(format!(
                        "parameter '{}' min, max, and step must be finite numbers",
                        self.key
                    )));
                }
                if min > max {
                    return Err(Error::invalid_params(format!(
                        "parameter '{}' has invalid number range ({min}..={max})",
                        self.key
                    )));
                }
                if *step <= 0.0 {
                    return Err(Error::invalid_params(format!(
                        "parameter '{}' step ({step}) must be > 0",
                        self.key
                    )));
                }
                match self.default {
                    ParamValue::Number(v) => {
                        if !v.is_finite() || !(*min..=*max).contains(&v) {
                            return Err(Error::invalid_params(format!(
                                "parameter '{}' default {v} is outside range {min}..={max}",
                                self.key
                            )));
                        }
                    }
                    _ => {
                        return Err(Error::invalid_params(format!(
                            "parameter '{}' of type number must have a number default",
                            self.key
                        )));
                    }
                }
            }
            ParamKind::Enum { options } => {
                if options.is_empty() {
                    return Err(Error::invalid_params(format!(
                        "parameter '{}' of type enum must have at least one option",
                        self.key
                    )));
                }
                match &self.default {
                    ParamValue::Enum(v) => {
                        if !options.iter().any(|opt| opt == v) {
                            return Err(Error::invalid_params(format!(
                                "parameter '{}' default '{v}' is not in enum options",
                                self.key
                            )));
                        }
                    }
                    _ => {
                        return Err(Error::invalid_params(format!(
                            "parameter '{}' of type enum must have an enum string default",
                            self.key
                        )));
                    }
                }
            }
            ParamKind::Bool => {
                if !matches!(self.default, ParamValue::Bool(_)) {
                    return Err(Error::invalid_params(format!(
                        "parameter '{}' of type bool must have a bool default",
                        self.key
                    )));
                }
            }
        }

        Ok(())
    }
}

/// Wire description of an available effect returned by `effects.list`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EffectInfo {
    pub id: String,
    pub name: String,
    pub description: String,
    pub animated: bool,
    #[serde(default)]
    pub params: Vec<ParamSpec>,
}

impl EffectInfo {
    /// Validate that this effect metadata and all of its parameter specs are self-consistent.
    pub fn check(&self) -> Result<()> {
        if self.id.trim().is_empty() {
            return Err(Error::invalid_params("effect id cannot be empty"));
        }
        if self.name.trim().is_empty() {
            return Err(Error::invalid_params(format!(
                "effect '{}' name cannot be empty",
                self.id
            )));
        }
        let mut keys = HashSet::with_capacity(self.params.len());
        for param in &self.params {
            param.check()?;
            if !keys.insert(param.key.as_str()) {
                return Err(Error::invalid_params(format!(
                    "effect '{}' has duplicate parameter key '{}'",
                    self.id, param.key
                )));
            }
        }
        Ok(())
    }
}
