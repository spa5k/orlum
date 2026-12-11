// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (c) 2026 Lightsmith contributors
//! Distributed Display Protocol (DDP) packetizer for WLED UDP streaming.

use std::ops::Range;

use crate::Frame;

/// Standard DDP UDP port.
pub const DDP_PORT: u16 = 4048;

/// Fixed DDP v1 header length in bytes.
pub const DDP_HEADER_LEN: usize = 10;

/// Maximum DDP pixel payload per packet (480 RGB pixels = 1440 bytes).
pub const DDP_MAX_PAYLOAD: usize = 1440;

/// DDP v1 version flag (bits 7..6 = 01).
pub const DDP_FLAG_VER1: u8 = 0x40;

/// DDP push flag: set only on the final packet of a frame.
pub const DDP_FLAG_PUSH: u8 = 0x01;

/// DDP data type: 8-bit RGB (`00_001_011`).
pub const DDP_TYPE_RGB8: u8 = 0x0B;

/// DDP data type: 8-bit RGBW (`00_011_011`).
pub const DDP_TYPE_RGBW8: u8 = 0x1B;

/// DDP default output destination ID.
pub const DDP_DEST_DEFAULT: u8 = 1;

/// Stateful DDP packetizer that maintains the 4-bit sequence counter (`1..=15`).
#[derive(Debug, Default)]
pub struct DdpPacketizer {
    seq: u8,
}

impl DdpPacketizer {
    /// Create a new packetizer with sequence starting at 1 on the first packet.
    pub fn new() -> Self {
        Self { seq: 0 }
    }

    fn next_seq(&mut self) -> u8 {
        self.seq = if self.seq >= 15 { 1 } else { self.seq + 1 };
        self.seq
    }

    /// Encode `frame` into one or more DDP packets covering `total_leds` strip LEDs.
    ///
    /// Frame pixels are mapped into the strip buffer according to `zone_ranges` (in zone order).
    /// Any LEDs outside every zone remain black (all zeroes).
    pub fn packetize(
        &mut self,
        frame: Frame<'_>,
        total_leds: usize,
        zone_ranges: &[Range<usize>],
    ) -> Vec<Vec<u8>> {
        if total_leds == 0 {
            return Vec::new();
        }

        let (data_type, bpp) = match frame {
            Frame::Rgb(_) => (DDP_TYPE_RGB8, 3usize),
            Frame::Rgbw(_) => (DDP_TYPE_RGBW8, 4usize),
        };

        let mut strip_buf = vec![0u8; total_leds * bpp];
        let mut src_idx = 0usize;

        match frame {
            Frame::Rgb(pixels) => {
                for range in zone_ranges {
                    for led_idx in range.clone() {
                        if let Some(px) = pixels.get(src_idx) {
                            if led_idx < total_leds {
                                let base = led_idx * 3;
                                strip_buf[base] = px.r;
                                strip_buf[base + 1] = px.g;
                                strip_buf[base + 2] = px.b;
                            }
                            src_idx += 1;
                        }
                    }
                }
            }
            Frame::Rgbw(pixels) => {
                for range in zone_ranges {
                    for led_idx in range.clone() {
                        if let Some(px) = pixels.get(src_idx) {
                            if led_idx < total_leds {
                                let base = led_idx * 4;
                                strip_buf[base] = px.r;
                                strip_buf[base + 1] = px.g;
                                strip_buf[base + 2] = px.b;
                                strip_buf[base + 3] = px.w;
                            }
                            src_idx += 1;
                        }
                    }
                }
            }
        }

        let chunk_count = strip_buf.len().div_ceil(DDP_MAX_PAYLOAD);
        let mut packets = Vec::with_capacity(chunk_count);

        for (idx, chunk) in strip_buf.chunks(DDP_MAX_PAYLOAD).enumerate() {
            let is_last = idx + 1 == chunk_count;
            let flags = if is_last {
                DDP_FLAG_VER1 | DDP_FLAG_PUSH
            } else {
                DDP_FLAG_VER1
            };
            let seq = self.next_seq();
            let offset = (idx * DDP_MAX_PAYLOAD) as u32;
            let len = chunk.len() as u16;

            let mut pkt = Vec::with_capacity(DDP_HEADER_LEN + chunk.len());
            pkt.push(flags);
            pkt.push(seq);
            pkt.push(data_type);
            pkt.push(DDP_DEST_DEFAULT);
            pkt.extend_from_slice(&offset.to_be_bytes());
            pkt.extend_from_slice(&len.to_be_bytes());
            pkt.extend_from_slice(chunk);
            packets.push(pkt);
        }

        packets
    }
}
