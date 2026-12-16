// SPDX-License-Identifier: GPL-3.0-or-later
// Ported from OpenRGB: Controllers/MSIMotherboardController/MSIMotherboardCommon.h @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Ported from OpenRGB: Controllers/MSIMotherboardController/MSIMotherboard112Controller/MSIMotherboard112Controller.cpp @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Ported from OpenRGB: Controllers/MSIMotherboardController/MSIMotherboard162Controller/MSIMotherboard162Controller.cpp @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Ported from OpenRGB: Controllers/MSIMotherboardController/MSIMotherboard185Controller/MSIMotherboard185Controller.cpp @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Upstream authors: Adam Honse (06 Mar 2021, MSIMotherboardCommon.h); thombo (17 Dec 2022,
// MSIMotherboard112Controller.cpp); T-bond (03 Apr 2020) and Adam Honse (06 Mar 2021),
// MSIMotherboard162Controller.cpp and MSIMotherboard185Controller.cpp. Part of the OpenRGB project.
//! Wire layout of the legacy MSI Mystic Light `0x52` feature report (112, 162 and 185 bytes).
//!
//! The whole lighting state is one feature report: report id `0x52`, 10-byte zone records
//! (11 bytes for the 185 variant's JRAINBOW and JCORSAIR records) and a final save byte. The
//! driver reads the report, edits the records of the zones it drives and writes it back with
//! the save byte forced to 0. A record set to a static colour gets: mode byte `1` (static),
//! colour 1 and colour 2 = the colour, speed/brightness byte `0x28` (brightness level 10,
//! speed 0, "sync JRGB" bit clear) and the "use custom colour" flag (bit 7 of the flags byte).
//! Every other byte is kept as read.
//!
//! Record offsets (protocol notes, family 1, and upstream `MSIMotherboardCommon.h`):
//!
//! | Variant | Records | Save byte |
//! | --- | --- | --- |
//! | 112 | JRGB1@1, JRAINBOW1@11, JCORSAIR@21, OUTERLL120@31, onboard 0-6 @41-101 | 111 |
//! | 162 | JRGB1@1, JRAINBOW1@11, JCORSAIR@21, OUTERLL120@31, onboard 0-10 @41-141, JRGB2@151 | 161 |
//! | 185 | JRGB1@1, JPIPE1@11, JPIPE2@21, JRAINBOW1@31, JRAINBOW2@42, JCORSAIR@53, OUTERLL120@64, onboard 0-9 @74-164, JRGB2@174 | 184 |
//!
//! Upstream mapping quirks kept as upstream has them: on 162 boards JRAINBOW 2 is the record of
//! onboard slot 10; on 185 boards with board id `>= 0x7D03` ("mixed mode") JRGB 2 is the
//! record of onboard slot 6 and onboard slot 6 moves to the OUTERLL120 record; on 185 boards
//! JRAINBOW 3 shares the JCORSAIR record and needs byte 9 of that record set to 4. Onboard
//! slot 0 is the "sync master" of the onboard LEDs; onboard LED `k` is slot `k + 1`.

use orlum_core::{Error, Result, Rgb};

use crate::hid::msi_mysticlight::protocol::check_report;

/// Feature report id of the legacy variants.
pub(crate) const REPORT_ID: u8 = 0x52;
/// Mode byte "static".
pub(crate) const MODE_STATIC: u8 = 1;
/// Speed/brightness byte for a static colour: brightness level 10 (`10 << 2`), speed 0, and
/// the "sync setting JRGB" bit (bit 7) clear.
pub(crate) const STATIC_SPEED_BRIGHTNESS: u8 = 10 << 2;
/// Flags byte bit 7: use the record's own colour (else rainbow).
pub(crate) const FLAG_CUSTOM_COLOR: u8 = 0x80;
/// Flags byte bit 0 (meaningful on the onboard sync master): onboard LEDs follow the master.
pub(crate) const FLAG_SYNC_ONBOARD: u8 = 0x01;
/// Flags byte bits 1-5 (on the onboard sync master): JRAINBOW1, JRAINBOW2, JCORSAIR, JPIPE1
/// and JPIPE2 follow the master.
pub(crate) const FLAG_SYNC_HEADERS: u8 = 0x3E;
/// Byte 9 of the JRAINBOW 3 record (upstream: "J_RAINBOW_3 zone needs padding of 4").
pub(crate) const JRAINBOW3_PADDING: u8 = 4;
/// Board ids from which a 185 board uses the "mixed mode" record mapping.
pub(crate) const MIXED_MODE_FROM: u16 = 0x7D03;

/// Report variant, chosen by the length of the `0x52` feature report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Layout {
    L112,
    L162,
    L185,
}

impl Layout {
    /// The variant whose report (report id included) is `len` bytes long.
    pub(crate) fn from_len(len: usize) -> Option<Self> {
        match len {
            112 => Some(Self::L112),
            162 => Some(Self::L162),
            185 => Some(Self::L185),
            _ => None,
        }
    }

    /// Report length including the report id.
    pub(crate) const fn report_len(self) -> usize {
        match self {
            Self::L112 => 112,
            Self::L162 => 162,
            Self::L185 => 185,
        }
    }

    /// Offset of the save-to-flash byte (the last byte).
    pub(crate) const fn save_offset(self) -> usize {
        self.report_len() - 1
    }

    /// Human-readable name ("112", "162", "185").
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::L112 => "112",
            Self::L162 => "162",
            Self::L185 => "185",
        }
    }

    /// Number of onboard records (slot 0, the sync master, included).
    pub(crate) const fn onboard_slots(self) -> usize {
        match self {
            Self::L112 => 7,
            Self::L162 => 11,
            Self::L185 => 10,
        }
    }

    /// Offset of onboard slot `slot`; `mixed` selects the 185 "mixed mode" mapping.
    pub(crate) fn onboard_record(self, slot: usize, mixed: bool) -> Option<usize> {
        if slot >= self.onboard_slots() {
            return None;
        }
        Some(match self {
            Self::L112 | Self::L162 => 41 + 10 * slot,
            Self::L185 if mixed && slot == 6 => 64,
            Self::L185 => 74 + 10 * slot,
        })
    }

    /// Offset of the record of header `area` (not [`Area::Onboard`]).
    pub(crate) fn header_record(self, area: Area, mixed: bool) -> Option<usize> {
        match (self, area) {
            (_, Area::JRgb1) => Some(1),
            (Self::L112 | Self::L162, Area::JRainbow1) => Some(11),
            (Self::L112 | Self::L162, Area::JCorsair) => Some(21),
            (Self::L162, Area::JRgb2) => Some(151),
            (Self::L162, Area::JRainbow2) => self.onboard_record(10, mixed),
            (Self::L185, Area::JRgb2) if mixed => self.onboard_record(6, false),
            (Self::L185, Area::JRgb2) => Some(174),
            (Self::L185, Area::JPipe1) => Some(11),
            (Self::L185, Area::JPipe2) => Some(21),
            (Self::L185, Area::JRainbow1) => Some(31),
            (Self::L185, Area::JRainbow2) => Some(42),
            (Self::L185, Area::JRainbow3 | Area::JCorsair) => Some(53),
            _ => None,
        }
    }
}

/// A lighting area of the board: a header or the onboard LEDs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Area {
    JRgb1,
    JRgb2,
    JRainbow1,
    JRainbow2,
    JRainbow3,
    JCorsair,
    JPipe1,
    JPipe2,
    Onboard,
}

impl Area {
    /// Zone name exposed by the driver.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::JRgb1 => "JRGB 1",
            Self::JRgb2 => "JRGB 2",
            Self::JRainbow1 => "JRAINBOW 1",
            Self::JRainbow2 => "JRAINBOW 2",
            Self::JRainbow3 => "JRAINBOW 3",
            Self::JCorsair => "JCORSAIR",
            Self::JPipe1 => "JPIPE 1",
            Self::JPipe2 => "JPIPE 2",
            Self::Onboard => "Onboard",
        }
    }
}

/// How a record is edited.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// 10/11-byte zone record: mode, colour, speed/brightness, colour 2, flags.
    Plain,
    /// Plain, plus byte 9 = [`JRAINBOW3_PADDING`].
    JRainbow3,
    /// The 185 variant's 11-byte JCORSAIR record: bytes 5-7 are the Corsair device quantity and
    /// padding, not colour 2, so they are kept.
    Corsair,
}

fn set_static(buf: &mut [u8], at: usize, c: Rgb, kind: Kind) {
    buf[at] = MODE_STATIC;
    buf[at + 1..at + 4].copy_from_slice(&c.to_array());
    buf[at + 4] = STATIC_SPEED_BRIGHTNESS;
    if kind != Kind::Corsair {
        buf[at + 5..at + 8].copy_from_slice(&c.to_array());
    }
    buf[at + 8] |= FLAG_CUSTOM_COLOR;
    if kind == Kind::JRainbow3 {
        buf[at + 9] = JRAINBOW3_PADDING;
    }
}

/// What the driver writes on one board: the areas it exposes (in zone order) and the number
/// of onboard LEDs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Board {
    pub layout: Layout,
    /// Board id (USB PID; on `0db0:0076` the 185 driver reads it from the serial number).
    pub id: u16,
    pub areas: &'static [Area],
    /// Onboard LEDs behind the sync master (upstream `numof_onboard_leds`).
    pub onboard_leds: usize,
}

impl Board {
    /// 185 "mixed mode" record mapping.
    pub(crate) fn mixed(&self) -> bool {
        self.layout == Layout::L185 && self.id >= MIXED_MODE_FROM
    }

    /// Whether the board has an onboard zone.
    pub(crate) fn has_onboard(&self) -> bool {
        self.areas.contains(&Area::Onboard)
    }

    /// LEDs of the zone for `area`: the onboard zone of the 112/162 variants is per-LED (one
    /// record per LED), everything else is one colour.
    pub(crate) fn zone_len(&self, area: Area) -> usize {
        if area == Area::Onboard && self.layout != Layout::L185 {
            self.onboard_leds
        } else {
            1
        }
    }

    /// Total LEDs of all zones (the frame length).
    pub(crate) fn led_count(&self) -> usize {
        self.areas.iter().map(|a| self.zone_len(*a)).sum()
    }

    /// Every record offset this board writes, in write order.
    #[cfg(test)]
    pub(crate) fn records(&self) -> Vec<usize> {
        let mixed = self.mixed();
        let mut out = Vec::new();
        for area in self.areas {
            if *area == Area::Onboard {
                out.extend(self.layout.onboard_record(0, mixed));
                out.extend(
                    (1..=self.onboard_leds).filter_map(|s| self.layout.onboard_record(s, mixed)),
                );
            } else {
                out.extend(self.layout.header_record(*area, mixed));
            }
        }
        out
    }
}

/// The `0x52` report as read from the controller, save byte forced to 0.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Report {
    layout: Layout,
    bytes: Vec<u8>,
}

impl Report {
    /// Parse a report read with GET_FEATURE. Upstream accepts the variant length or one byte
    /// more (some hidapi backends count an extra byte); the extra byte is dropped.
    pub(crate) fn parse(layout: Layout, buf: &[u8]) -> Result<Self> {
        let len = layout.report_len();
        if buf.first() != Some(&REPORT_ID) || !(len..=len + 1).contains(&buf.len()) {
            return Err(Error::device_io(format!(
                "MSI Mystic Light report 0x52 read back {} bytes with id {}, expected {len} bytes with id 0x52",
                buf.len(),
                buf.first()
                    .map_or_else(|| "none".to_owned(), |b| format!("0x{b:02x}"))
            )));
        }
        let mut bytes = buf[..len].to_vec();
        bytes[layout.save_offset()] = 0;
        Ok(Self { layout, bytes })
    }

    /// The report bytes (save byte 0).
    #[cfg(test)]
    pub(crate) fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// Buffer to send: save byte forced to 0, report id and length checked.
    pub(crate) fn to_write(&self) -> Result<Vec<u8>> {
        let mut buf = self.bytes.clone();
        buf[self.layout.save_offset()] = 0;
        check_report(&buf, REPORT_ID, self.layout.report_len())?;
        Ok(buf)
    }

    /// This report with every zone of `board` set to a static colour from `colors` (zone
    /// order, [`Board::led_count`] entries).
    pub(crate) fn with_colors(&self, board: &Board, colors: &[Rgb]) -> Result<Self> {
        if board.layout != self.layout {
            return Err(Error::internal(
                "MSI Mystic Light board layout does not match the report",
            ));
        }
        if colors.len() != board.led_count() {
            return Err(Error::invalid_params(format!(
                "MSI Mystic Light frame has {} colours, the board has {} LEDs",
                colors.len(),
                board.led_count()
            )));
        }
        let layout = self.layout;
        let mixed = board.mixed();
        let missing = || Error::internal("MSI Mystic Light board table names a missing record");
        let mut buf = self.bytes.clone();
        let master = layout.onboard_record(0, mixed).ok_or_else(missing)?;
        let mut next = 0;
        let mut master_from_header = None;
        for area in board.areas {
            let n = board.zone_len(*area);
            let zone = &colors[next..next + n];
            next += n;
            match area {
                Area::Onboard if layout == Layout::L185 => {
                    // One colour for the sync master and every onboard record (upstream
                    // static mode). The master's onboard sync bit is kept as read.
                    let c = zone[0];
                    set_static(&mut buf, master, c, Kind::Plain);
                    buf[master + 8] &= !FLAG_SYNC_HEADERS;
                    for slot in 1..=board.onboard_leds {
                        let at = layout.onboard_record(slot, mixed).ok_or_else(missing)?;
                        set_static(&mut buf, at, c, Kind::Plain);
                    }
                }
                Area::Onboard => {
                    // One record per onboard LED (LED k = slot k + 1); the master mirrors
                    // LED 0 and nothing follows it.
                    for (k, c) in zone.iter().enumerate() {
                        let at = layout.onboard_record(k + 1, mixed).ok_or_else(missing)?;
                        set_static(&mut buf, at, *c, Kind::Plain);
                    }
                    if let Some(c) = zone.first() {
                        set_static(&mut buf, master, *c, Kind::Plain);
                        buf[master + 8] &= !(FLAG_SYNC_ONBOARD | FLAG_SYNC_HEADERS);
                    }
                }
                header => {
                    let at = layout.header_record(*header, mixed).ok_or_else(missing)?;
                    let kind = match (layout, header) {
                        (Layout::L185, Area::JCorsair) => Kind::Corsair,
                        (Layout::L185, Area::JRainbow3) => Kind::JRainbow3,
                        _ => Kind::Plain,
                    };
                    set_static(&mut buf, at, zone[0], kind);
                    // 185 boards without onboard LEDs mirror JRGB/JPIPE into the master
                    // (upstream; the last such zone wins).
                    if layout == Layout::L185
                        && !board.has_onboard()
                        && matches!(
                            header,
                            Area::JRgb1 | Area::JRgb2 | Area::JPipe1 | Area::JPipe2
                        )
                    {
                        master_from_header = Some(zone[0]);
                    }
                }
            }
        }
        if let Some(c) = master_from_header {
            set_static(&mut buf, master, c, Kind::Plain);
            buf[master + 8] = (buf[master + 8] & !FLAG_SYNC_HEADERS) | FLAG_SYNC_ONBOARD;
        }
        buf[layout.save_offset()] = 0;
        Ok(Self { layout, bytes: buf })
    }
}
