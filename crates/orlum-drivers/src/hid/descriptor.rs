// SPDX-License-Identifier: GPL-3.0-or-later
//! Minimal HID report-descriptor parser: report ids, field usages and bit layouts.
//!
//! Implemented from the USB "Device Class Definition for HID 1.11" (section 6.2.2).
//! Only what drivers need to build and decode reports is kept: for every report (by
//! kind and id) the ordered list of data fields with their usage, bit offset and size.

/// Report direction / kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReportKind {
    Input,
    Output,
    Feature,
}

/// One data field (one report-count slot) of a report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Field {
    pub usage_page: u16,
    pub usage: u16,
    /// Bit offset from the first byte after the report id.
    pub bit_offset: u32,
    pub bit_size: u32,
}

/// All fields of one report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub kind: ReportKind,
    /// Report id (0 when the descriptor declares no report ids).
    pub id: u8,
    /// Innermost collection usages (page, usage) enclosing the report's first field.
    pub collections: Vec<(u16, u16)>,
    pub fields: Vec<Field>,
    /// Total report payload size in bits (padding included, report id excluded).
    pub bit_len: u32,
}

impl Report {
    /// Payload length in bytes, excluding the report-id byte.
    pub fn byte_len(&self) -> usize {
        self.bit_len.div_ceil(8) as usize
    }

    /// First field with `usage` on `page`.
    pub fn field(&self, page: u16, usage: u16) -> Option<Field> {
        self.fields
            .iter()
            .copied()
            .find(|f| f.usage_page == page && f.usage == usage)
    }

    /// Every field with `usage` on `page`, in report order.
    pub fn fields_with(&self, page: u16, usage: u16) -> Vec<Field> {
        self.fields
            .iter()
            .copied()
            .filter(|f| f.usage_page == page && f.usage == usage)
            .collect()
    }

    /// Whether any field has `usage` on `page`.
    pub fn has(&self, page: u16, usage: u16) -> bool {
        self.field(page, usage).is_some()
    }

    /// A zeroed report buffer: report id followed by the payload.
    pub fn new_buffer(&self) -> Vec<u8> {
        let mut buf = vec![0u8; 1 + self.byte_len()];
        buf[0] = self.id;
        buf
    }
}

/// Parsed report descriptor.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReportDescriptor {
    pub reports: Vec<Report>,
}

impl ReportDescriptor {
    /// Reports of `kind`.
    pub fn reports_of(&self, kind: ReportKind) -> impl Iterator<Item = &Report> {
        self.reports.iter().filter(move |r| r.kind == kind)
    }

    /// Largest report of `kind`, in bytes including the report-id byte.
    pub fn max_len(&self, kind: ReportKind) -> usize {
        self.reports_of(kind)
            .map(|r| 1 + r.byte_len())
            .max()
            .unwrap_or(0)
    }

    /// Whether this descriptor declares a report of `kind` with `id` and total length
    /// `byte_len` (including the report-id byte).
    pub fn declares(&self, kind: ReportKind, id: u8, byte_len: usize) -> bool {
        self.reports_of(kind)
            .any(|r| r.id == id && 1 + r.byte_len() == byte_len)
    }

    /// Parse raw descriptor bytes. Unknown items are skipped; malformed trailing
    /// bytes end the parse.
    pub fn parse(bytes: &[u8]) -> Self {
        Parser::default().run(bytes)
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct Globals {
    usage_page: u16,
    report_size: u32,
    report_count: u32,
    report_id: u8,
}

#[derive(Default)]
struct Parser {
    globals: Globals,
    stack: Vec<Globals>,
    usages: Vec<(u16, u16)>,
    usage_min: Option<(u16, u16)>,
    collections: Vec<(u16, u16)>,
    reports: Vec<Report>,
}

/// Cap on usage-range expansion, so a hostile descriptor cannot allocate unbounded memory.
const MAX_RANGE: u32 = 4096;

impl Parser {
    fn run(mut self, bytes: &[u8]) -> ReportDescriptor {
        let mut i = 0usize;
        while i < bytes.len() {
            let prefix = bytes[i];
            if prefix == 0xFE {
                // Long item: bDataSize, bLongItemTag, data.
                let Some(&size) = bytes.get(i + 1) else { break };
                i += 3 + size as usize;
                continue;
            }
            let size = match prefix & 0x03 {
                3 => 4,
                n => n as usize,
            };
            let Some(data) = bytes.get(i + 1..i + 1 + size) else {
                break;
            };
            let mut value = 0u32;
            for (k, b) in data.iter().enumerate() {
                value |= u32::from(*b) << (8 * k);
            }
            let item_type = (prefix >> 2) & 0x03;
            let tag = prefix >> 4;
            match item_type {
                0 => self.main(tag, value),
                1 => self.global(tag, value),
                2 => self.local(tag, value, size),
                _ => {}
            }
            i += 1 + size;
        }
        ReportDescriptor {
            reports: self.reports,
        }
    }

    fn global(&mut self, tag: u8, value: u32) {
        match tag {
            0x0 => self.globals.usage_page = value as u16,
            0x7 => self.globals.report_size = value,
            0x8 => self.globals.report_id = value as u8,
            0x9 => self.globals.report_count = value,
            0xA => self.stack.push(self.globals),
            0xB => {
                if let Some(g) = self.stack.pop() {
                    self.globals = g;
                }
            }
            _ => {}
        }
    }

    fn full_usage(&self, value: u32, size: usize) -> (u16, u16) {
        if size == 4 {
            ((value >> 16) as u16, value as u16)
        } else {
            (self.globals.usage_page, value as u16)
        }
    }

    fn local(&mut self, tag: u8, value: u32, size: usize) {
        match tag {
            0x0 => {
                let u = self.full_usage(value, size);
                self.usages.push(u);
            }
            0x1 => self.usage_min = Some(self.full_usage(value, size)),
            0x2 => {
                let (page, max) = self.full_usage(value, size);
                if let Some((min_page, min)) = self.usage_min.take() {
                    let page = if size == 4 { page } else { min_page };
                    let end = u32::from(max).min(u32::from(min) + MAX_RANGE);
                    for u in u32::from(min)..=end {
                        self.usages.push((page, u as u16));
                    }
                }
            }
            _ => {}
        }
    }

    fn clear_locals(&mut self) {
        self.usages.clear();
        self.usage_min = None;
    }

    fn main(&mut self, tag: u8, value: u32) {
        match tag {
            0x8 => self.data(ReportKind::Input, value),
            0x9 => self.data(ReportKind::Output, value),
            0xB => self.data(ReportKind::Feature, value),
            0xA => {
                let usage = self
                    .usages
                    .first()
                    .copied()
                    .unwrap_or((self.globals.usage_page, 0));
                self.collections.push(usage);
            }
            0xC => {
                self.collections.pop();
            }
            _ => {}
        }
        self.clear_locals();
    }

    fn data(&mut self, kind: ReportKind, flags: u32) {
        let g = self.globals;
        let constant = flags & 0x01 != 0;
        let index = match self
            .reports
            .iter()
            .position(|r| r.kind == kind && r.id == g.report_id)
        {
            Some(i) => i,
            None => {
                self.reports.push(Report {
                    kind,
                    id: g.report_id,
                    collections: self.collections.clone(),
                    fields: Vec::new(),
                    bit_len: 0,
                });
                self.reports.len() - 1
            }
        };
        let report = &mut self.reports[index];
        let count = g.report_count.min(MAX_RANGE * 4);
        for slot in 0..count {
            let bit_offset = report.bit_len + slot * g.report_size;
            if constant || self.usages.is_empty() {
                continue;
            }
            let (usage_page, usage) = self
                .usages
                .get(slot as usize)
                .or_else(|| self.usages.last())
                .copied()
                .unwrap_or_default();
            report.fields.push(Field {
                usage_page,
                usage,
                bit_offset,
                bit_size: g.report_size,
            });
        }
        report.bit_len += count * g.report_size;
    }
}

/// Read an unsigned field value (up to 32 bits) from a report payload (report id excluded).
pub fn read_field(payload: &[u8], field: Field) -> u32 {
    let mut value = 0u64;
    let size = field.bit_size.min(32);
    for bit in 0..size {
        let pos = field.bit_offset + bit;
        let byte = (pos / 8) as usize;
        let Some(b) = payload.get(byte) else { break };
        if (b >> (pos % 8)) & 1 == 1 {
            value |= 1 << bit;
        }
    }
    value as u32
}

/// Write an unsigned field value (truncated to the field size) into a report payload.
pub fn write_field(payload: &mut [u8], field: Field, value: u32) {
    let size = field.bit_size.min(32);
    for bit in 0..size {
        let pos = field.bit_offset + bit;
        let byte = (pos / 8) as usize;
        let Some(b) = payload.get_mut(byte) else {
            break;
        };
        let mask = 1u8 << (pos % 8);
        if (value >> bit) & 1 == 1 {
            *b |= mask;
        } else {
            *b &= !mask;
        }
    }
}
