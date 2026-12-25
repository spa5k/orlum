// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! The pack renderer: pack + device layout + frame or mode settings -> the ordered packets
//! to send (design D3/D4). Pure and portable: no I/O.

use std::collections::BTreeMap;
use std::time::Duration;

use orlum_core::{ChannelOrder, Error, ModeSettings, ParamValue, Result, Rgb};

use super::expr::{Channel, Expr, Token};
use super::schema::{CommitScope, ScopeKind, WriteKind};
use super::{
    Direct, Drain, Entry, Example, ExampleKind, Mode, Pack, PackDevice, PropertyRead, Template,
};

/// Built-in variables of direct packets (`init`, `packet`, `commit`, `release`).
pub(crate) const CHUNK_VARS: &[&str] = &[
    "start",
    "count",
    "end",
    "chunk",
    "chunks",
    "last",
    "row",
    "zone",
    "zone_leds",
    "total",
    "r",
    "g",
    "b",
];

/// Built-in variables of `direct.entry` tokens, besides the chunk variables (where `r`, `g`
/// and `b` are the entry's own LED).
pub(crate) const ENTRY_VARS: &[&str] = &["index", "wire", "slot"];

/// Built-in variables of mode packets, besides `c<N>.r`, `c<N>.g`, `c<N>.b`.
pub(crate) const MODE_VARS: &[&str] = &["speed", "brightness", "direction"];

/// The raw value in a property's write packets.
pub(crate) const VALUE_VAR: &str = "value";

/// `c<N>.r|g|b` -> `(N, channel index)`.
pub(crate) fn color_var(name: &str) -> Option<(usize, usize)> {
    let (n, ch) = name.strip_prefix('c')?.split_once('.')?;
    if n.is_empty() || !n.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let ch = match ch {
        "r" => 0,
        "g" => 1,
        "b" => 2,
        _ => return None,
    };
    Some((n.parse().ok()?, ch))
}

/// One rendered report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Packet {
    pub write: WriteKind,
    /// The whole report, report id at index 0.
    pub bytes: Vec<u8>,
    /// Read and drop one report after sending.
    pub drain: Option<Drain>,
    /// Pause after sending.
    pub delay: Option<Duration>,
    /// The template's fill byte (for example comparison).
    pub pad: u8,
}

/// One zone as the renderer sees it: its current length and parameters.
#[derive(Debug, Clone)]
pub(crate) struct ZoneLayout<'a> {
    pub len: usize,
    /// Matrix width, for matrix zones.
    pub cols: Option<usize>,
    pub params: &'a BTreeMap<String, i64>,
    /// Wire id of each LED, when the zone has a `wire` table.
    pub wire: Option<&'a [usize]>,
}

/// A device's zones at their current lengths.
#[derive(Debug, Clone)]
pub(crate) struct Layout<'a> {
    pub params: &'a BTreeMap<String, i64>,
    pub zones: Vec<ZoneLayout<'a>>,
}

impl<'a> Layout<'a> {
    /// The layout with the given zone lengths (one per zone, in order).
    pub(crate) fn new(dev: &'a PackDevice, lens: &[usize]) -> Self {
        Self {
            params: &dev.params,
            zones: dev
                .zones
                .iter()
                .zip(lens)
                .map(|(z, len)| ZoneLayout {
                    len: *len,
                    cols: z.cols(),
                    params: &z.params,
                    wire: z.wire.as_deref(),
                })
                .collect(),
        }
    }

    /// The layout at the default zone sizes.
    pub(crate) fn default_for(dev: &'a PackDevice) -> Self {
        let lens: Vec<usize> = dev.zones.iter().map(super::ZoneSpec::default_len).collect();
        Self::new(dev, &lens)
    }

    /// The layout with every resizable zone at its largest size.
    pub(crate) fn max_for(dev: &'a PackDevice) -> Self {
        let lens: Vec<usize> = dev.zones.iter().map(super::ZoneSpec::max_len).collect();
        Self::new(dev, &lens)
    }

    /// LEDs in the device.
    pub(crate) fn total(&self) -> usize {
        self.zones.iter().map(|z| z.len).sum()
    }

    fn offsets(&self) -> Vec<usize> {
        let mut acc = 0;
        self.zones
            .iter()
            .map(|z| {
                let o = acc;
                acc += z.len;
                o
            })
            .collect()
    }
}

/// One chunk of LEDs sent by the `packet` templates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Chunk {
    /// Index of the first LED within the scope.
    pub start: usize,
    /// Index of the first LED within the frame.
    pub first: usize,
    pub count: usize,
    /// Matrix row (by-row chunks), else 0.
    pub row: usize,
    /// Zone of the first LED.
    pub zone: usize,
}

/// One scope (the device, or one zone) and its chunks.
#[derive(Debug, Clone)]
pub(crate) struct ScopePlan {
    pub zone: Option<usize>,
    /// Index of the scope's first LED within the frame.
    pub first: usize,
    /// LEDs in the scope, or wire slots for a wire scope.
    pub len: usize,
    pub chunks: Vec<Chunk>,
    /// The zones of the scope.
    pub zones: std::ops::Range<usize>,
    /// A wire scope: its LEDs are placed in a frame of `len` wire slots by the zones' `wire`
    /// tables and the chunks cut that frame (`Chunk::start` and `Chunk::first` are slots).
    pub wire: bool,
}

fn flush_run(
    run: &mut Option<(usize, usize)>,
    size: Option<usize>,
    first_size: Option<usize>,
    scope_first: usize,
    zone_of: &dyn Fn(usize) -> usize,
    chunks: &mut Vec<Chunk>,
) {
    let Some((first, len)) = run.take() else {
        return;
    };
    let size = size.unwrap_or(len).max(1);
    let mut k = 0;
    while k < len {
        let size = match first_size {
            Some(f) if chunks.is_empty() => f.max(1),
            _ => size,
        };
        let count = size.min(len - k);
        let at = first + k;
        chunks.push(Chunk {
            start: at - scope_first,
            first: at,
            count,
            row: 0,
            zone: zone_of(at),
        });
        k += count;
    }
}

/// The zone that holds frame LED `global`.
fn zone_at(offsets: &[usize], layout: &Layout<'_>, global: usize) -> usize {
    offsets
        .iter()
        .zip(&layout.zones)
        .rposition(|(o, z)| *o <= global && global < o + z.len)
        .unwrap_or(0)
}

/// Split the layout into scopes and chunks as `[direct]` says.
pub(crate) fn plan(direct: &Direct, layout: &Layout<'_>) -> Vec<ScopePlan> {
    let offsets = layout.offsets();
    let zone_of = |global: usize| -> usize { zone_at(&offsets, layout, global) };
    let scope = |zones: std::ops::Range<usize>| -> ScopePlan {
        let first = offsets.get(zones.start).copied().unwrap_or(0);
        // Without entries, `wire` tables place the LEDs in a wire frame that is chunked
        // instead of the LEDs.
        let wire_scope =
            direct.entry.is_none() && layout.zones[zones.clone()].iter().any(|z| z.wire.is_some());
        if wire_scope {
            let len = zones
                .clone()
                .map(|zi| {
                    let z = &layout.zones[zi];
                    match z.wire {
                        Some(t) => t.iter().map(|w| w + 1).max().unwrap_or(0),
                        None => offsets[zi] - first + z.len,
                    }
                })
                .max()
                .unwrap_or(0);
            let mut chunks = Vec::new();
            let mut run = (len > 0).then_some((0, len));
            let zone = zones.start;
            flush_run(
                &mut run,
                direct.chunk,
                direct.first_chunk,
                0,
                &|_| zone,
                &mut chunks,
            );
            return ScopePlan {
                zone: None,
                first,
                len,
                chunks,
                zones,
                wire: true,
            };
        }
        let mut chunks = Vec::new();
        let mut run: Option<(usize, usize)> = None;
        let mut len = 0;
        for zi in zones.clone() {
            let z = &layout.zones[zi];
            len += z.len;
            if z.len == 0 {
                continue;
            }
            match z.cols {
                Some(cols) if direct.by_row && cols > 0 => {
                    flush_run(
                        &mut run,
                        direct.chunk,
                        direct.first_chunk,
                        first,
                        &zone_of,
                        &mut chunks,
                    );
                    for r in 0..z.len.div_ceil(cols) {
                        let at = offsets[zi] + r * cols;
                        chunks.push(Chunk {
                            start: at - first,
                            first: at,
                            count: cols.min(z.len - r * cols),
                            row: r,
                            zone: zi,
                        });
                    }
                }
                _ => {
                    run = Some(match run {
                        Some((g, l)) => (g, l + z.len),
                        None => (offsets[zi], z.len),
                    });
                }
            }
        }
        flush_run(
            &mut run,
            direct.chunk,
            direct.first_chunk,
            first,
            &zone_of,
            &mut chunks,
        );
        ScopePlan {
            zone: None,
            first,
            len,
            chunks,
            zones,
            wire: false,
        }
    };
    match direct.scope {
        ScopeKind::Device => vec![scope(0..layout.zones.len())],
        ScopeKind::Zone => (0..layout.zones.len())
            .map(|z| ScopePlan {
                zone: Some(z),
                ..scope(z..z + 1)
            })
            .collect(),
    }
}

/// Values of the built-in direct-packet variables.
#[derive(Debug, Clone, Copy)]
struct ChunkVars {
    start: usize,
    count: usize,
    chunk: usize,
    chunks: usize,
    last: bool,
    row: usize,
    zone: usize,
    zone_leds: usize,
    total: usize,
    color: Rgb,
}

impl ChunkVars {
    fn get(&self, name: &str) -> Option<i64> {
        let v = match name {
            "start" => self.start,
            "count" => self.count,
            "end" => (self.start + self.count).saturating_sub(1),
            "chunk" => self.chunk,
            "chunks" => self.chunks,
            "last" => usize::from(self.last),
            "row" => self.row,
            "zone" => self.zone,
            "zone_leds" => self.zone_leds,
            "total" => self.total,
            "r" => usize::from(self.color.r),
            "g" => usize::from(self.color.g),
            "b" => usize::from(self.color.b),
            _ => return None,
        };
        i64::try_from(v).ok()
    }

    /// Whole-device values (init, release, per-frame commit).
    fn device(layout: &Layout<'_>, chunks: usize, color: Rgb) -> Self {
        let total = layout.total();
        Self {
            start: 0,
            count: total,
            chunk: 0,
            chunks,
            last: true,
            row: 0,
            zone: 0,
            zone_leds: total,
            total,
            color,
        }
    }
}

struct Writer {
    buf: Vec<u8>,
    pos: usize,
}

impl Writer {
    fn put(&mut self, bytes: &[u8]) -> Result<()> {
        let end = self.pos + bytes.len();
        if end > self.buf.len() {
            return Err(Error::invalid_params(format!(
                "packet data needs {end} bytes but the template is {} bytes long",
                self.buf.len()
            )));
        }
        self.buf[self.pos..end].copy_from_slice(bytes);
        self.pos = end;
        Ok(())
    }

    fn zeros(&mut self, n: usize) -> Result<()> {
        self.put(&vec![0; n])
    }
}

/// The colours a template renders and what `entries` tokens need.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ChunkData<'a> {
    pub colors: &'a [Rgb],
    /// Wire order of the colour channels (`direct.order`).
    pub order: ChannelOrder,
    /// Per LED of `colors`: its index in the scope and its wire id (for `entries`).
    pub ids: &'a [(usize, usize)],
    pub entry: Option<&'a Entry>,
}

impl ChunkData<'static> {
    /// No colours (init, commit, modes, property requests).
    pub(crate) const NONE: Self = Self {
        colors: &[],
        order: ChannelOrder::Rgb,
        ids: &[],
        entry: None,
    };
}

/// RGB565: `(R & 0xF8) << 8 | (G & 0xFC) << 3 | (B & 0xF8) >> 3`.
pub(crate) fn rgb565(c: Rgb) -> u16 {
    (u16::from(c.r & 0xf8) << 8) | (u16::from(c.g & 0xfc) << 3) | u16::from(c.b >> 3)
}

fn too_many(count: usize, n: usize, what: &str) -> Error {
    Error::invalid_params(format!(
        "a chunk of {count} LEDs does not fit a {what} token of {n}"
    ))
}

fn put_tokens(
    w: &mut Writer,
    tokens: &[Token],
    lookup: &dyn Fn(&str) -> Option<i64>,
    data: &ChunkData<'_>,
) -> Result<()> {
    let ev = |e: &Expr| {
        e.eval(lookup)
            .map_err(|e| Error::invalid_params("pack template").with_source(e))
    };
    let colors = data.colors;
    let order = data.order;
    for token in tokens {
        match token {
            Token::Byte(b) => w.put(&[*b])?,
            Token::Expr(e) => w.put(&[ev(e)? as u8])?,
            Token::U16 { expr, big_endian } => {
                let v = ev(expr)? as u16;
                w.put(&if *big_endian {
                    v.to_be_bytes()
                } else {
                    v.to_le_bytes()
                })?;
            }
            Token::Colors(n) => {
                if let Some(n) = n
                    && colors.len() > *n
                {
                    return Err(Error::invalid_params(format!(
                        "a chunk of {} LEDs does not fit a colors:{n} token",
                        colors.len()
                    )));
                }
                for c in colors {
                    w.put(&order.pack(*c))?;
                }
                if let Some(n) = n {
                    w.zeros(3 * (n - colors.len()))?;
                }
            }
            Token::Channel(channel, n) => {
                if colors.len() > *n {
                    return Err(Error::invalid_params(format!(
                        "a chunk of {} LEDs does not fit a {n}-byte channel token",
                        colors.len()
                    )));
                }
                let bytes: Vec<u8> = colors
                    .iter()
                    .map(|c| match channel {
                        Channel::Red => c.r,
                        Channel::Green => c.g,
                        Channel::Blue => c.b,
                    })
                    .collect();
                w.put(&bytes)?;
                w.zeros(n - colors.len())?;
            }
            Token::Rgb565 { n, big_endian } => {
                if let Some(n) = n
                    && colors.len() > *n
                {
                    return Err(too_many(colors.len(), *n, "rgb565"));
                }
                for c in colors {
                    let v = rgb565(*c);
                    w.put(&if *big_endian {
                        v.to_be_bytes()
                    } else {
                        v.to_le_bytes()
                    })?;
                }
                if let Some(n) = n {
                    w.zeros(2 * (n - colors.len()))?;
                }
            }
            Token::Entries(n) => {
                let entry = data
                    .entry
                    .ok_or_else(|| Error::invalid_params("an entries token needs direct.entry"))?;
                if let Some(n) = n
                    && colors.len() > *n
                {
                    return Err(too_many(colors.len(), *n, "entries"));
                }
                for (slot, c) in colors.iter().enumerate() {
                    let (index, wire) = data.ids.get(slot).copied().unwrap_or((slot, slot));
                    let entry_lookup = |name: &str| -> Option<i64> {
                        match name {
                            "r" => Some(i64::from(c.r)),
                            "g" => Some(i64::from(c.g)),
                            "b" => Some(i64::from(c.b)),
                            "index" => i64::try_from(index).ok(),
                            "wire" => i64::try_from(wire).ok(),
                            "slot" => i64::try_from(slot).ok(),
                            _ => lookup(name),
                        }
                    };
                    let one = ChunkData {
                        colors: std::slice::from_ref(c),
                        order,
                        ids: &[],
                        entry: None,
                    };
                    put_tokens(w, &entry.tokens, &entry_lookup, &one)?;
                }
                if let Some(n) = n {
                    w.put(&vec![entry.pad; entry.width * (n - colors.len())])?;
                }
            }
            Token::ColorBytes { offset, len } => {
                let bytes: Vec<u8> = (*offset..offset + len)
                    .map(|at| colors.get(at / 3).map_or(0, |c| order.pack(*c)[at % 3]))
                    .collect();
                w.put(&bytes)?;
            }
        }
    }
    Ok(())
}

/// Render one template. `None` when its `when` expression is zero.
pub(crate) fn render_template(
    t: &Template,
    lookup: &dyn Fn(&str) -> Option<i64>,
    data: &ChunkData<'_>,
) -> Result<Option<Packet>> {
    if let Some(w) = &t.when
        && w.eval(lookup)
            .map_err(|e| Error::invalid_params("pack template").with_source(e))?
            == 0
    {
        return Ok(None);
    }
    let mut w = Writer {
        buf: vec![t.pad; t.len],
        pos: 0,
    };
    put_tokens(&mut w, &t.tokens, lookup, data)?;
    let mut bytes = w.buf;
    if let Some(c) = &t.checksum {
        c.apply(&mut bytes);
    }
    Ok(Some(Packet {
        write: t.write,
        bytes,
        drain: t.drain.clone(),
        delay: t.delay,
        pad: t.pad,
    }))
}

fn render_all(
    templates: &[Template],
    lookup: &dyn Fn(&str) -> Option<i64>,
    data: &ChunkData<'_>,
    out: &mut Vec<Packet>,
) -> Result<()> {
    for t in templates {
        if let Some(p) = render_template(t, lookup, data)? {
            out.push(p);
        }
    }
    Ok(())
}

fn render_device_templates(
    direct: &Direct,
    templates: &[Template],
    layout: &Layout<'_>,
) -> Result<Vec<Packet>> {
    let vars = ChunkVars::device(layout, 0, Rgb::BLACK);
    let lookup = |n: &str| vars.get(n).or_else(|| layout.params.get(n).copied());
    let data = ChunkData {
        order: direct.order,
        ..ChunkData::NONE
    };
    let mut out = Vec::new();
    render_all(templates, &lookup, &data, &mut out)?;
    Ok(out)
}

/// The `init` packets (sent before the first frame after open).
pub(crate) fn render_init(direct: &Direct, layout: &Layout<'_>) -> Result<Vec<Packet>> {
    render_device_templates(direct, &direct.init, layout)
}

/// The `release` packets (sent on close).
pub(crate) fn render_release(direct: &Direct, layout: &Layout<'_>) -> Result<Vec<Packet>> {
    render_device_templates(direct, &direct.release, layout)
}

/// `c` with its channels scaled down so that `r + g + b` is at most `max_sum` (the hue is
/// kept; channels round down).
pub(crate) fn limit_sum(c: Rgb, max_sum: u16) -> Rgb {
    let sum = u32::from(c.r) + u32::from(c.g) + u32::from(c.b);
    let max = u32::from(max_sum);
    if sum <= max {
        return c;
    }
    let scale = |v: u8| u8::try_from(u32::from(v) * max / sum).unwrap_or(u8::MAX);
    Rgb {
        r: scale(c.r),
        g: scale(c.g),
        b: scale(c.b),
    }
}

/// The packets of one frame: `packet` per chunk, then `commit`. With `include` (one flag per
/// zone, `scope = "zone"` only) zones whose flag is `false` are left out.
pub(crate) fn render_frame(
    direct: &Direct,
    layout: &Layout<'_>,
    colors: &[Rgb],
    include: Option<&[bool]>,
) -> Result<Vec<Packet>> {
    let total = layout.total();
    if colors.len() != total {
        return Err(Error::invalid_params(format!(
            "frame has {} colours, the device has {total} LEDs",
            colors.len()
        )));
    }
    let limited: Vec<Rgb>;
    let colors = match direct.max_sum {
        Some(max) => {
            limited = colors.iter().map(|&c| limit_sum(c, max)).collect();
            limited.as_slice()
        }
        None => colors,
    };
    let scopes: Vec<ScopePlan> = plan(direct, layout)
        .into_iter()
        .filter(|s| match (s.zone, include) {
            (Some(z), Some(mask)) => mask.get(z).copied().unwrap_or(true),
            _ => true,
        })
        .collect();
    let total_chunks: usize = scopes.iter().map(|s| s.chunks.len()).sum();
    let per_zone_commit =
        direct.scope == ScopeKind::Zone && direct.commit_scope == CommitScope::Zone;
    let offsets = layout.offsets();
    let no_data = ChunkData {
        order: direct.order,
        ..ChunkData::NONE
    };
    let mut out = Vec::new();
    let mut sent = 0;
    for (si, s) in scopes.iter().enumerate() {
        let params = match s.zone {
            Some(z) => layout.zones[z].params,
            None => layout.params,
        };
        let wire_frame: Vec<Rgb>;
        let source = if s.wire {
            wire_frame = place_on_wire(layout, &offsets, s, colors);
            wire_frame.as_slice()
        } else {
            colors
        };
        for (ci, ch) in s.chunks.iter().enumerate() {
            sent += 1;
            let slice = &source[ch.first..ch.first + ch.count];
            // Index in the scope and wire id of each LED, for `entries`.
            let ids: Vec<(usize, usize)> = match &direct.entry {
                Some(_) if !s.wire => (0..ch.count)
                    .map(|j| {
                        let at = ch.first + j;
                        let index = ch.start + j;
                        let zi = zone_at(&offsets, layout, at);
                        let wire = layout.zones[zi]
                            .wire
                            .and_then(|t| t.get(at - offsets[zi]).copied())
                            .unwrap_or(index);
                        (index, wire)
                    })
                    .collect(),
                _ => Vec::new(),
            };
            let data = ChunkData {
                colors: slice,
                order: direct.order,
                ids: &ids,
                entry: direct.entry.as_ref(),
            };
            let vars = ChunkVars {
                start: ch.start,
                count: ch.count,
                chunk: ci,
                chunks: s.chunks.len(),
                last: sent == total_chunks,
                row: ch.row,
                zone: ch.zone,
                zone_leds: layout.zones[ch.zone].len,
                total,
                color: slice.first().copied().unwrap_or_default(),
            };
            let lookup = |n: &str| vars.get(n).or_else(|| params.get(n).copied());
            let templates = if ci == 0 && !direct.first_packet.is_empty() {
                &direct.first_packet
            } else {
                &direct.packet
            };
            render_all(templates, &lookup, &data, &mut out)?;
        }
        if per_zone_commit && !s.chunks.is_empty() {
            let vars = ChunkVars {
                start: 0,
                count: s.len,
                chunk: 0,
                chunks: s.chunks.len(),
                last: si + 1 == scopes.len(),
                row: 0,
                zone: s.zone.unwrap_or(0),
                zone_leds: s.len,
                total,
                color: colors.get(s.first).copied().unwrap_or_default(),
            };
            let lookup = |n: &str| vars.get(n).or_else(|| params.get(n).copied());
            render_all(&direct.commit, &lookup, &no_data, &mut out)?;
        }
    }
    if total_chunks > 0 && !per_zone_commit {
        let vars = ChunkVars::device(
            layout,
            total_chunks,
            colors.first().copied().unwrap_or_default(),
        );
        let lookup = |n: &str| vars.get(n).or_else(|| layout.params.get(n).copied());
        render_all(&direct.commit, &lookup, &no_data, &mut out)?;
    }
    Ok(out)
}

/// The colours of a wire scope placed in its wire frame: each LED at the slot its zone's
/// `wire` table gives (zones without one keep their place in the scope); other slots black.
fn place_on_wire(
    layout: &Layout<'_>,
    offsets: &[usize],
    s: &ScopePlan,
    colors: &[Rgb],
) -> Vec<Rgb> {
    let mut frame = vec![Rgb::BLACK; s.len];
    for zi in s.zones.clone() {
        let z = &layout.zones[zi];
        let base = offsets[zi];
        for j in 0..z.len {
            let slot = match z.wire {
                Some(t) => t.get(j).copied(),
                None => Some(base - s.first + j),
            };
            if let (Some(slot), Some(c)) = (slot, colors.get(base + j))
                && let Some(dst) = frame.get_mut(slot)
            {
                *dst = *c;
            }
        }
    }
    frame
}

/// The packets of a hardware mode. Unset speed defaults to the lowest value, unset
/// brightness to the highest, unset direction to the mode's first; missing colours are black.
pub(crate) fn render_mode(
    mode: &Mode,
    params: &BTreeMap<String, i64>,
    settings: &ModeSettings,
) -> Result<Vec<Packet>> {
    let speed = settings
        .speed
        .or_else(|| mode.speed.map(|r| r.0))
        .unwrap_or(0);
    let brightness = settings
        .brightness
        .or_else(|| mode.brightness.map(|r| r.1))
        .unwrap_or(0);
    let direction = settings
        .direction
        .and_then(|d| mode.directions.iter().position(|x| *x == d))
        .unwrap_or(0);
    let lookup = |n: &str| -> Option<i64> {
        match n {
            "speed" => Some(i64::from(speed)),
            "brightness" => Some(i64::from(brightness)),
            "direction" => i64::try_from(direction).ok(),
            _ => match color_var(n) {
                Some((slot, ch)) if slot < usize::from(mode.colors) => {
                    let c = settings.colors.get(slot).copied().unwrap_or_default();
                    Some(i64::from(c.to_array()[ch]))
                }
                Some(_) => None,
                None => params.get(n).copied(),
            },
        }
    };
    let mut out = Vec::new();
    render_all(&mode.packets, &lookup, &ChunkData::NONE, &mut out)?;
    Ok(out)
}

/// A property request packet (parameters only).
pub(crate) fn render_request(
    t: &Template,
    params: &BTreeMap<String, i64>,
) -> Result<Option<Packet>> {
    render_template(t, &|n| params.get(n).copied(), &ChunkData::NONE)
}

/// The packets that write `value` to property `p`.
pub(crate) fn render_write(
    p: &PropertyRead,
    params: &BTreeMap<String, i64>,
    value: &ParamValue,
) -> Result<Vec<Packet>> {
    let write = p
        .write
        .as_ref()
        .ok_or_else(|| Error::unsupported(format!("property '{}' is read-only", p.spec.id)))?;
    let raw = p.encode(value).ok_or_else(|| {
        Error::invalid_params(format!("property '{}' cannot take this value", p.spec.id))
    })?;
    let lookup = |n: &str| {
        if n == VALUE_VAR {
            Some(raw)
        } else {
            params.get(n).copied()
        }
    };
    let mut out = Vec::with_capacity(write.packets.len());
    for t in &write.packets {
        out.extend(render_template(t, &lookup, &ChunkData::NONE)?);
    }
    Ok(out)
}

/// The packets an `[[example]]` describes: `init` then the frame, the mode packets, or the
/// packets of a property write.
pub(crate) fn render_example(pack: &Pack, ex: &Example) -> Result<Vec<Packet>> {
    let dev = pack
        .devices
        .get(ex.device)
        .ok_or_else(|| Error::invalid_params("example device index out of range"))?;
    match &ex.kind {
        ExampleKind::Frame(colors) => {
            let direct = pack
                .direct
                .as_ref()
                .ok_or_else(|| Error::invalid_params("frame example in a pack without [direct]"))?;
            let layout = Layout::default_for(dev);
            let mut out = render_init(direct, &layout)?;
            out.extend(render_frame(direct, &layout, colors, None)?);
            Ok(out)
        }
        ExampleKind::Mode { index, settings } => {
            let mode = pack
                .modes
                .get(*index)
                .ok_or_else(|| Error::invalid_params("example mode index out of range"))?;
            render_mode(mode, &dev.params, settings)
        }
        ExampleKind::Property { index, value } => {
            let p = pack
                .properties
                .get(*index)
                .ok_or_else(|| Error::invalid_params("example property index out of range"))?;
            render_write(p, &dev.params, value)
        }
    }
}
