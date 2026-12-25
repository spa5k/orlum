// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Pack validation: turns a parsed [`PackFile`] into a checked [`Pack`] or reports the first
//! problem with its field (design D3, spec "Packs are validated before use").

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::time::Duration;

use orlum_core::{
    ChannelOrder, ModeParams, ModeSettings, ParamValue, PropertyGroup, PropertyOption,
    PropertyPersistence, PropertySpec, PropertyUnit, Rgb, parse_color,
};

use super::expr::{Checksum, Expr, Token};
use super::render::{CHUNK_VARS, ENTRY_VARS, Layout, MODE_VARS, VALUE_VAR, color_var, plan};
use super::schema::{
    ChecksumAlgo, ExampleValue, ExampleWhat, InterfaceDef, Limit, PackFile, PacketDef, PersistKind,
    PropKind, PropReplyDef, ScopeKind, TokenDef, ZoneDef,
};
use super::{
    Decode, Direct, Drain, Entry, Example, ExampleKind, Expected, Mode, Pack, PackDevice,
    PackProblem, PropReply, PropertyRead, PropertyWrite, Template, ValueDecode, ZoneShapeSpec,
    ZoneSpec,
};

/// Largest zone, in LEDs.
pub(super) const MAX_ZONE_LEDS: usize = 2048;
/// Largest report, in bytes.
pub(super) const MAX_REPORT_LEN: usize = 4096;
/// Largest `delay_ms`.
pub(super) const MAX_DELAY_MS: u64 = 100;
/// Largest reply timeout.
pub(super) const MAX_TIMEOUT_MS: u64 = 1000;
/// Largest `wait_ms` between two reads of a property reply.
pub(super) const MAX_WAIT_MS: u64 = 50;
/// Largest `skip`.
pub(super) const MAX_SKIP: usize = 16;
/// Largest wire id in a zone's `wire` table.
pub(super) const MAX_WIRE_ID: usize = 4095;

type Problem = (String, String);

fn bad<T>(field: impl Into<String>, message: impl Into<String>) -> Result<T, Problem> {
    Err((field.into(), message.into()))
}

/// Parse `text` and validate it. `label` names the file in the problem.
pub(super) fn parse(label: &str, text: &str, user: bool) -> Result<Pack, PackProblem> {
    let file: PackFile = toml::from_str(text).map_err(|e| PackProblem {
        file: label.to_owned(),
        field: None,
        message: toml_message(&e.to_string()),
    })?;
    compile(file, label, user).map_err(|(field, message)| PackProblem {
        file: label.to_owned(),
        field: Some(field),
        message,
    })
}

/// A one-line version of a TOML error: the position line and the message.
fn toml_message(full: &str) -> String {
    let lines: Vec<&str> = full
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    let head = lines.first().copied().unwrap_or("invalid TOML");
    let tail = lines
        .iter()
        .rev()
        .find(|l| !l.starts_with('|') && !l.contains(" | ") && **l != head)
        .copied();
    match tail {
        Some(t) => format!("{head}: {t}"),
        None => head.to_owned(),
    }
}

fn is_ident(s: &str) -> bool {
    s.starts_with(|c: char| c.is_ascii_lowercase())
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

fn check_params(field: &str, params: &BTreeMap<String, i64>) -> Result<(), Problem> {
    for (name, value) in params {
        if !is_ident(name) {
            return bad(
                format!("{field}.{name}"),
                "parameter names use lowercase letters, digits and '_' and start with a letter",
            );
        }
        if CHUNK_VARS.contains(&name.as_str())
            || MODE_VARS.contains(&name.as_str())
            || ENTRY_VARS.contains(&name.as_str())
        {
            return bad(
                format!("{field}.{name}"),
                format!("'{name}' is a built-in variable and cannot be a parameter"),
            );
        }
        if !(0..=65535).contains(value) {
            return bad(
                format!("{field}.{name}"),
                format!("{value} is outside 0..=65535"),
            );
        }
    }
    Ok(())
}

fn merged(base: &BTreeMap<String, i64>, over: &BTreeMap<String, i64>) -> BTreeMap<String, i64> {
    let mut m = base.clone();
    m.extend(over.iter().map(|(k, v)| (k.clone(), *v)));
    m
}

/// The reports an interface filter asks for have a possible length.
fn check_filter(device: &str, filter: &InterfaceDef) -> Result<(), Problem> {
    for (key, report) in [
        ("output_report", filter.output_report),
        ("feature_report", filter.feature_report),
    ] {
        if let Some(len) = report.and_then(|r| r.len)
            && !(2..=MAX_REPORT_LEN).contains(&len)
        {
            return bad(
                format!("{device}.interface.{key}.len"),
                format!("{len} is outside 2..={MAX_REPORT_LEN} (the id byte counts)"),
            );
        }
    }
    Ok(())
}

fn non_empty(field: &str, value: &str) -> Result<(), Problem> {
    if value.trim().is_empty() {
        return bad(field, "must not be empty");
    }
    Ok(())
}

fn compile_zone(
    field: &str,
    z: &ZoneDef,
    device_params: &BTreeMap<String, i64>,
) -> Result<ZoneSpec, Problem> {
    non_empty(&format!("{field}.name"), &z.name)?;
    check_params(&format!("{field}.params"), &z.params)?;
    let size_ok = |n: usize| (1..=MAX_ZONE_LEDS).contains(&n);
    let shape = match (z.leds, z.rows, z.cols) {
        (Some(leds), None, None) => {
            if !size_ok(leds) {
                return bad(
                    format!("{field}.leds"),
                    format!("{leds} is outside 1..={MAX_ZONE_LEDS}"),
                );
            }
            let resizable = match z.resizable {
                None => None,
                Some([min, max]) => {
                    if !(1 <= min && min <= leds && leds <= max && max <= MAX_ZONE_LEDS) {
                        return bad(
                            format!("{field}.resizable"),
                            format!(
                                "[{min}, {max}] must satisfy 1 <= min <= leds ({leds}) <= max <= {MAX_ZONE_LEDS}"
                            ),
                        );
                    }
                    Some((min, max))
                }
            };
            ZoneShapeSpec::Linear { leds, resizable }
        }
        (None, Some(rows), Some(cols)) => {
            if z.resizable.is_some() {
                return bad(
                    format!("{field}.resizable"),
                    "only linear zones are resizable",
                );
            }
            let n = rows.saturating_mul(cols);
            if rows == 0 || cols == 0 || !size_ok(n) {
                return bad(
                    format!("{field}.rows"),
                    format!("{rows} x {cols} = {n} LEDs is outside 1..={MAX_ZONE_LEDS}"),
                );
            }
            ZoneShapeSpec::Matrix { rows, cols }
        }
        _ => {
            return bad(field, "a zone has either `leds` or both `rows` and `cols`");
        }
    };
    let wire = match &z.wire {
        None => None,
        Some(list) => {
            let f = format!("{field}.wire");
            if z.resizable.is_some() {
                return bad(&f, "a resizable zone cannot have a wire table");
            }
            let ids = wire_table(&f, list)?;
            let leds = match shape {
                ZoneShapeSpec::Linear { leds, .. } => leds,
                ZoneShapeSpec::Matrix { rows, cols } => rows * cols,
            };
            if ids.len() != leds {
                return bad(
                    &f,
                    format!("lists {} wire ids for a zone of {leds} LEDs", ids.len()),
                );
            }
            Some(ids)
        }
    };
    if let Some(names) = &z.led_names {
        let f = format!("{field}.led_names");
        let ZoneShapeSpec::Matrix { rows, cols } = shape else {
            return bad(&f, "only a matrix zone (`rows` and `cols`) has LED names");
        };
        if names.len() != rows * cols {
            return bad(
                &f,
                format!("lists {} names for {} LEDs", names.len(), rows * cols),
            );
        }
        for (i, name) in names.iter().enumerate() {
            non_empty(&format!("{f}[{i}]"), name)?;
        }
    }
    Ok(ZoneSpec {
        name: z.name.clone(),
        shape,
        params: merged(device_params, &z.params),
        wire,
        led_names: z.led_names.clone(),
    })
}

/// Expand a `wire` table: integers and `"a..=b"` ranges (ascending), each id at most
/// [`MAX_WIRE_ID`] and used once.
fn wire_table(field: &str, list: &[TokenDef]) -> Result<Vec<usize>, Problem> {
    let mut ids = Vec::new();
    for (i, item) in list.iter().enumerate() {
        let f = format!("{field}[{i}]");
        let id = |v: i64| -> Result<usize, Problem> {
            usize::try_from(v)
                .ok()
                .filter(|v| *v <= MAX_WIRE_ID)
                .ok_or_else(|| {
                    (
                        f.clone(),
                        format!("wire id {v} is outside 0..={MAX_WIRE_ID}"),
                    )
                })
        };
        match item {
            TokenDef::Int(v) => ids.push(id(*v)?),
            TokenDef::Text(t) => {
                let range = t
                    .split_once("..=")
                    .and_then(|(a, b)| Some((parse_int(a)?, parse_int(b)?)));
                let Some((a, b)) = range else {
                    return bad(&f, format!("'{t}' is not an integer or an \"a..=b\" range"));
                };
                let (a, b) = (id(a)?, id(b)?);
                if a > b {
                    return bad(&f, format!("'{t}': the range runs backwards"));
                }
                ids.extend(a..=b);
            }
        }
    }
    let mut seen = BTreeSet::new();
    if let Some(dup) = ids.iter().find(|id| !seen.insert(**id)) {
        return bad(field, format!("wire id {dup} is used twice"));
    }
    Ok(ids)
}

/// Compile a template's static parts. `allow_colors`: colour tokens are allowed (only in
/// `direct.packet`).
fn compile_template(field: &str, p: &PacketDef, allow_colors: bool) -> Result<Template, Problem> {
    if !(1..=MAX_REPORT_LEN).contains(&p.len) {
        return bad(
            format!("{field}.len"),
            format!("{} is outside 1..={MAX_REPORT_LEN}", p.len),
        );
    }
    let mut tokens = Vec::with_capacity(p.data.len());
    for (i, t) in p.data.iter().enumerate() {
        let token = Token::parse(t).or_else(|e| bad(format!("{field}.data[{i}]"), e.message()))?;
        if token.is_color() && !allow_colors {
            return bad(
                format!("{field}.data[{i}]"),
                "colour tokens are only allowed in direct.packet",
            );
        }
        tokens.push(token);
    }
    let checksum = match &p.checksum {
        None => None,
        Some(c) => {
            let f = format!("{field}.checksum");
            let width = c.algo.width();
            if c.from > c.to || c.to >= p.len {
                return bad(
                    &f,
                    format!(
                        "range {}..={} must lie inside the {}-byte packet",
                        c.from, c.to, p.len
                    ),
                );
            }
            if c.at + width > p.len {
                return bad(
                    format!("{f}.at"),
                    format!(
                        "{} byte(s) at {} do not fit the {}-byte packet",
                        width, c.at, p.len
                    ),
                );
            }
            if c.at + width > c.from && c.at <= c.to {
                return bad(
                    format!("{f}.at"),
                    "the checksum must not lie inside its own range",
                );
            }
            let byte = |name: &str, v: Option<i64>, required: bool| -> Result<u8, Problem> {
                match v {
                    None if required => {
                        bad(format!("{f}.{name}"), "is required for this algorithm")
                    }
                    None => Ok(0),
                    Some(v) => u8::try_from(v)
                        .or_else(|_| bad(format!("{f}.{name}"), format!("{v} is outside 0..=255"))),
                }
            };
            let value = match c.algo {
                ChecksumAlgo::ConstMinusSum8 => byte("value", c.value, true)?,
                ChecksumAlgo::Crc8 => byte("poly", c.poly, true)?,
                _ => 0,
            };
            let init = byte("init", c.init, false)?;
            Some(Checksum {
                algo: c.algo,
                from: c.from,
                to: c.to,
                at: c.at,
                value,
                init,
            })
        }
    };
    let drain = match &p.reply {
        None => None,
        Some(r) => {
            if !(1..=MAX_REPORT_LEN).contains(&r.len) {
                return bad(
                    format!("{field}.reply.len"),
                    format!("{} is outside 1..={MAX_REPORT_LEN}", r.len),
                );
            }
            if r.timeout_ms > MAX_TIMEOUT_MS {
                return bad(
                    format!("{field}.reply.timeout_ms"),
                    format!("at most {MAX_TIMEOUT_MS}"),
                );
            }
            Some(Drain {
                read: r.read,
                len: r.len,
                timeout: Duration::from_millis(r.timeout_ms),
                report_id: r.report_id,
            })
        }
    };
    if let Some(d) = p.delay_ms
        && d > MAX_DELAY_MS
    {
        return bad(
            format!("{field}.delay_ms"),
            format!("at most {MAX_DELAY_MS}"),
        );
    }
    let when = match &p.when {
        None => None,
        Some(w) => Some(Expr::parse(w).or_else(|e| bad(format!("{field}.when"), e.message()))?),
    };
    let t = Template {
        write: p.write,
        len: p.len,
        pad: p.pad,
        tokens,
        checksum,
        drain,
        delay: p.delay_ms.map(Duration::from_millis),
        when,
    };
    // Templates without colour tokens have a fixed width; check it now.
    check_fit(field, &t, 0, 0)?;
    Ok(t)
}

/// Every token fits the packet when a chunk has at most `max_chunk` LEDs and an entry is
/// `entry_width` bytes.
fn check_fit(
    field: &str,
    t: &Template,
    max_chunk: usize,
    entry_width: usize,
) -> Result<(), Problem> {
    let mut pos = 0;
    for (i, token) in t.tokens.iter().enumerate() {
        if let Some(n) = token.capacity()
            && max_chunk > n
        {
            return bad(
                format!("{field}.data[{i}]"),
                format!("a chunk can hold {max_chunk} LEDs but the token holds only {n}"),
            );
        }
        pos += token.width_in(max_chunk, entry_width);
        if pos > t.len {
            return bad(
                format!("{field}.data[{i}]"),
                format!(
                    "the data needs at least {pos} bytes but the packet is {} bytes long",
                    t.len
                ),
            );
        }
    }
    Ok(())
}

fn check_vars(field: &str, t: &Template, known: &dyn Fn(&str) -> bool) -> Result<(), Problem> {
    for (i, token) in t.tokens.iter().enumerate() {
        for v in token.vars() {
            if !known(v) {
                return bad(
                    format!("{field}.data[{i}]"),
                    format!("unknown variable '{v}'"),
                );
            }
        }
    }
    if let Some(w) = &t.when {
        for v in w.vars() {
            if !known(v) {
                return bad(format!("{field}.when"), format!("unknown variable '{v}'"));
            }
        }
    }
    Ok(())
}

fn compile_list(
    field: &str,
    list: &[PacketDef],
    allow_colors: bool,
) -> Result<Vec<Template>, Problem> {
    list.iter()
        .enumerate()
        .map(|(i, p)| compile_template(&format!("{field}[{i}]"), p, allow_colors))
        .collect()
}

/// Check variables and widths of `list` in one context (`ctx` is appended to the field).
fn check_list(
    field: &str,
    ctx: &str,
    list: &[Template],
    known: &dyn Fn(&str) -> bool,
    max_chunk: usize,
) -> Result<(), Problem> {
    check_list_entries(field, ctx, list, known, max_chunk, 0)
}

/// [`check_list`] for direct packets whose `entries` tokens are `entry_width` bytes each.
fn check_list_entries(
    field: &str,
    ctx: &str,
    list: &[Template],
    known: &dyn Fn(&str) -> bool,
    max_chunk: usize,
    entry_width: usize,
) -> Result<(), Problem> {
    for (i, t) in list.iter().enumerate() {
        let f = format!("{field}[{i}]");
        check_vars(&f, t, known)
            .and_then(|()| check_fit(&f, t, max_chunk, entry_width))
            .map_err(|(f, m)| (format!("{f} ({ctx})"), m))?;
    }
    Ok(())
}

fn group_from_id(id: &str) -> Option<PropertyGroup> {
    let prefix = id.split('.').next().unwrap_or_default();
    [
        PropertyGroup::Battery,
        PropertyGroup::Connection,
        PropertyGroup::Pointer,
        PropertyGroup::Buttons,
        PropertyGroup::Audio,
        PropertyGroup::Microphone,
        PropertyGroup::Power,
        PropertyGroup::Fans,
        PropertyGroup::Sensors,
        PropertyGroup::Keys,
        PropertyGroup::Lighting,
    ]
    .into_iter()
    .find(|g| g.as_str() == prefix)
    .or(match prefix {
        "mic" => Some(PropertyGroup::Microphone),
        "fan" => Some(PropertyGroup::Fans),
        "temp" | "load" => Some(PropertyGroup::Sensors),
        _ => None,
    })
}

fn parse_int(s: &str) -> Option<i64> {
    let s = s.trim();
    match s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        Some(h) => i64::from_str_radix(h, 16).ok(),
        None => s.parse().ok(),
    }
}

fn compile_reply(rf: &str, r: &PropReplyDef) -> Result<PropReply, Problem> {
    if !(1..=MAX_REPORT_LEN).contains(&r.len) {
        return bad(
            format!("{rf}.len"),
            format!("{} is outside 1..={MAX_REPORT_LEN}", r.len),
        );
    }
    if r.timeout_ms > MAX_TIMEOUT_MS {
        return bad(
            format!("{rf}.timeout_ms"),
            format!("at most {MAX_TIMEOUT_MS}"),
        );
    }
    if r.skip > MAX_SKIP {
        return bad(format!("{rf}.skip"), format!("at most {MAX_SKIP}"));
    }
    let mut matches = Vec::new();
    for (i, [offset, value]) in r.matches.iter().enumerate() {
        let (Ok(offset), Ok(value)) = (usize::try_from(*offset), u8::try_from(*value)) else {
            return bad(format!("{rf}.match[{i}]"), "expects [offset, byte 0..=255]");
        };
        if offset >= r.len {
            return bad(
                format!("{rf}.match[{i}]"),
                format!("offset {offset} is outside the {}-byte reply", r.len),
            );
        }
        matches.push((offset, value));
    }
    Ok(PropReply {
        read: r.read,
        len: r.len,
        timeout: Duration::from_millis(r.timeout_ms),
        matches,
        skip: r.skip,
        wait_ms: r.wait_ms.clone(),
        report_id: r.report_id,
    })
}

/// `write` of a property: how it is sent and where the value lives.
fn compile_write(
    field: &str,
    p: &super::schema::PropertyDef,
    user: bool,
) -> Result<Option<(PropertyWrite, PropertyPersistence)>, Problem> {
    let Some(w) = &p.write else {
        return Ok(None);
    };
    let wf = format!("{field}.write");
    if user {
        return bad(
            &wf,
            "packs from a file cannot change settings on a device, only read them",
        );
    }
    if w.packets.is_empty() {
        return bad(format!("{wf}.packets"), "list at least one packet");
    }
    if p.value.mask.is_some() || p.value.shift != 0 {
        return bad(&wf, "a value with `mask` or `shift` cannot be written");
    }
    let reply = match &w.reply {
        None => None,
        Some(r) => Some(compile_reply(&format!("{wf}.reply"), r)?),
    };
    let persistence = match w.persistence {
        PersistKind::Device => PropertyPersistence::Device,
        PersistKind::Daemon => PropertyPersistence::Daemon,
    };
    let packets = compile_list(&format!("{wf}.packets"), &w.packets, false)?;
    Ok(Some((PropertyWrite { packets, reply }, persistence)))
}

fn compile_property(
    field: &str,
    p: &super::schema::PropertyDef,
    user: bool,
) -> Result<PropertyRead, Problem> {
    let request = match &p.request {
        None => None,
        Some(r) => Some(compile_template(&format!("{field}.request"), r, false)?),
    };
    let when = match &p.when {
        None => None,
        Some(w) => Some(Expr::parse(w).or_else(|e| bad(format!("{field}.when"), e.message()))?),
    };
    let r = &p.reply;
    let reply = compile_reply(&format!("{field}.reply"), r)?;
    let v = &p.value;
    let vf = format!("{field}.value");
    if v.len != 1 && v.len != 2 {
        return bad(format!("{vf}.len"), "must be 1 or 2");
    }
    if v.offset + v.len > r.len {
        return bad(
            format!("{vf}.offset"),
            format!(
                "{} byte(s) at {} do not fit the {}-byte reply",
                v.len, v.offset, r.len
            ),
        );
    }
    let mask = match v.mask {
        None => None,
        Some(m) => Some(
            u64::try_from(m)
                .ok()
                .filter(|m| *m <= 0xffff)
                .ok_or_else(|| (format!("{vf}.mask"), "must be 0..=65535".to_owned()))?,
        ),
    };
    if v.shift > 15 {
        return bad(format!("{vf}.shift"), "at most 15");
    }
    if !v.mul.is_finite() || !v.add.is_finite() || v.mul == 0.0 {
        return bad(
            format!("{vf}.mul"),
            "mul must be a non-zero finite number, add finite",
        );
    }
    let raw_max = (mask.unwrap_or(if v.len == 1 { 0xff } else { 0xffff }) >> v.shift) as f64;
    let (a, b) = (v.add, raw_max * v.mul + v.add);
    // Limits named after a parameter are filled in per device (`PropertyRead::resolve`).
    let fixed = |l: &Option<Limit>| match l {
        Some(Limit::Number(v)) => Some(*v),
        _ => None,
    };
    let min = fixed(&v.min).unwrap_or_else(|| a.min(b));
    let max = fixed(&v.max).unwrap_or_else(|| a.max(b));
    if !(min.is_finite() && max.is_finite() && min <= max) {
        return bad(&vf, "min must not be above max");
    }
    let value = ValueDecode {
        offset: v.offset,
        len: v.len,
        big_endian: v.endian == super::schema::Endian::Be,
        mask,
        shift: v.shift,
        mul: v.mul,
        add: v.add,
        min: v.min.clone(),
        max: v.max.clone(),
    };
    let group = match p.group {
        Some(PropertyGroup::Unknown) => return bad(format!("{field}.group"), "unknown group"),
        Some(g) => g,
        None => group_from_id(&p.id).ok_or_else(|| {
            (
                format!("{field}.group"),
                format!("cannot tell the group of '{}'; set `group`", p.id),
            )
        })?,
    };
    let label = p.label.clone().unwrap_or_else(|| p.id.clone());
    let (spec, decode) = match p.kind {
        PropKind::Number => (
            PropertySpec::number(&p.id, group, &label, min, max),
            Decode::Number,
        ),
        PropKind::Bool => (
            PropertySpec::boolean(&p.id, group, &label),
            Decode::Bool(p.true_values.clone()),
        ),
        PropKind::Enum => {
            if p.map.is_empty() {
                return bad(format!("{field}.map"), "an enum property needs a map");
            }
            let mut map = BTreeMap::new();
            let mut options: Vec<PropertyOption> = Vec::new();
            for (k, value) in &p.map {
                let key = parse_int(k)
                    .ok_or_else(|| (format!("{field}.map.{k}"), "keys are integers".to_owned()))?;
                if value.trim().is_empty() {
                    return bad(format!("{field}.map.{k}"), "must not be empty");
                }
                map.insert(key, value.clone());
                if !options.iter().any(|o| o.value == *value) {
                    let label = p.labels.get(value).unwrap_or(value);
                    options.push(PropertyOption::new(value.clone(), label.clone()));
                }
            }
            (
                PropertySpec::enumeration(&p.id, group, &label, options),
                Decode::Enum(map),
            )
        }
    };
    let spec = match p.unit {
        Some(PropertyUnit::Unknown) => return bad(format!("{field}.unit"), "unknown unit"),
        Some(u) => spec.with_unit(u),
        None => spec,
    };
    let (write, spec) = match compile_write(field, p, user)? {
        Some((w, persistence)) => (Some(w), spec.writable(persistence)),
        None => (None, spec.volatile()),
    };
    spec.check()
        .or_else(|e| bad(format!("{field}.id"), e.message().to_owned()))?;
    Ok(PropertyRead {
        spec,
        when,
        step: p.step.clone(),
        write,
        request,
        reply,
        value,
        decode,
    })
}

fn parse_hex(field: &str, s: &str) -> Result<Expected, Problem> {
    let trimmed = s.trim();
    let (body, rest_is_padding) = match trimmed.strip_suffix("..") {
        Some(b) => (b, true),
        None => (trimmed, false),
    };
    let digits: String = body.chars().filter(|c| !c.is_whitespace()).collect();
    if !digits.len().is_multiple_of(2) {
        return bad(field, "odd number of hex digits");
    }
    let mut bytes = Vec::with_capacity(digits.len() / 2);
    for i in (0..digits.len()).step_by(2) {
        let b = u8::from_str_radix(&digits[i..i + 2], 16)
            .or_else(|_| bad(field, format!("'{}' is not a hex byte", &digits[i..i + 2])))?;
        bytes.push(b);
    }
    Ok(Expected {
        bytes,
        rest_is_padding,
    })
}

fn compile(f: PackFile, label: &str, user: bool) -> Result<Pack, Problem> {
    if f.schema != 1 {
        return bad(
            "schema",
            format!("schema {} is not supported (expected 1)", f.schema),
        );
    }
    if !is_ident(&f.id) || f.id.len() > 40 {
        return bad(
            "id",
            format!(
                "'{}' must match [a-z][a-z0-9_]* and be at most 40 characters",
                f.id
            ),
        );
    }
    non_empty("name", &f.name)?;
    non_empty("vendor", &f.vendor)?;
    non_empty("notes", &f.notes)?;
    if !(10..=10_000).contains(&f.min_frame_interval_ms) {
        return bad("min_frame_interval_ms", "must be 10..=10000");
    }
    if let Some(k) = f.keepalive_ms
        && !(f.min_frame_interval_ms..=60_000).contains(&k)
    {
        return bad(
            "keepalive_ms",
            format!(
                "must be between min_frame_interval_ms ({}) and 60000",
                f.min_frame_interval_ms
            ),
        );
    }
    check_params("params", &f.params)?;

    // Devices and zones.
    if f.devices.is_empty() {
        return bad("device", "a pack lists at least one [[device]]");
    }
    let mut devices = Vec::with_capacity(f.devices.len());
    let mut seen: HashSet<(u16, u16, InterfaceDef)> = HashSet::new();
    for (i, d) in f.devices.iter().enumerate() {
        let field = format!("device[{i}]");
        non_empty(&format!("{field}.name"), &d.name)?;
        check_params(&format!("{field}.params"), &d.params)?;
        if orlum_core::is_known_bootloader(d.vid, d.pid) {
            return bad(
                &field,
                format!(
                    "{:04x}:{:04x} is a bootloader waiting for firmware, not a device to light",
                    d.vid, d.pid
                ),
            );
        }
        let interface = d.interface.unwrap_or(f.interface);
        check_filter(&field, &interface)?;
        if !seen.insert((d.vid, d.pid, interface)) {
            return bad(
                &field,
                format!(
                    "{:04x}:{:04x} with the same interface filter is listed twice",
                    d.vid, d.pid
                ),
            );
        }
        let params = merged(&f.params, &d.params);
        let (zone_defs, zone_field) = match &d.zones {
            Some(z) => (z.as_slice(), format!("{field}.zones")),
            None => (f.zones.as_slice(), "zone".to_owned()),
        };
        // A property-only pack (battery and similar) describes a device without lights.
        let lights = f.direct.is_some() || !f.modes.is_empty();
        // `zones = []` says so in a pack where other devices have lights.
        let settings_only = d.zones.as_ref().is_some_and(Vec::is_empty) && !f.properties.is_empty();
        if zone_defs.is_empty() && lights && !settings_only {
            return bad(
                format!("{field}.zones"),
                "the device has no zones (add `zones` or pack-level [[zone]] tables)",
            );
        }
        let mut zones = Vec::with_capacity(zone_defs.len());
        let mut names = BTreeSet::new();
        for (j, z) in zone_defs.iter().enumerate() {
            let zf = format!("{zone_field}[{j}]");
            let zone = compile_zone(&zf, z, &params)?;
            if !names.insert(zone.name.clone()) {
                return bad(&zf, format!("zone name '{}' is used twice", zone.name));
            }
            zones.push(zone);
        }
        devices.push(PackDevice {
            name: d.name.clone(),
            kind: d.kind,
            vid: d.vid,
            pid: d.pid,
            vendor: d.vendor.clone().unwrap_or_else(|| f.vendor.clone()),
            model: d.model.clone(),
            interface,
            params,
            zones,
        });
    }

    if f.direct.is_none() && f.modes.is_empty() && f.properties.is_empty() {
        return bad(
            "direct",
            "a pack needs a [direct] section, [[mode]] entries or [[property]] entries",
        );
    }

    // Direct.
    let direct = match &f.direct {
        None => None,
        Some(d) => {
            let Some(order) = ChannelOrder::parse(&d.order) else {
                return bad("direct.order", "must be a permutation of \"rgb\"");
            };
            if let Some(c) = d.chunk
                && !(1..=MAX_ZONE_LEDS).contains(&c)
            {
                return bad("direct.chunk", format!("must be 1..={MAX_ZONE_LEDS}"));
            }
            if let Some(m) = d.max_sum
                && !(1..=764).contains(&m)
            {
                return bad("direct.max_sum", "must be 1..=764");
            }
            if d.packet.is_empty() {
                return bad(
                    "direct.packet",
                    "[direct] needs at least one packet template",
                );
            }
            if let Some(c) = d.first_chunk
                && !(1..=MAX_ZONE_LEDS).contains(&c)
            {
                return bad("direct.first_chunk", format!("must be 1..={MAX_ZONE_LEDS}"));
            }
            if d.by_row && (d.first_chunk.is_some() || !d.first_packet.is_empty()) {
                return bad(
                    "direct.first_chunk",
                    "first_chunk and first_packet do not combine with by_row",
                );
            }
            let entry = if d.entry.is_empty() {
                None
            } else {
                let mut tokens = Vec::with_capacity(d.entry.len());
                for (i, t) in d.entry.iter().enumerate() {
                    let f = format!("direct.entry[{i}]");
                    let token = Token::parse(t).or_else(|e| bad(&f, e.message()))?;
                    if !token.fits_entry() {
                        return bad(
                            &f,
                            "an entry takes bytes, expressions, u16le/u16be and the LED's own \
                             colours (colors, rgb565le, rgb565be)",
                        );
                    }
                    tokens.push(token);
                }
                let width = tokens.iter().map(|t| t.width(1)).sum();
                Some(Entry {
                    tokens,
                    width,
                    pad: d.entry_pad,
                })
            };
            let packet = compile_list("direct.packet", &d.packet, true)?;
            let first_packet = compile_list("direct.first_packet", &d.first_packet, true)?;
            let uses_entries = packet
                .iter()
                .chain(&first_packet)
                .flat_map(|t| &t.tokens)
                .any(|t| matches!(t, Token::Entries(_)));
            match (&entry, uses_entries) {
                (None, true) => {
                    return bad(
                        "direct.entry",
                        "an entries token needs direct.entry (the layout of one entry)",
                    );
                }
                (Some(_), false) => {
                    return bad(
                        "direct.entry",
                        "direct.entry is set but no packet has an entries token",
                    );
                }
                _ => {}
            }
            if entry.is_none() && d.entry_pad != 0 {
                return bad("direct.entry_pad", "needs direct.entry");
            }
            Some(Direct {
                order,
                scope: d.scope,
                chunk: d.chunk,
                by_row: d.by_row,
                skip_unchanged: d.skip_unchanged,
                commit_scope: d.commit_scope,
                max_sum: d.max_sum,
                first_chunk: d.first_chunk,
                entry,
                init: compile_list("direct.init", &d.init, false)?,
                first_packet,
                packet,
                commit: compile_list("direct.commit", &d.commit, false)?,
                release: compile_list("direct.release", &d.release, false)?,
            })
        }
    };

    // Modes.
    let mut modes = Vec::with_capacity(f.modes.len());
    let mut mode_names = BTreeSet::new();
    for (i, m) in f.modes.iter().enumerate() {
        let field = format!("mode[{i}]");
        non_empty(&format!("{field}.name"), &m.name)?;
        if direct.is_some() && m.name.eq_ignore_ascii_case("direct") {
            return bad(format!("{field}.name"), "'Direct' is reserved for [direct]");
        }
        if !mode_names.insert(m.name.to_lowercase()) {
            return bad(
                format!("{field}.name"),
                format!("mode '{}' is listed twice", m.name),
            );
        }
        let range = |name: &str, r: Option<[u32; 2]>| -> Result<Option<(u32, u32)>, Problem> {
            match r {
                Some([a, b]) if a > b => {
                    bad(format!("{field}.{name}"), "min must not be above max")
                }
                Some(pair) => Ok(Some(pair.into())),
                None => Ok(None),
            }
        };
        if m.packets.is_empty() {
            return bad(
                format!("{field}.packets"),
                "a mode needs at least one packet",
            );
        }
        modes.push(Mode {
            name: m.name.clone(),
            colors: m.colors,
            speed: range("speed", m.speed)?,
            brightness: range("brightness", m.brightness)?,
            directions: m.directions.clone(),
            packets: compile_list(&format!("{field}.packets"), &m.packets, false)?,
        });
    }

    // Properties.
    let mut properties = Vec::with_capacity(f.properties.len());
    for (i, p) in f.properties.iter().enumerate() {
        properties.push(compile_property(&format!("property[{i}]"), p, user)?);
    }

    // Per-device checks: variables in scope and token widths at the largest chunk.
    for (di, dev) in devices.iter().enumerate() {
        let dev_known = |n: &str| dev.params.contains_key(n);
        let has_wire = dev.zones.iter().any(|z| z.wire.is_some());
        if has_wire && direct.is_none() {
            return bad(
                format!("device[{di}].zones"),
                "a zone `wire` table needs a [direct] section",
            );
        }
        if let Some(direct) = direct.as_ref().filter(|_| !dev.zones.is_empty()) {
            check_wire(di, dev, direct)?;
            let plans = plan(direct, &Layout::max_for(dev));
            let largest = |first: Option<bool>| {
                plans
                    .iter()
                    .flat_map(|s| s.chunks.iter().enumerate())
                    .filter(|(ci, _)| first.is_none_or(|f| (*ci == 0) == f))
                    .map(|(_, c)| c.count)
                    .max()
                    .unwrap_or(0)
            };
            let max_chunk = largest(None);
            // With first_packet, `packet` sends only the chunks after the first.
            let (first_max, packet_max) = if direct.first_packet.is_empty() {
                (0, max_chunk)
            } else {
                (largest(Some(true)), largest(Some(false)))
            };
            let entry_width = direct.entry.as_ref().map_or(0, |e| e.width);
            let chunk_known = |n: &str| CHUNK_VARS.contains(&n) || dev_known(n);
            let ctx = format!("device[{di}]");
            if let Some(entry) = &direct.entry {
                let entry_known = |n: &str| ENTRY_VARS.contains(&n) || chunk_known(n);
                for (i, token) in entry.tokens.iter().enumerate() {
                    for v in token.vars() {
                        let zone_param = direct.scope == ScopeKind::Zone
                            && dev.zones.iter().all(|z| z.params.contains_key(v));
                        if !entry_known(v) && !zone_param {
                            return bad(
                                format!("direct.entry[{i}] ({ctx})"),
                                format!("unknown variable '{v}'"),
                            );
                        }
                    }
                }
            }
            check_list("direct.init", &ctx, &direct.init, &chunk_known, max_chunk)?;
            check_list(
                "direct.release",
                &ctx,
                &direct.release,
                &chunk_known,
                max_chunk,
            )?;
            let zone_commit = direct.scope == ScopeKind::Zone
                && direct.commit_scope == super::schema::CommitScope::Zone;
            if direct.scope == ScopeKind::Zone {
                for (zi, z) in dev.zones.iter().enumerate() {
                    let zone_known = |n: &str| CHUNK_VARS.contains(&n) || z.params.contains_key(n);
                    let zctx = format!("device[{di}] zone {zi}");
                    check_list_entries(
                        "direct.first_packet",
                        &zctx,
                        &direct.first_packet,
                        &zone_known,
                        first_max,
                        entry_width,
                    )?;
                    check_list_entries(
                        "direct.packet",
                        &zctx,
                        &direct.packet,
                        &zone_known,
                        packet_max,
                        entry_width,
                    )?;
                    if zone_commit {
                        check_list(
                            "direct.commit",
                            &zctx,
                            &direct.commit,
                            &zone_known,
                            max_chunk,
                        )?;
                    }
                }
            } else {
                check_list_entries(
                    "direct.first_packet",
                    &ctx,
                    &direct.first_packet,
                    &chunk_known,
                    first_max,
                    entry_width,
                )?;
                check_list_entries(
                    "direct.packet",
                    &ctx,
                    &direct.packet,
                    &chunk_known,
                    packet_max,
                    entry_width,
                )?;
            }
            if !zone_commit {
                check_list(
                    "direct.commit",
                    &ctx,
                    &direct.commit,
                    &chunk_known,
                    max_chunk,
                )?;
            }
        }
        for (mi, m) in modes.iter().enumerate() {
            let known = |n: &str| {
                MODE_VARS.contains(&n)
                    || color_var(n).is_some_and(|(slot, _)| slot < usize::from(m.colors))
                    || dev_known(n)
            };
            check_list(
                &format!("mode[{mi}].packets"),
                &format!("device[{di}]"),
                &m.packets,
                &known,
                0,
            )?;
        }
        check_device_properties(di, dev, &properties)?;
        for (pi, p) in properties.iter().enumerate() {
            if let Some(w) = &p.write {
                let known = |n: &str| n == VALUE_VAR || dev_known(n);
                check_list(
                    &format!("property[{pi}].write.packets"),
                    &format!("device[{di}]"),
                    &w.packets,
                    &known,
                    0,
                )?;
            }
            if let Some(req) = &p.request {
                check_list(
                    &format!("property[{pi}].request"),
                    &format!("device[{di}]"),
                    std::slice::from_ref(req),
                    &dev_known,
                    0,
                )?;
            }
        }
    }

    // Examples.
    let mut examples = Vec::with_capacity(f.examples.len());
    for (i, e) in f.examples.iter().enumerate() {
        let field = format!("example[{i}]");
        let Some(dev) = devices.get(e.device) else {
            return bad(
                format!("{field}.device"),
                format!("there is no device[{}]", e.device),
            );
        };
        let colors: Vec<Rgb> = e
            .colors
            .iter()
            .enumerate()
            .map(|(j, c)| {
                parse_color(c)
                    .or_else(|err| bad(format!("{field}.colors[{j}]"), err.message().to_owned()))
            })
            .collect::<Result<_, _>>()?;
        let kind = match e.what {
            ExampleWhat::Frame => {
                if direct.is_none() {
                    return bad(format!("{field}.what"), "the pack has no [direct] section");
                }
                if e.mode.is_some()
                    || e.speed.is_some()
                    || e.brightness.is_some()
                    || e.direction.is_some()
                {
                    return bad(&field, "a frame example takes only `colors` and `fill`");
                }
                let fill = match &e.fill {
                    None => Rgb::BLACK,
                    Some(c) => parse_color(c)
                        .or_else(|err| bad(format!("{field}.fill"), err.message().to_owned()))?,
                };
                let total = dev.default_led_count();
                if colors.len() > total {
                    return bad(
                        format!("{field}.colors"),
                        format!("{} colours for a device with {total} LEDs", colors.len()),
                    );
                }
                let mut frame = vec![fill; total];
                frame[..colors.len()].copy_from_slice(&colors);
                ExampleKind::Frame(frame)
            }
            ExampleWhat::Mode => {
                if e.fill.is_some() {
                    return bad(format!("{field}.fill"), "a mode example takes `colors`");
                }
                let name = e
                    .mode
                    .as_deref()
                    .ok_or_else(|| (format!("{field}.mode"), "is required".to_owned()))?;
                let index = modes
                    .iter()
                    .position(|m| m.name.eq_ignore_ascii_case(name))
                    .ok_or_else(|| {
                        (
                            format!("{field}.mode"),
                            format!("the pack has no mode '{name}'"),
                        )
                    })?;
                let m = &modes[index];
                let settings = ModeSettings {
                    speed: e.speed,
                    brightness: e.brightness,
                    colors,
                    direction: e.direction,
                };
                mode_params(m)
                    .validate(&settings)
                    .or_else(|err| bad(&field, err.message().to_owned()))?;
                ExampleKind::Mode { index, settings }
            }
            ExampleWhat::Property => property_example(&field, e, dev, &properties)?,
        };
        if e.expect.is_empty() {
            return bad(format!("{field}.expect"), "list the expected packets");
        }
        let expect = e
            .expect
            .iter()
            .enumerate()
            .map(|(j, s)| parse_hex(&format!("{field}.expect[{j}]"), s))
            .collect::<Result<_, _>>()?;
        examples.push(Example {
            device: e.device,
            kind,
            expect,
        });
    }

    Ok(Pack {
        id: f.id,
        name: f.name,
        vendor: f.vendor,
        status: f.status,
        notes: f.notes,
        source: label.to_owned(),
        user,
        min_frame_interval: Duration::from_millis(f.min_frame_interval_ms),
        hash: String::new(),
        keepalive: f.keepalive_ms.map(Duration::from_millis),
        devices,
        direct,
        modes,
        properties,
        examples,
    })
}

/// The properties of one device: every limit resolves, and no id is there twice (several
/// `[[property]]` tables may share an id when their `when` picks one of them per device).
fn check_device_properties(
    di: usize,
    dev: &PackDevice,
    properties: &[PropertyRead],
) -> Result<(), Problem> {
    let mut ids = BTreeSet::new();
    for (pi, p) in properties.iter().enumerate() {
        let active = p
            .resolve(&dev.params)
            .or_else(|e| bad(format!("property[{pi}] (device[{di}])"), e.message()))?;
        if active.is_some() && !ids.insert(&p.spec.id) {
            return bad(
                format!("property[{pi}].id"),
                format!("property '{}' is listed twice for device[{di}]", p.spec.id),
            );
        }
    }
    Ok(())
}

/// A `what = "property"` example: one value written to one property.
fn property_example(
    field: &str,
    e: &super::schema::ExampleDef,
    dev: &PackDevice,
    properties: &[PropertyRead],
) -> Result<ExampleKind, Problem> {
    let id = e
        .property
        .as_deref()
        .ok_or_else(|| (format!("{field}.property"), "is required".to_owned()))?;
    let value = match &e.value {
        None => return bad(format!("{field}.value"), "is required"),
        Some(ExampleValue::Bool(b)) => ParamValue::Bool(*b),
        Some(ExampleValue::Number(n)) => ParamValue::Number(*n),
        Some(ExampleValue::Text(s)) => ParamValue::Enum(s.clone()),
    };
    for (index, p) in properties
        .iter()
        .enumerate()
        .filter(|(_, p)| p.spec.id == id)
    {
        let active = p
            .resolve(&dev.params)
            .or_else(|err| bad(field, err.message()))?;
        if let Some(active) = active {
            let value = active
                .spec
                .validate(&value)
                .or_else(|err| bad(format!("{field}.value"), err.message()))?;
            return Ok(ExampleKind::Property { index, value });
        }
    }
    bad(
        format!("{field}.property"),
        format!("the device has no property '{id}'"),
    )
}

/// Rules for zone `wire` tables in a pack with `[direct]`: without `direct.entry` the tables
/// place LEDs in a wire frame, so `by_row` is out and, with `scope = "device"`, every zone
/// needs a table; wire ids are unique within each scope.
fn check_wire(di: usize, dev: &PackDevice, direct: &Direct) -> Result<(), Problem> {
    if !dev.zones.iter().any(|z| z.wire.is_some()) {
        return Ok(());
    }
    let field = format!("device[{di}].zones");
    if direct.entry.is_none() {
        if direct.by_row {
            return bad(
                &field,
                "zone `wire` tables do not combine with direct.by_row",
            );
        }
        if direct.scope == ScopeKind::Device && dev.zones.iter().any(|z| z.wire.is_none()) {
            return bad(
                &field,
                "with scope = \"device\", every zone needs a `wire` table when one has it",
            );
        }
    }
    if direct.scope == ScopeKind::Device {
        let mut seen = BTreeSet::new();
        for (zi, z) in dev.zones.iter().enumerate() {
            for id in z.wire.iter().flatten() {
                if !seen.insert(*id) {
                    return bad(
                        format!("{field}[{zi}].wire"),
                        format!("wire id {id} is used by another zone of the device"),
                    );
                }
            }
        }
    }
    Ok(())
}

/// The engine-facing parameter schema of a pack mode.
pub(super) fn mode_params(m: &Mode) -> ModeParams {
    ModeParams {
        speed: m.speed.map(|(a, b)| a..=b),
        brightness: m.brightness.map(|(a, b)| a..=b),
        colors: m.colors..=m.colors,
        directions: m.directions.clone(),
    }
}
