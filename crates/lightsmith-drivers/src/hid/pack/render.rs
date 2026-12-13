// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! The pack renderer: pack + device layout + frame or mode settings -> the ordered packets
//! to send (design D3/D4). Pure and portable: no I/O.

use std::collections::BTreeMap;
use std::time::Duration;

use lightsmith_core::{Error, ModeSettings, Result, Rgb};

use super::expr::{Channel, Expr, Token};
use super::schema::{CommitScope, ScopeKind, WriteKind};
use super::{Direct, Drain, Example, ExampleKind, Mode, Pack, PackDevice, Template};

/// Built-in variables of direct packets (`init`, `packet`, `commit`, `release`).
pub const CHUNK_VARS: &[&str] = &[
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

/// Built-in variables of mode packets, besides `c<N>.r`, `c<N>.g`, `c<N>.b`.
pub const MODE_VARS: &[&str] = &["speed", "brightness", "direction"];

/// `c<N>.r|g|b` -> `(N, channel index)`.
pub fn color_var(name: &str) -> Option<(usize, usize)> {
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
pub struct Packet {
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
pub struct ZoneLayout<'a> {
    pub len: usize,
    /// Matrix width, for matrix zones.
    pub cols: Option<usize>,
    pub params: &'a BTreeMap<String, i64>,
}

/// A device's zones at their current lengths.
#[derive(Debug, Clone)]
pub struct Layout<'a> {
    pub params: &'a BTreeMap<String, i64>,
    pub zones: Vec<ZoneLayout<'a>>,
}

impl<'a> Layout<'a> {
    /// The layout with the given zone lengths (one per zone, in order).
    pub fn new(dev: &'a PackDevice, lens: &[usize]) -> Self {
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
                })
                .collect(),
        }
    }

    /// The layout at the default zone sizes.
    pub fn default_for(dev: &'a PackDevice) -> Self {
        let lens: Vec<usize> = dev.zones.iter().map(|z| z.default_len()).collect();
        Self::new(dev, &lens)
    }

    /// The layout with every resizable zone at its largest size.
    pub fn max_for(dev: &'a PackDevice) -> Self {
        let lens: Vec<usize> = dev.zones.iter().map(|z| z.max_len()).collect();
        Self::new(dev, &lens)
    }

    /// LEDs in the device.
    pub fn total(&self) -> usize {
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
pub struct Chunk {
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
pub struct ScopePlan {
    pub zone: Option<usize>,
    /// Index of the scope's first LED within the frame.
    pub first: usize,
    pub len: usize,
    pub chunks: Vec<Chunk>,
}

fn flush_run(
    run: &mut Option<(usize, usize)>,
    size: Option<usize>,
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

/// Split the layout into scopes and chunks as `[direct]` says.
pub fn plan(direct: &Direct, layout: &Layout<'_>) -> Vec<ScopePlan> {
    let offsets = layout.offsets();
    let zone_of = |global: usize| -> usize {
        offsets
            .iter()
            .zip(&layout.zones)
            .rposition(|(o, z)| *o <= global && global < o + z.len)
            .unwrap_or(0)
    };
    let scope = |zones: std::ops::Range<usize>| -> ScopePlan {
        let first = offsets.get(zones.start).copied().unwrap_or(0);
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
                    flush_run(&mut run, direct.chunk, first, &zone_of, &mut chunks);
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
        flush_run(&mut run, direct.chunk, first, &zone_of, &mut chunks);
        ScopePlan {
            zone: None,
            first,
            len,
            chunks,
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

/// Render one template. `None` when its `when` expression is zero.
pub fn render_template(
    t: &Template,
    lookup: &dyn Fn(&str) -> Option<i64>,
    colors: &[Rgb],
    order: [usize; 3],
) -> Result<Option<Packet>> {
    let ev = |e: &Expr| {
        e.eval(lookup)
            .map_err(|m| Error::invalid_params(format!("pack template: {m}")))
    };
    if let Some(w) = &t.when
        && ev(w)? == 0
    {
        return Ok(None);
    }
    let mut w = Writer {
        buf: vec![t.pad; t.len],
        pos: 0,
    };
    for token in &t.tokens {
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
                    let ch = [c.r, c.g, c.b];
                    w.put(&[ch[order[0]], ch[order[1]], ch[order[2]]])?;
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
        }
    }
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
    colors: &[Rgb],
    order: [usize; 3],
    out: &mut Vec<Packet>,
) -> Result<()> {
    for t in templates {
        if let Some(p) = render_template(t, lookup, colors, order)? {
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
    let mut out = Vec::new();
    render_all(templates, &lookup, &[], direct.order, &mut out)?;
    Ok(out)
}

/// The `init` packets (sent before the first frame after open).
pub fn render_init(direct: &Direct, layout: &Layout<'_>) -> Result<Vec<Packet>> {
    render_device_templates(direct, &direct.init, layout)
}

/// The `release` packets (sent on close).
pub fn render_release(direct: &Direct, layout: &Layout<'_>) -> Result<Vec<Packet>> {
    render_device_templates(direct, &direct.release, layout)
}

/// `c` with its channels scaled down so that `r + g + b` is at most `max_sum` (the hue is
/// kept; channels round down).
pub fn limit_sum(c: Rgb, max_sum: u16) -> Rgb {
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
pub fn render_frame(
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
    let mut out = Vec::new();
    let mut sent = 0;
    for (si, s) in scopes.iter().enumerate() {
        let params = match s.zone {
            Some(z) => layout.zones[z].params,
            None => layout.params,
        };
        for (ci, ch) in s.chunks.iter().enumerate() {
            sent += 1;
            let slice = &colors[ch.first..ch.first + ch.count];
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
            render_all(&direct.packet, &lookup, slice, direct.order, &mut out)?;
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
            render_all(&direct.commit, &lookup, &[], direct.order, &mut out)?;
        }
    }
    if total_chunks > 0 && !per_zone_commit {
        let vars = ChunkVars::device(
            layout,
            total_chunks,
            colors.first().copied().unwrap_or_default(),
        );
        let lookup = |n: &str| vars.get(n).or_else(|| layout.params.get(n).copied());
        render_all(&direct.commit, &lookup, &[], direct.order, &mut out)?;
    }
    Ok(out)
}

/// The packets of a hardware mode. Unset speed defaults to the lowest value, unset
/// brightness to the highest, unset direction to the mode's first; missing colours are black.
pub fn render_mode(
    mode: &Mode,
    params: &BTreeMap<String, i64>,
    settings: &ModeSettings,
) -> Result<Vec<Packet>> {
    let speed = settings.speed.or(mode.speed.map(|r| r.0)).unwrap_or(0);
    let brightness = settings
        .brightness
        .or(mode.brightness.map(|r| r.1))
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
                    Some(i64::from([c.r, c.g, c.b][ch]))
                }
                Some(_) => None,
                None => params.get(n).copied(),
            },
        }
    };
    let mut out = Vec::new();
    render_all(&mode.packets, &lookup, &[], [0, 1, 2], &mut out)?;
    Ok(out)
}

/// A property request packet (parameters only).
pub fn render_request(t: &Template, params: &BTreeMap<String, i64>) -> Result<Option<Packet>> {
    render_template(t, &|n| params.get(n).copied(), &[], [0, 1, 2])
}

/// The packets an `[[example]]` describes: `init` then the frame, or the mode packets.
pub fn render_example(pack: &Pack, ex: &Example) -> Result<Vec<Packet>> {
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
    }
}
