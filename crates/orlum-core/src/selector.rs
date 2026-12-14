// SPDX-License-Identifier: GPL-3.0-or-later
//! Target selector grammar, canonical formatting, and case-insensitive glob matching.

use std::fmt::{self, Write as _};
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::error::{Error, Result};
use crate::id::DeviceId;
use crate::kind::DeviceKind;

/// Case-insensitive anchored glob pattern supporting `*` and `?`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct NameGlob {
    pattern: String,
}

impl NameGlob {
    /// Construct a validated non-empty glob pattern.
    pub fn new(pattern: impl Into<String>) -> Result<Self> {
        let pattern = pattern.into();
        if pattern.is_empty() {
            return Err(Error::invalid_params("name glob pattern cannot be empty"));
        }
        Ok(Self { pattern })
    }

    pub fn pattern(&self) -> &str {
        &self.pattern
    }

    /// Test whether the entire `text` matches this glob pattern (case-insensitive, anchored).
    pub fn matches(&self, text: &str) -> bool {
        let pat: Vec<char> = self.pattern.chars().flat_map(char::to_lowercase).collect();
        let txt: Vec<char> = text.chars().flat_map(char::to_lowercase).collect();

        let (mut pi, mut ti) = (0usize, 0usize);
        let mut star_pi: Option<usize> = None;
        let mut star_ti = 0usize;

        while ti < txt.len() {
            if pi < pat.len() && (pat[pi] == '?' || pat[pi] == txt[ti]) {
                pi += 1;
                ti += 1;
            } else if pi < pat.len() && pat[pi] == '*' {
                star_pi = Some(pi);
                pi += 1;
                star_ti = ti;
            } else if let Some(sp) = star_pi {
                pi = sp + 1;
                star_ti += 1;
                ti = star_ti;
            } else {
                return false;
            }
        }

        while pi < pat.len() && pat[pi] == '*' {
            pi += 1;
        }

        pi == pat.len()
    }
}

impl fmt::Display for NameGlob {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.pattern)
    }
}

impl FromStr for NameGlob {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self> {
        Self::new(s)
    }
}

impl Serialize for NameGlob {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.pattern)
    }
}

impl<'de> Deserialize<'de> for NameGlob {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        Self::new(s).map_err(serde::de::Error::custom)
    }
}

/// Parsed single target selector.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Selector {
    All,
    Kind(DeviceKind),
    Name(NameGlob),
    Device(DeviceId),
    Zone(DeviceId, String),
    /// One light: device, zone name, light name (`led:<device-id>/<zone>/<led-name>`).
    Led(DeviceId, String, String),
}

impl fmt::Display for Selector {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::All => f.write_str("all"),
            Self::Kind(kind) => write!(f, "kind:{kind}"),
            Self::Name(glob) => {
                f.write_str("name:")?;
                format_value(f, glob.pattern())
            }
            Self::Device(id) => write!(f, "{id}"),
            Self::Zone(id, zone) => {
                write!(f, "zone:{id}/")?;
                format_value(f, zone)
            }
            Self::Led(id, zone, led) => {
                write!(f, "led:{id}/")?;
                format_value_quoting(f, zone, zone.contains('/'))?;
                f.write_char('/')?;
                format_value(f, led)
            }
        }
    }
}

impl FromStr for Selector {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self> {
        let mut parsed = parse_selectors(s)?;
        if parsed.len() != 1 {
            return Err(Error::invalid_params(format!(
                "expected a single selector, got {}",
                parsed.len()
            )));
        }
        Ok(parsed.remove(0))
    }
}

impl Serialize for Selector {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for Selector {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        s.parse().map_err(serde::de::Error::custom)
    }
}

/// Format a list of selectors into canonical comma-separated form that round-trips via [`parse_selectors`].
pub fn format_selectors(selectors: &[Selector]) -> String {
    let mut out = String::new();
    for (idx, sel) in selectors.iter().enumerate() {
        if idx > 0 {
            out.push_str(", ");
        }
        let _ = write!(&mut out, "{sel}");
    }
    out
}

/// Parse a comma-separated list of target selectors without consulting any device list.
pub fn parse_selectors(input: &str) -> Result<Vec<Selector>> {
    if input.trim().is_empty() {
        return Err(Error::invalid_params("selector list cannot be empty").with_hint(
            "Use 'all', 'kind:<kind>', 'name:<glob>', 'zone:<device-id>/<zone>', 'led:<device-id>/<zone>/<led>', or a device id.",
        ));
    }

    let raw_elements = split_selector_elements(input)?;
    let mut selectors = Vec::with_capacity(raw_elements.len());

    for (idx, (raw_offset, raw_slice)) in raw_elements.into_iter().enumerate() {
        let elem_index = idx + 1;
        let trimmed_start = raw_slice.trim_start();
        let lead_chars = raw_slice[..raw_slice.len() - trimmed_start.len()]
            .chars()
            .count();
        let offset = raw_offset + lead_chars;
        let elem = trimmed_start.trim_end();

        if elem.is_empty() {
            return Err(Error::invalid_params(format!(
                "selector element {elem_index} at offset {offset} is empty"
            )));
        }

        selectors.push(parse_single_element(elem, elem_index, offset)?);
    }

    Ok(selectors)
}

fn split_selector_elements(input: &str) -> Result<Vec<(usize, &str)>> {
    let mut elements = Vec::new();
    let mut in_quotes = false;
    let mut escaped = false;
    let mut quote_start_char = 0usize;
    let mut elem_start_byte = 0usize;
    let mut elem_start_char = 0usize;

    for (char_pos, (byte_idx, ch)) in input.char_indices().enumerate() {
        if in_quotes {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_quotes = false;
            }
        } else if ch == '"' {
            in_quotes = true;
            quote_start_char = char_pos;
        } else if ch == ',' {
            elements.push((elem_start_char, &input[elem_start_byte..byte_idx]));
            elem_start_byte = byte_idx + 1;
            elem_start_char = char_pos + 1;
        }
    }

    if in_quotes {
        let elem_index = elements.len() + 1;
        return Err(Error::invalid_params(format!(
            "selector element {elem_index} at offset {quote_start_char} has an unterminated quote"
        )));
    }

    elements.push((elem_start_char, &input[elem_start_byte..]));
    Ok(elements)
}

fn parse_single_element(elem: &str, elem_index: usize, offset: usize) -> Result<Selector> {
    if elem == "all" {
        return Ok(Selector::All);
    }

    if let Some(rest) = elem.strip_prefix("kind:") {
        let kind_str = rest.trim();
        let kind = kind_str.parse::<DeviceKind>().map_err(|err| {
            let mut mapped = Error::invalid_params(format!(
                "selector element {elem_index} at offset {offset}: {}",
                err.message()
            ));
            if let Some(hint) = err.hint() {
                mapped = mapped.with_hint(hint);
            }
            mapped
        })?;
        return Ok(Selector::Kind(kind));
    }

    if let Some(rest) = elem.strip_prefix("name:") {
        let value = parse_value(rest, elem_index, offset + 5)?;
        if value.is_empty() {
            return Err(Error::invalid_params(format!(
                "selector element {elem_index} at offset {offset}: name selector value cannot be empty"
            )));
        }
        return Ok(Selector::Name(NameGlob::new(value)?));
    }

    if let Some(rest) = elem.strip_prefix("zone:") {
        let Some((device_str, zone_raw)) = rest.split_once('/') else {
            return Err(Error::invalid_params(format!(
                "selector element {elem_index} at offset {offset}: zone selector '{elem}' must include '/<zone-name>'"
            )));
        };
        let device_id = device_str.parse::<DeviceId>().map_err(|err| {
            Error::invalid_params(format!(
                "selector element {elem_index} at offset {offset}: {}",
                err.message()
            ))
        })?;
        let zone_offset = offset + 5 + device_str.chars().count() + 1;
        let zone_name = parse_value(zone_raw, elem_index, zone_offset)?;
        if zone_name.is_empty() {
            return Err(Error::invalid_params(format!(
                "selector element {elem_index} at offset {offset}: zone name cannot be empty in '{elem}'"
            )));
        }
        return Ok(Selector::Zone(device_id, zone_name));
    }

    if let Some(rest) = elem.strip_prefix("led:") {
        return parse_led(rest, elem, elem_index, offset);
    }

    if let Ok(device_id) = elem.parse::<DeviceId>() {
        return Ok(Selector::Device(device_id));
    }

    let lower = elem.to_ascii_lowercase();
    if lower.parse::<DeviceKind>().is_ok() {
        return Err(Error::invalid_params(format!(
            "selector element {elem_index} at offset {offset}: unrecognized selector '{elem}'"
        ))
        .with_hint(format!("Did you mean 'kind:{lower}'?")));
    }

    Err(Error::invalid_params(format!(
        "selector element {elem_index} at offset {offset}: unrecognized selector '{elem}'"
    ))
    .with_hint(
        "Expected 'all', 'kind:<kind>', 'name:<glob>', 'zone:<device-id>/<zone>', 'led:<device-id>/<zone>/<led>', or a device id '<bus>:<vid4>:<pid4>:<discriminator>'.",
    ))
}

/// `led:<device-id>/<zone>/<led-name>`; `rest` is the text after `led:`.
fn parse_led(rest: &str, elem: &str, elem_index: usize, offset: usize) -> Result<Selector> {
    let shape_err = || {
        Error::invalid_params(format!(
            "selector element {elem_index} at offset {offset}: light selector '{elem}' must be 'led:<device-id>/<zone>/<led-name>'"
        ))
        .with_hint("Quote a zone or light name that contains '/', ',' or quotes, e.g. led:<id>/Keys/\"Numpad /\".")
    };
    let Some((device_str, after_device)) = rest.split_once('/') else {
        return Err(shape_err());
    };
    let device_id = device_str.parse::<DeviceId>().map_err(|err| {
        Error::invalid_params(format!(
            "selector element {elem_index} at offset {offset}: {}",
            err.message()
        ))
    })?;
    let zone_offset = offset + 4 + device_str.chars().count() + 1;
    // The zone runs to the next '/' outside quotes.
    let split = if after_device.starts_with('"') {
        let mut escaped = false;
        let mut close = None;
        for (i, ch) in after_device.char_indices().skip(1) {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                close = Some(i);
                break;
            }
        }
        close.and_then(|c| after_device[c + 1..].starts_with('/').then_some(c + 1))
    } else {
        after_device.find('/')
    };
    let Some(slash) = split else {
        return Err(shape_err());
    };
    let zone = parse_value(&after_device[..slash], elem_index, zone_offset)?;
    let led_raw = &after_device[slash + 1..];
    let led_offset = zone_offset + after_device[..slash].chars().count() + 1;
    let led = parse_value(led_raw, elem_index, led_offset)?;
    if zone.is_empty() || led.is_empty() {
        return Err(Error::invalid_params(format!(
            "selector element {elem_index} at offset {offset}: zone and light names cannot be empty in '{elem}'"
        )));
    }
    Ok(Selector::Led(device_id, zone, led))
}

fn parse_value(raw: &str, elem_index: usize, offset: usize) -> Result<String> {
    if let Some(after_open) = raw.strip_prefix('"') {
        let mut out = String::new();
        let mut chars = after_open.chars();
        let mut closed = false;
        let mut char_pos = offset + 1;

        while let Some(ch) = chars.next() {
            if ch == '\\' {
                char_pos += 1;
                match chars.next() {
                    Some('"') => out.push('"'),
                    Some('\\') => out.push('\\'),
                    Some(other) => {
                        return Err(Error::invalid_params(format!(
                            "selector element {elem_index} at offset {char_pos}: unsupported escape '\\{other}'"
                        ))
                        .with_hint("Only '\\\"' and '\\\\' escapes are allowed inside quoted selector values."));
                    }
                    None => {
                        return Err(Error::invalid_params(format!(
                            "selector element {elem_index} at offset {offset}: unterminated quote"
                        )));
                    }
                }
            } else if ch == '"' {
                closed = true;
                break;
            } else {
                out.push(ch);
            }
            char_pos += 1;
        }

        if !closed {
            return Err(Error::invalid_params(format!(
                "selector element {elem_index} at offset {offset}: unterminated quote"
            )));
        }
        if chars.next().is_some() {
            return Err(Error::invalid_params(format!(
                "selector element {elem_index} at offset {char_pos}: unexpected trailing characters after closing quote"
            )));
        }
        Ok(out)
    } else {
        if raw.contains('"') {
            return Err(Error::invalid_params(format!(
                "selector element {elem_index} at offset {offset}: unexpected quote in unquoted selector value"
            ))
            .with_hint("Wrap values containing quotes, commas, or backslashes in double quotes."));
        }
        Ok(raw.trim().to_owned())
    }
}

fn needs_quoting(s: &str) -> bool {
    s.is_empty()
        || s.starts_with(char::is_whitespace)
        || s.ends_with(char::is_whitespace)
        || s.contains([',', '"', '\\'])
}

fn format_value(f: &mut fmt::Formatter<'_>, s: &str) -> fmt::Result {
    format_value_quoting(f, s, false)
}

fn format_value_quoting(f: &mut fmt::Formatter<'_>, s: &str, force: bool) -> fmt::Result {
    if force || needs_quoting(s) {
        f.write_char('"')?;
        for ch in s.chars() {
            match ch {
                '"' => f.write_str("\\\"")?,
                '\\' => f.write_str("\\\\")?,
                c => f.write_char(c)?,
            }
        }
        f.write_char('"')
    } else {
        f.write_str(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "virtual:0000:0001:kbd0";

    fn led(zone: &str, name: &str) -> Selector {
        Selector::Led(ID.parse().unwrap(), zone.to_owned(), name.to_owned())
    }

    #[test]
    fn led_plain_and_quoted() {
        let got = parse_selectors(&format!(
            "led:{ID}/Keys/W, led:{ID}/Keys/\"Numpad /\", led:{ID}/Keys/\",\""
        ))
        .unwrap();
        assert_eq!(
            got,
            vec![led("Keys", "W"), led("Keys", "Numpad /"), led("Keys", ",")]
        );
    }

    #[test]
    fn led_quoted_zone_with_slash() {
        let got: Selector = format!("led:{ID}/\"Front/Back\"/Logo").parse().unwrap();
        assert_eq!(got, led("Front/Back", "Logo"));
    }

    #[test]
    fn led_round_trips() {
        for sel in [
            led("Keys", "W"),
            led("Keys", "Numpad /"),
            led("Keys", ","),
            led("Keys", "\\"),
            led("A/B", "x"),
        ] {
            let text = sel.to_string();
            assert_eq!(text.parse::<Selector>().unwrap(), sel, "{text}");
        }
    }

    #[test]
    fn led_malformed() {
        for bad in [
            format!("led:{ID}"),
            format!("led:{ID}/Keys"),
            format!("led:{ID}/Keys/"),
            format!("led:{ID}//W"),
            "led:not-an-id/Keys/W".to_owned(),
        ] {
            assert!(parse_selectors(&bad).is_err(), "{bad}");
        }
    }
}
