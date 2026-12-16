// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! OpenRGB SDK wire format: packet header, packet ids, request builders and a strict,
//! bounds-checked parser of the controller data block for protocol versions 0 to 5.
//!
//! Written from the OpenRGB SDK protocol documentation (`Documentation/OpenRGBSDK.md` in the
//! OpenRGB repository); field order cross-checked against OpenRGB's `RGBController.cpp`
//! (GPL-2.0-or-later), from which no code was copied. Everything here is pure and portable.

use orlum_core::{Error, Result};

/// Packet magic, "ORGB".
pub(crate) const MAGIC: [u8; 4] = *b"ORGB";
/// Size of [`Header`] on the wire.
pub(crate) const HEADER_LEN: usize = 16;
/// Highest protocol version this client speaks.
pub(crate) const PROTOCOL_VERSION: u32 = 5;
/// Default OpenRGB SDK server port ("ORGB" on a phone keypad).
pub(crate) const DEFAULT_PORT: u16 = 6742;
/// Largest packet payload accepted from a server (controller data of big keyboards is
/// tens of kilobytes).
pub(crate) const MAX_PAYLOAD: u32 = 4 * 1024 * 1024;
/// Largest controller count accepted from a server.
pub(crate) const MAX_CONTROLLERS: u32 = 256;
/// Largest matrix map (cells) accepted in one zone.
pub(crate) const MAX_MATRIX_CELLS: usize = 65_536;

/// Packet ids used by this client (`NET_PACKET_ID_*`).
pub(crate) mod id {
    pub(crate) const REQUEST_CONTROLLER_COUNT: u32 = 0;
    pub(crate) const REQUEST_CONTROLLER_DATA: u32 = 1;
    pub(crate) const REQUEST_PROTOCOL_VERSION: u32 = 40;
    pub(crate) const SET_CLIENT_NAME: u32 = 50;
    pub(crate) const DEVICE_LIST_UPDATED: u32 = 100;
    pub(crate) const RGBCONTROLLER_UPDATELEDS: u32 = 1050;
    pub(crate) const RGBCONTROLLER_SETCUSTOMMODE: u32 = 1100;
}

/// Zone types (`zone_type`).
pub(crate) mod zone_type {
    pub(crate) const SINGLE: i32 = 0;
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "protocol table: linear zones need no special handling"
        )
    )]
    pub(crate) const LINEAR: i32 = 1;
    pub(crate) const MATRIX: i32 = 2;
}

/// Matrix map cell value meaning "no LED".
pub(crate) const MATRIX_NO_LED: u32 = 0xFFFF_FFFF;

/// Packet header (all fields little-endian).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Header {
    /// Controller index the packet targets (0 when not controller-specific).
    pub dev_id: u32,
    /// Packet id, see [`id`].
    pub packet_id: u32,
    /// Payload size in bytes.
    pub size: u32,
}

impl Header {
    /// Encode to the 16 wire bytes.
    pub(crate) fn encode(&self) -> [u8; HEADER_LEN] {
        let mut out = [0u8; HEADER_LEN];
        out[..4].copy_from_slice(&MAGIC);
        out[4..8].copy_from_slice(&self.dev_id.to_le_bytes());
        out[8..12].copy_from_slice(&self.packet_id.to_le_bytes());
        out[12..16].copy_from_slice(&self.size.to_le_bytes());
        out
    }

    /// Decode and check the magic and the payload size cap.
    pub(crate) fn decode(bytes: &[u8; HEADER_LEN]) -> Result<Self> {
        if bytes[..4] != MAGIC {
            return Err(Error::device_io(
                "OpenRGB server sent a packet without the ORGB magic",
            ));
        }
        let word =
            |i: usize| u32::from_le_bytes([bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]);
        let h = Self {
            dev_id: word(4),
            packet_id: word(8),
            size: word(12),
        };
        if h.size > MAX_PAYLOAD {
            return Err(Error::device_io(format!(
                "OpenRGB packet {} announces {} bytes, more than the {MAX_PAYLOAD} byte limit",
                h.packet_id, h.size
            )));
        }
        Ok(h)
    }
}

/// Build a whole packet (header and payload).
pub(crate) fn packet(dev_id: u32, packet_id: u32, payload: &[u8]) -> Vec<u8> {
    let size = u32::try_from(payload.len()).unwrap_or(u32::MAX);
    let mut out = Vec::with_capacity(HEADER_LEN + payload.len());
    out.extend_from_slice(
        &Header {
            dev_id,
            packet_id,
            size,
        }
        .encode(),
    );
    out.extend_from_slice(payload);
    out
}

/// `REQUEST_CONTROLLER_COUNT` (no payload).
pub(crate) fn request_controller_count() -> Vec<u8> {
    packet(0, id::REQUEST_CONTROLLER_COUNT, &[])
}

/// `REQUEST_CONTROLLER_DATA` for controller `index` at the negotiated `version` (no payload
/// for protocol 0).
pub(crate) fn request_controller_data(index: u32, version: u32) -> Vec<u8> {
    if version == 0 {
        packet(index, id::REQUEST_CONTROLLER_DATA, &[])
    } else {
        packet(index, id::REQUEST_CONTROLLER_DATA, &version.to_le_bytes())
    }
}

/// `REQUEST_PROTOCOL_VERSION` carrying the client's highest version.
pub(crate) fn request_protocol_version(ours: u32) -> Vec<u8> {
    packet(0, id::REQUEST_PROTOCOL_VERSION, &ours.to_le_bytes())
}

/// `SET_CLIENT_NAME` with a NUL-terminated name.
pub(crate) fn set_client_name(name: &str) -> Vec<u8> {
    let mut payload = Vec::with_capacity(name.len() + 1);
    payload.extend(name.bytes().filter(|&b| b != 0));
    payload.push(0);
    packet(0, id::SET_CLIENT_NAME, &payload)
}

/// `RGBCONTROLLER_SETCUSTOMMODE` (no payload): switch controller `index` to direct control.
pub(crate) fn set_custom_mode(index: u32) -> Vec<u8> {
    packet(index, id::RGBCONTROLLER_SETCUSTOMMODE, &[])
}

/// `RGBCONTROLLER_UPDATELEDS`: `data_size` (whole payload, u32), `num_colors` (u16), then
/// one `r, g, b, 0` colour per LED.
pub(crate) fn update_leds(index: u32, colors: &[[u8; 3]]) -> Result<Vec<u8>> {
    let n = u16::try_from(colors.len()).map_err(|_| {
        Error::invalid_params(format!(
            "OpenRGB frames hold at most {} colours, got {}",
            u16::MAX,
            colors.len()
        ))
    })?;
    let size = 4 + 2 + 4 * colors.len();
    let mut payload = Vec::with_capacity(size);
    payload.extend_from_slice(&(size as u32).to_le_bytes());
    payload.extend_from_slice(&n.to_le_bytes());
    for c in colors {
        payload.extend_from_slice(&[c[0], c[1], c[2], 0]);
    }
    Ok(packet(index, id::RGBCONTROLLER_UPDATELEDS, &payload))
}

/// One hardware mode of a controller.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ModeData {
    pub name: String,
    pub value: i32,
    pub flags: u32,
    pub speed_min: u32,
    pub speed_max: u32,
    /// Protocol 3+.
    pub brightness_min: u32,
    /// Protocol 3+.
    pub brightness_max: u32,
    pub colors_min: u32,
    pub colors_max: u32,
    pub speed: u32,
    /// Protocol 3+.
    pub brightness: u32,
    pub direction: u32,
    pub color_mode: u32,
    pub colors: Vec<[u8; 3]>,
}

/// Zone matrix map: `height` rows of `width` cells, row-major; each cell is a zone-relative
/// LED index or [`MATRIX_NO_LED`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MatrixData {
    pub height: u32,
    pub width: u32,
    pub cells: Vec<u32>,
}

/// Zone segment (protocol 4+).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SegmentData {
    pub name: String,
    pub segment_type: i32,
    pub start_idx: u32,
    pub leds_count: u32,
}

/// One zone of a controller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ZoneData {
    pub name: String,
    pub zone_type: i32,
    pub leds_min: u32,
    pub leds_max: u32,
    pub leds_count: u32,
    pub matrix: Option<MatrixData>,
    /// Protocol 4+.
    pub segments: Vec<SegmentData>,
    /// Protocol 5+.
    pub flags: u32,
}

/// One LED of a controller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LedData {
    pub name: String,
    pub value: u32,
}

/// A parsed controller data block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ControllerData {
    /// OpenRGB device type (`device_type` enum).
    pub device_type: i32,
    pub name: String,
    /// Protocol 1+ (empty below).
    pub vendor: String,
    pub description: String,
    pub version: String,
    pub serial: String,
    pub location: String,
    pub active_mode: i32,
    pub modes: Vec<ModeData>,
    pub zones: Vec<ZoneData>,
    pub leds: Vec<LedData>,
    /// Current colours, `r, g, b` (the fourth wire byte is dropped).
    pub colors: Vec<[u8; 3]>,
    /// Protocol 5+: alternate LED names.
    pub led_alt_names: Vec<String>,
    /// Protocol 5+: controller flags.
    pub flags: u32,
}

struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize, what: &str) -> Result<&'a [u8]> {
        let end = self.pos.checked_add(n).filter(|&e| e <= self.buf.len());
        let Some(end) = end else {
            return Err(Error::device_io(format!(
                "OpenRGB controller data is truncated: {what} needs {n} bytes at offset {} of {}",
                self.pos,
                self.buf.len()
            )));
        };
        let s = &self.buf[self.pos..end];
        self.pos = end;
        Ok(s)
    }

    fn u16(&mut self, what: &str) -> Result<u16> {
        let b = self.take(2, what)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    fn u32(&mut self, what: &str) -> Result<u32> {
        let b = self.take(4, what)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn i32(&mut self, what: &str) -> Result<i32> {
        let b = self.take(4, what)?;
        Ok(i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    /// `u16` length (including the NUL) followed by that many bytes.
    fn string(&mut self, what: &str) -> Result<String> {
        let len = usize::from(self.u16(what)?);
        let raw = self.take(len, what)?;
        let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
        Ok(String::from_utf8_lossy(&raw[..end]).into_owned())
    }

    /// `u16` count followed by `count` RGBColor words.
    fn colors(&mut self, what: &str) -> Result<Vec<[u8; 3]>> {
        let n = usize::from(self.u16(what)?);
        let raw = self.take(n * 4, what)?;
        Ok(raw
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| [c[0], c[1], c[2]])
            .collect())
    }

    fn remaining(&self) -> usize {
        self.buf.len() - self.pos
    }
}

/// Parse a `REQUEST_CONTROLLER_DATA` reply payload (starting with its `data_size` word) that
/// was requested at protocol `version` (0 to [`PROTOCOL_VERSION`]).
pub(crate) fn parse_controller_data(payload: &[u8], version: u32) -> Result<ControllerData> {
    if version > PROTOCOL_VERSION {
        return Err(Error::internal(format!(
            "OpenRGB protocol version {version} is above the supported {PROTOCOL_VERSION}"
        )));
    }
    let mut r = Reader {
        buf: payload,
        pos: 0,
    };
    let data_size = r.u32("data_size")?;
    if data_size as usize > payload.len() {
        return Err(Error::device_io(format!(
            "OpenRGB controller data announces {data_size} bytes but the packet holds {}",
            payload.len()
        )));
    }

    let device_type = r.i32("type")?;
    let name = r.string("name")?;
    let vendor = if version >= 1 {
        r.string("vendor")?
    } else {
        String::new()
    };
    let description = r.string("description")?;
    let fw_version = r.string("version")?;
    let serial = r.string("serial")?;
    let location = r.string("location")?;

    let num_modes = r.u16("num_modes")?;
    let active_mode = r.i32("active_mode")?;
    let mut modes = Vec::with_capacity(usize::from(num_modes).min(r.remaining() / 8));
    for _ in 0..num_modes {
        modes.push(parse_mode(&mut r, version)?);
    }

    let num_zones = r.u16("num_zones")?;
    let mut zones = Vec::with_capacity(usize::from(num_zones).min(r.remaining() / 8));
    for _ in 0..num_zones {
        zones.push(parse_zone(&mut r, version)?);
    }

    let num_leds = r.u16("num_leds")?;
    let mut leds = Vec::with_capacity(usize::from(num_leds).min(r.remaining() / 6));
    for _ in 0..num_leds {
        let name = r.string("led name")?;
        let value = r.u32("led value")?;
        leds.push(LedData { name, value });
    }

    let colors = r.colors("colors")?;

    let mut led_alt_names = Vec::new();
    let flags = if version >= 5 {
        let n = r.u16("num_led_alt_names")?;
        led_alt_names.reserve(usize::from(n).min(r.remaining() / 2));
        for _ in 0..n {
            led_alt_names.push(r.string("led alt name")?);
        }
        r.u32("flags")?
    } else {
        0
    };

    Ok(ControllerData {
        device_type,
        name,
        vendor,
        description,
        version: fw_version,
        serial,
        location,
        active_mode,
        modes,
        zones,
        leds,
        colors,
        led_alt_names,
        flags,
    })
}

fn parse_mode(r: &mut Reader<'_>, version: u32) -> Result<ModeData> {
    let mut m = ModeData {
        name: r.string("mode name")?,
        value: r.i32("mode value")?,
        flags: r.u32("mode flags")?,
        speed_min: r.u32("mode speed_min")?,
        speed_max: r.u32("mode speed_max")?,
        ..ModeData::default()
    };
    if version >= 3 {
        m.brightness_min = r.u32("mode brightness_min")?;
        m.brightness_max = r.u32("mode brightness_max")?;
    }
    m.colors_min = r.u32("mode colors_min")?;
    m.colors_max = r.u32("mode colors_max")?;
    m.speed = r.u32("mode speed")?;
    if version >= 3 {
        m.brightness = r.u32("mode brightness")?;
    }
    m.direction = r.u32("mode direction")?;
    m.color_mode = r.u32("mode color_mode")?;
    m.colors = r.colors("mode colors")?;
    Ok(m)
}

fn parse_zone(r: &mut Reader<'_>, version: u32) -> Result<ZoneData> {
    let name = r.string("zone name")?;
    let zone_type = r.i32("zone type")?;
    let leds_min = r.u32("zone leds_min")?;
    let leds_max = r.u32("zone leds_max")?;
    let leds_count = r.u32("zone leds_count")?;
    let matrix_len = usize::from(r.u16("zone matrix length")?);
    let matrix = if matrix_len > 0 {
        let height = r.u32("matrix height")?;
        let width = r.u32("matrix width")?;
        let cells = (height as usize)
            .checked_mul(width as usize)
            .filter(|&c| c <= MAX_MATRIX_CELLS)
            .ok_or_else(|| {
                Error::device_io(format!(
                    "OpenRGB zone '{name}' has an oversized {width}x{height} matrix map"
                ))
            })?;
        let raw = r.take(cells * 4, "matrix map")?;
        Some(MatrixData {
            height,
            width,
            cells: raw
                .as_chunks::<4>()
                .0
                .iter()
                .map(|c| u32::from_le_bytes(*c))
                .collect(),
        })
    } else {
        None
    };
    let mut segments = Vec::new();
    if version >= 4 {
        let n = r.u16("num_segments")?;
        segments.reserve(usize::from(n).min(r.remaining() / 14));
        for _ in 0..n {
            segments.push(SegmentData {
                name: r.string("segment name")?,
                segment_type: r.i32("segment type")?,
                start_idx: r.u32("segment start_idx")?,
                leds_count: r.u32("segment leds_count")?,
            });
        }
    }
    let flags = if version >= 5 {
        r.u32("zone flags")?
    } else {
        0
    };
    Ok(ZoneData {
        name,
        zone_type,
        leds_min,
        leds_max,
        leds_count,
        matrix,
        segments,
        flags,
    })
}

/// Test helpers: an encoder for controller data blocks, used by the parser tests and the
/// fake server.
#[cfg(test)]
pub(crate) mod build {
    use super::*;

    fn string(out: &mut Vec<u8>, s: &str) {
        out.extend_from_slice(&((s.len() + 1) as u16).to_le_bytes());
        out.extend_from_slice(s.as_bytes());
        out.push(0);
    }

    fn u16(out: &mut Vec<u8>, v: u16) {
        out.extend_from_slice(&v.to_le_bytes());
    }

    fn u32(out: &mut Vec<u8>, v: u32) {
        out.extend_from_slice(&v.to_le_bytes());
    }

    fn colors(out: &mut Vec<u8>, c: &[[u8; 3]]) {
        u16(out, c.len() as u16);
        for c in c {
            out.extend_from_slice(&[c[0], c[1], c[2], 0]);
        }
    }

    /// Encode `c` as a controller data reply payload at `version`.
    pub(crate) fn controller(c: &ControllerData, version: u32) -> Vec<u8> {
        let mut o = Vec::new();
        u32(&mut o, c.device_type as u32);
        string(&mut o, &c.name);
        if version >= 1 {
            string(&mut o, &c.vendor);
        }
        string(&mut o, &c.description);
        string(&mut o, &c.version);
        string(&mut o, &c.serial);
        string(&mut o, &c.location);
        u16(&mut o, c.modes.len() as u16);
        u32(&mut o, c.active_mode as u32);
        for m in &c.modes {
            string(&mut o, &m.name);
            u32(&mut o, m.value as u32);
            u32(&mut o, m.flags);
            u32(&mut o, m.speed_min);
            u32(&mut o, m.speed_max);
            if version >= 3 {
                u32(&mut o, m.brightness_min);
                u32(&mut o, m.brightness_max);
            }
            u32(&mut o, m.colors_min);
            u32(&mut o, m.colors_max);
            u32(&mut o, m.speed);
            if version >= 3 {
                u32(&mut o, m.brightness);
            }
            u32(&mut o, m.direction);
            u32(&mut o, m.color_mode);
            colors(&mut o, &m.colors);
        }
        u16(&mut o, c.zones.len() as u16);
        for z in &c.zones {
            string(&mut o, &z.name);
            u32(&mut o, z.zone_type as u32);
            u32(&mut o, z.leds_min);
            u32(&mut o, z.leds_max);
            u32(&mut o, z.leds_count);
            match &z.matrix {
                Some(m) => {
                    u16(&mut o, (8 + 4 * m.cells.len()) as u16);
                    u32(&mut o, m.height);
                    u32(&mut o, m.width);
                    for &cell in &m.cells {
                        u32(&mut o, cell);
                    }
                }
                None => u16(&mut o, 0),
            }
            if version >= 4 {
                u16(&mut o, z.segments.len() as u16);
                for s in &z.segments {
                    string(&mut o, &s.name);
                    u32(&mut o, s.segment_type as u32);
                    u32(&mut o, s.start_idx);
                    u32(&mut o, s.leds_count);
                }
            }
            if version >= 5 {
                u32(&mut o, z.flags);
            }
        }
        u16(&mut o, c.leds.len() as u16);
        for l in &c.leds {
            string(&mut o, &l.name);
            u32(&mut o, l.value);
        }
        colors(&mut o, &c.colors);
        if version >= 5 {
            u16(&mut o, c.led_alt_names.len() as u16);
            for n in &c.led_alt_names {
                string(&mut o, n);
            }
            u32(&mut o, c.flags);
        }
        let mut out = Vec::with_capacity(o.len() + 4);
        u32(&mut out, (o.len() + 4) as u32);
        out.extend_from_slice(&o);
        out
    }

    /// A controller with one direct mode, a single zone, a linear zone of `linear` LEDs and,
    /// when `matrix`, a 2x2 matrix zone with one empty cell.
    pub(crate) fn sample(name: &str, linear: u32, matrix: bool, version: u32) -> ControllerData {
        let mut zones = vec![
            ZoneData {
                name: "Logo".into(),
                zone_type: zone_type::SINGLE,
                leds_min: 1,
                leds_max: 1,
                leds_count: 1,
                matrix: None,
                segments: Vec::new(),
                flags: 0,
            },
            ZoneData {
                name: "Strip".into(),
                zone_type: zone_type::LINEAR,
                leds_min: 0,
                leds_max: 60,
                leds_count: linear,
                matrix: None,
                segments: if version >= 4 {
                    vec![SegmentData {
                        name: "Half".into(),
                        segment_type: zone_type::LINEAR,
                        start_idx: 0,
                        leds_count: linear / 2,
                    }]
                } else {
                    Vec::new()
                },
                flags: if version >= 5 { 3 } else { 0 },
            },
        ];
        if matrix {
            zones.push(ZoneData {
                name: "Keys".into(),
                zone_type: zone_type::MATRIX,
                leds_min: 3,
                leds_max: 3,
                leds_count: 3,
                matrix: Some(MatrixData {
                    height: 2,
                    width: 2,
                    cells: vec![0, 1, MATRIX_NO_LED, 2],
                }),
                segments: Vec::new(),
                flags: 0,
            });
        }
        let total: u32 = zones.iter().map(|z| z.leds_count).sum();
        ControllerData {
            device_type: 4,
            name: name.into(),
            vendor: if version >= 1 {
                "Acme".into()
            } else {
                String::new()
            },
            description: "Test controller".into(),
            version: "1.0".into(),
            serial: "SN1".into(),
            location: "HID: test".into(),
            active_mode: 0,
            modes: vec![ModeData {
                name: "Direct".into(),
                value: 0,
                flags: 0x20,
                speed_min: 1,
                speed_max: 5,
                brightness_min: 0,
                brightness_max: if version >= 3 { 100 } else { 0 },
                colors_min: 0,
                colors_max: 1,
                speed: 3,
                brightness: if version >= 3 { 100 } else { 0 },
                direction: 0,
                color_mode: 1,
                colors: vec![[1, 2, 3]],
            }],
            zones,
            leds: (0..total)
                .map(|i| LedData {
                    name: format!("LED {i}"),
                    value: i,
                })
                .collect(),
            colors: (0..total).map(|i| [i as u8, 0, 0]).collect(),
            led_alt_names: if version >= 5 {
                vec!["Alt".into()]
            } else {
                Vec::new()
            },
            flags: u32::from(version >= 5),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roundtrip(version: u32, matrix: bool) {
        let c = build::sample("Strip Controller", 4, matrix, version);
        let blob = build::controller(&c, version);
        let parsed = parse_controller_data(&blob, version).expect("parse");
        assert_eq!(parsed, c);
    }

    #[test]
    fn header_round_trip_and_bytes() {
        let p = packet(2, id::RGBCONTROLLER_SETCUSTOMMODE, &[]);
        assert_eq!(
            p,
            [
                b'O', b'R', b'G', b'B', 2, 0, 0, 0, 0x4C, 0x04, 0, 0, 0, 0, 0, 0
            ]
        );
        let h = Header::decode(p[..16].try_into().unwrap()).unwrap();
        assert_eq!(h.dev_id, 2);
        assert_eq!(h.packet_id, 1100);
        let mut bad = p;
        bad[0] = b'X';
        assert!(Header::decode(bad[..16].try_into().unwrap()).is_err());
        let huge = Header {
            dev_id: 0,
            packet_id: 1,
            size: MAX_PAYLOAD + 1,
        }
        .encode();
        assert!(Header::decode(&huge).is_err());
    }

    #[test]
    fn builders() {
        assert_eq!(request_controller_data(3, 0).len(), 16);
        let p = request_controller_data(3, 5);
        assert_eq!(&p[12..], &[4, 0, 0, 0, 5, 0, 0, 0]);
        let p = set_client_name("Orlum");
        assert_eq!(&p[16..], b"Orlum\0");
        let p = update_leds(1, &[[1, 2, 3], [4, 5, 6]]).unwrap();
        assert_eq!(
            &p[16..],
            &[14, 0, 0, 0, 2, 0, 1, 2, 3, 0, 4, 5, 6, 0],
            "data_size, count, then r g b 0 per colour"
        );
        assert_eq!(u32::from_le_bytes(p[12..16].try_into().unwrap()), 14);
    }

    #[test]
    fn parses_protocol_0() {
        roundtrip(0, false);
    }

    #[test]
    fn parses_protocol_3() {
        roundtrip(3, true);
    }

    #[test]
    fn parses_protocol_5() {
        roundtrip(5, true);
        let c = build::sample("x", 4, true, 5);
        let parsed = parse_controller_data(&build::controller(&c, 5), 5).unwrap();
        assert_eq!(parsed.zones[1].segments.len(), 1);
        assert_eq!(parsed.zones[1].flags, 3);
        assert_eq!(parsed.led_alt_names, vec!["Alt".to_owned()]);
        assert_eq!(parsed.flags, 1);
        assert_eq!(
            parsed.zones[2].matrix.as_ref().unwrap().cells[2],
            MATRIX_NO_LED
        );
    }

    #[test]
    fn version_mismatch_is_an_error_not_garbage() {
        // A v5 blob read as v0 runs off the rails; it must fail cleanly or parse, never panic.
        let blob = build::controller(&build::sample("x", 4, true, 5), 5);
        let _ = parse_controller_data(&blob, 0);
    }

    #[test]
    fn truncated_blob_is_device_io() {
        let blob = build::controller(&build::sample("x", 4, true, 5), 5);
        for cut in [0, 3, 4, 10, blob.len() / 2, blob.len() - 1] {
            let e = parse_controller_data(&blob[..cut], 5).expect_err("truncated");
            assert_eq!(e.code(), orlum_core::ErrorCode::DeviceIo, "cut at {cut}");
        }
    }

    #[test]
    fn oversized_counts_are_rejected() {
        // data_size larger than the packet.
        let mut blob = build::controller(&build::sample("x", 1, false, 1), 1);
        blob[..4].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(parse_controller_data(&blob, 1).is_err());
        // A string length running past the end.
        let mut blob = build::controller(&build::sample("x", 1, false, 1), 1);
        blob[8..10].copy_from_slice(&u16::MAX.to_le_bytes());
        assert!(parse_controller_data(&blob, 1).is_err());
    }

    #[test]
    fn huge_matrix_is_rejected() {
        let mut c = build::sample("x", 1, true, 5);
        if let Some(m) = c.zones[2].matrix.as_mut() {
            m.height = 0x1_0000;
            m.width = 0x1_0000;
        }
        let blob = build::controller(&c, 5);
        let e = parse_controller_data(&blob, 5).expect_err("oversized");
        assert!(e.message().contains("matrix"));
    }
}
