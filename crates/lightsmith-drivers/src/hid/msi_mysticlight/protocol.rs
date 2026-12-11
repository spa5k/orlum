// SPDX-License-Identifier: GPL-3.0-or-later
// Ported from OpenRGB: Controllers/MSIMotherboardController/MSIMotherboardCommon.h @ efb0857028a05ed28ad186a5c0ca322935bc89e9 (upstream GPL-2.0-or-later)
// Ported from OpenRGB: Controllers/MSIMotherboardController/MSIMotherboard761Controller/MSIMotherboard761Controller.cpp @ efb0857028a05ed28ad186a5c0ca322935bc89e9 (upstream GPL-2.0-or-later)
// Upstream authors: Adam Honse (06 Mar 2021, MSIMotherboardCommon.h); rom4ster (11 Jun 2025,
// MSIMotherboard761Controller.cpp, direct mode based on the SignalRGB project). Part of the OpenRGB project.
//! Wire layout of the MSI Mystic Light "761" protocol variant (PID `0x0076`).
//!
//! Two feature reports are used, sizes taken from the controller's report descriptor:
//!
//! - `0x50` setup report, 290 bytes: report id, 18 rows of 16 bytes (one per header, in
//!   [`SETUP_ROWS`] order) and one trailing byte. Row byte 16 is the header's LED count.
//!   It can be read back with GET_FEATURE, so writes are built from that shadow copy.
//! - `0x51` per-LED report, 727 bytes: `[0x51, 0x09, hdr0, hdr1, 0, 0, count, rgb * 240]`.
//!   It cannot be read back (GET 0x51 answers with the 0x50 report), so it is always
//!   built from upstream's header constants, the zone's LED count and colour data.
//!
//! The legacy 112/162/185-byte variants use feature report `0x52`; they are only
//! recognised here (to publish them as `unsupported`), never driven.

use lightsmith_core::{Error, Result, Rgb};

use crate::hid::descriptor::{ReportDescriptor, ReportKind};

/// Setup report id.
pub const SETUP_REPORT_ID: u8 = 0x50;
/// Setup report length including the report id.
pub const SETUP_LEN: usize = 290;
/// Bytes per setup row.
pub const ROW_LEN: usize = 16;
/// Number of rows in the setup report.
pub const ROW_COUNT: usize = 18;
/// Trailing byte after the rows. Upstream always sends 0; by analogy with the `save_data`
/// byte that ends the 112/162/185 reports it is treated as a save flag and forced to 0.
pub const SAVE_BYTE: usize = SETUP_LEN - 1;

/// Per-LED report id.
pub const PER_LED_REPORT_ID: u8 = 0x51;
/// Per-LED report length including the report id.
pub const PER_LED_LEN: usize = 727;
/// Most LEDs one per-LED report carries.
pub const MAX_LEDS: usize = 240;
const PER_LED_HEADER: usize = 7;

/// Legacy report id used by the 112/162/185-byte variants.
pub const LEGACY_REPORT_ID: u8 = 0x52;

/// Setup rows in report order (upstream `setup_map`).
pub const SETUP_ROWS: [&str; ROW_COUNT] = [
    "JARGB 1",
    "JARGB 2",
    "JARGB 3",
    "JAF",
    "JPIPE 1",
    "JPIPE 2",
    "JPIPE 3",
    "JPIPE 4",
    "JPIPE 5",
    "JRGB 1",
    "JRGB 2",
    "Onboard 1",
    "Onboard 2",
    "Onboard 3",
    "Onboard 4",
    "Onboard 5",
    "Onboard 6",
    "Select all",
];

/// Row bytes 1..=15 upstream sends for an always-active header (JARGB 1-3, JAF) before
/// streaming per-LED data. Byte 16 (the LED count) is set separately.
pub const DIRECT_ROW_TEMPLATE: [u8; ROW_LEN - 1] = [
    0x09, 0xFF, 0x00, 0x00, 0x00, 0xFF, 0x00, 0x00, 0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0x03, 0x15,
];

/// A header that per-LED reports can address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Header {
    /// Zone name exposed by the driver.
    pub name: &'static str,
    /// Row index in the setup report.
    pub row: usize,
    /// Per-LED report `hdr0` (0x04 ARGB, 0x08 JAF, 0x06 LED).
    pub hdr0: u8,
    /// Per-LED report `hdr1` (ARGB header number).
    pub hdr1: u8,
}

/// JAF, JARGB 1, JARGB 2, JARGB 3 (upstream `zone_set1`, upstream zone order).
pub const ZONE_SET1: [Header; 4] = [
    Header {
        name: "JAF",
        row: 3,
        hdr0: 0x08,
        hdr1: 0x00,
    },
    Header {
        name: "JARGB 1",
        row: 0,
        hdr0: 0x04,
        hdr1: 0x00,
    },
    Header {
        name: "JARGB 2",
        row: 1,
        hdr0: 0x04,
        hdr1: 0x01,
    },
    Header {
        name: "JARGB 3",
        row: 2,
        hdr0: 0x04,
        hdr1: 0x02,
    },
];

/// Protocol variant found in the controller's report descriptor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Variant {
    /// 0x50 setup (290 bytes) + 0x51 per-LED (727 bytes): implemented.
    V761,
    /// Legacy variant with a `0x52` feature report of this total length (112/162/185).
    Legacy(usize),
    /// Nothing recognisable.
    Unknown,
}

impl Variant {
    /// Pick the variant from the parsed report descriptor (read-only; no I/O).
    pub fn from_descriptor(desc: &ReportDescriptor) -> Self {
        let feature_len = |id: u8| {
            desc.reports_of(ReportKind::Feature)
                .find(|r| r.id == id)
                .map(|r| r.byte_len() + 1)
        };
        if let Some(len) = feature_len(LEGACY_REPORT_ID) {
            return Self::Legacy(len);
        }
        if feature_len(SETUP_REPORT_ID) == Some(SETUP_LEN)
            && feature_len(PER_LED_REPORT_ID) == Some(PER_LED_LEN)
        {
            return Self::V761;
        }
        Self::Unknown
    }

    /// Human-readable name.
    pub fn name(self) -> String {
        match self {
            Self::V761 => "761".into(),
            Self::Legacy(len) => format!("{len}-byte (report 0x52)"),
            Self::Unknown => "unknown".into(),
        }
    }
}

/// Fail with `device_io` (nothing sent) unless `buf` has report id `id` and exactly `len` bytes.
pub fn check_report(buf: &[u8], id: u8, len: usize) -> Result<()> {
    if buf.len() != len || buf.first() != Some(&id) {
        return Err(Error::device_io(format!(
            "refusing to send MSI Mystic Light report: expected id 0x{id:02x} with {len} bytes, got id {} with {} bytes",
            buf.first()
                .map_or_else(|| "none".to_owned(), |b| format!("0x{b:02x}")),
            buf.len()
        )));
    }
    Ok(())
}

/// The `0x50` setup report, kept byte-for-byte as read from the controller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetupReport {
    bytes: Vec<u8>,
}

impl SetupReport {
    /// Parse a report read with GET_FEATURE. Rejects wrong ids, wrong lengths and LED
    /// counts above [`MAX_LEDS`] on the per-LED headers.
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        check_report(bytes, SETUP_REPORT_ID, SETUP_LEN).map_err(|_| {
            Error::device_io(format!(
                "MSI Mystic Light setup report has id {:?} and {} bytes, expected 0x50 and {SETUP_LEN}",
                bytes.first(),
                bytes.len()
            ))
        })?;
        let report = Self {
            bytes: bytes.to_vec(),
        };
        for h in ZONE_SET1 {
            let n = usize::from(report.led_count(h.row));
            if n > MAX_LEDS {
                return Err(Error::device_io(format!(
                    "MSI Mystic Light setup report gives {} {n} LEDs (max {MAX_LEDS})",
                    h.name
                )));
            }
        }
        Ok(report)
    }

    /// The report exactly as parsed (or last modified).
    pub fn serialize(&self) -> Vec<u8> {
        self.bytes.clone()
    }

    fn offset(row: usize, byte: usize) -> usize {
        debug_assert!(row < ROW_COUNT && (1..=ROW_LEN).contains(&byte));
        row * ROW_LEN + byte
    }

    /// Row bytes 1..=16.
    pub fn row(&self, row: usize) -> &[u8] {
        let start = Self::offset(row, 1);
        &self.bytes[start..start + ROW_LEN]
    }

    /// LED count (row byte 16).
    pub fn led_count(&self, row: usize) -> u8 {
        self.bytes[Self::offset(row, ROW_LEN)]
    }

    /// Set the LED count (row byte 16).
    pub fn set_led_count(&mut self, row: usize, count: u8) {
        self.bytes[Self::offset(row, ROW_LEN)] = count;
    }

    /// Put row bytes 1..=15 into the per-LED (direct) configuration upstream uses.
    pub fn apply_direct_template(&mut self, row: usize) {
        let start = Self::offset(row, 1);
        self.bytes[start..start + DIRECT_ROW_TEMPLATE.len()].copy_from_slice(&DIRECT_ROW_TEMPLATE);
    }

    /// Value of the trailing (presumed save) byte.
    pub fn save_byte(&self) -> u8 {
        self.bytes[SAVE_BYTE]
    }

    /// Buffer to send: this report with the save byte forced to 0, id and length checked.
    pub fn to_write(&self) -> Result<Vec<u8>> {
        let mut buf = self.bytes.clone();
        if let Some(b) = buf.get_mut(SAVE_BYTE) {
            *b = 0;
        }
        check_report(&buf, SETUP_REPORT_ID, SETUP_LEN)?;
        Ok(buf)
    }

    /// One line per row for diagnostics (`mystic-probe`).
    pub fn describe(&self) -> Vec<String> {
        let mut out: Vec<String> = SETUP_ROWS
            .iter()
            .enumerate()
            .map(|(i, name)| {
                let row = self.row(i);
                let hex: Vec<String> = row[..ROW_LEN - 1]
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect();
                format!(
                    "row {i:2} {name:<10} cfg [{}] leds {}",
                    hex.join(" "),
                    row[ROW_LEN - 1]
                )
            })
            .collect();
        out.push(format!("trailing (save) byte: 0x{:02x}", self.save_byte()));
        out
    }
}

/// Build the `0x51` per-LED report for `header` with `colors` (at most [`MAX_LEDS`]).
pub fn per_led_report(header: Header, colors: &[Rgb]) -> Result<Vec<u8>> {
    if colors.len() > MAX_LEDS {
        return Err(Error::device_io(format!(
            "{} has {} LEDs, the per-LED report carries at most {MAX_LEDS}",
            header.name,
            colors.len()
        )));
    }
    let mut buf = vec![0u8; PER_LED_LEN];
    buf[0] = PER_LED_REPORT_ID;
    buf[1] = 0x09;
    buf[2] = header.hdr0;
    buf[3] = header.hdr1;
    // buf[4], buf[5]: always 0 upstream.
    buf[6] = colors.len() as u8;
    for (i, c) in colors.iter().enumerate() {
        let at = PER_LED_HEADER + i * 3;
        buf[at] = c.r;
        buf[at + 1] = c.g;
        buf[at + 2] = c.b;
    }
    check_report(&buf, PER_LED_REPORT_ID, PER_LED_LEN)?;
    Ok(buf)
}
