// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
// Portions ported from sanshoku (https://github.com/ushineko/sanshoku), MIT licence, Copyright (c) 2026 ushineko
//! Known BY relay keyboard layouts and live `0x88` frame encoding (portable, no I/O).
//!
//! Each keyed LED slot is indexed as `slot = column * 6 + row` (with the F-row as row 0).
//! A live frame is transmitted as one `0x88` message:
//! - Mode 2 (`0x23 R G B`) when every LED in the frame shares one colour (including all-black
//!   for off).
//! - Mode 1 (`R G B count slot...` groups split into 14-byte packets) otherwise, omitting
//!   black keys because unnamed keys are darkened by the firmware.
//!
//! Because the receiver retains ~230 body bytes per message and a second message replaces
//! the first, frames are capped at [`MAX_FRAME_BODY_BYTES`] (228) body bytes and
//! [`MAX_FRAME_COLORS`] (37) distinct colours by deterministically merging the nearest
//! colour pairs.
//!
//! The F75 80-key slot table (`F75_KEYS`) and the deterministic nearest-colour reduction
//! algorithm are ported from `aula/frame.go` of sanshoku
//! (<https://github.com/ushineko/sanshoku>), used under the MIT licence:
//!
//! > Copyright (c) 2026 ushineko
//! >
//! > Permission is hereby granted, free of charge, to any person obtaining a copy of this
//! > software and associated documentation files (the "Software"), to deal in the Software
//! > without restriction, including without limitation the rights to use, copy, modify, merge,
//! > publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons
//! > to whom the Software is furnished to do so, subject to the following conditions:
//! >
//! > The above copyright notice and this permission notice shall be included in all copies or
//! > substantial portions of the Software.
//! >
//! > THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED,
//! > INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR
//! > PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE
//! > FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR
//! > OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
//! > DEALINGS IN THE SOFTWARE.

use orlum_core::{Error, Result, Rgb, Zone};

use super::packet::{REPORT_LEN, cmd, encode_packet, flags, split_message};

/// Model byte returned at reply byte 10 (body byte 5) of command `0x05` for the Aula F75
/// three-mode keyboard (`docs/protocols/aula.md`, sanshoku bench, OpenRGB #4232/#5166).
pub(crate) const MODEL_AULA_F75: u8 = 0xCD;

/// Number of rows in the BY/G5KB matrix addressing formula (`slot = col * 6 + row`).
pub(crate) const MATRIX_ROWS: usize = 6;
/// Number of columns occupied by the Aula F75 keyed slots (`0..=14`, max slot 89).
pub(crate) const F75_COLS: usize = 15;
/// Number of keyed LED slots on the Aula F75 US layout.
pub(crate) const F75_KEY_COUNT: usize = 80;

/// Largest body size in bytes that fits reliably in one `0x88` receiver message (measured
/// on a real Aula F75 receiver in sanshoku spec 019).
pub(crate) const MAX_FRAME_BODY_BYTES: usize = 228;
/// Group header overhead in mode-1 frames: `R, G, B, count`.
const GROUP_HEADER_LEN: usize = 4;
/// Maximum distinct non-black colours in one receiver frame: `(228 - 80) / 4 = 37`.
pub(crate) const MAX_FRAME_COLORS: usize =
    (MAX_FRAME_BODY_BYTES - F75_KEY_COUNT) / GROUP_HEADER_LEN;

/// One physical key LED slot in the BY/G5KB matrix (`slot = col * 6 + row`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct KeySlot {
    pub slot: u8,
    pub name: &'static str,
}

/// A known keyboard model with a verified key-slot layout.
#[derive(Debug, Clone, Copy)]
pub(crate) struct KeyboardModel {
    pub model_byte: u8,
    pub vendor: &'static str,
    pub name: &'static str,
    pub cols: usize,
    pub rows: usize,
    pub keys: &'static [KeySlot],
}

/// Aula F75 80-key slot table in ascending slot order (`slot = col * 6 + row`, F-row = row 0).
///
/// Source: sanshoku `aula/frame.go` (`f75Keys`), read from the F75's wired layer-0 key
/// matrix (`0x83`) and verified on hardware. Slots 75, 76 (ISO-only keys) and 84 (knob
/// press) have no key LED on the US board and are omitted.
pub(crate) const F75_KEYS: [KeySlot; F75_KEY_COUNT] = [
    // Col 0
    KeySlot {
        slot: 0,
        name: "Escape",
    },
    KeySlot { slot: 1, name: "`" },
    KeySlot {
        slot: 2,
        name: "Tab",
    },
    KeySlot {
        slot: 3,
        name: "Caps Lock",
    },
    KeySlot {
        slot: 4,
        name: "Left Shift",
    },
    KeySlot {
        slot: 5,
        name: "Left Control",
    },
    // Col 1
    KeySlot { slot: 7, name: "1" },
    KeySlot { slot: 8, name: "Q" },
    KeySlot { slot: 9, name: "A" },
    KeySlot {
        slot: 10,
        name: "Z",
    },
    KeySlot {
        slot: 11,
        name: "Left GUI",
    },
    // Col 2
    KeySlot {
        slot: 12,
        name: "F1",
    },
    KeySlot {
        slot: 13,
        name: "2",
    },
    KeySlot {
        slot: 14,
        name: "W",
    },
    KeySlot {
        slot: 15,
        name: "S",
    },
    KeySlot {
        slot: 16,
        name: "X",
    },
    KeySlot {
        slot: 17,
        name: "Left Alt",
    },
    // Col 3
    KeySlot {
        slot: 18,
        name: "F2",
    },
    KeySlot {
        slot: 19,
        name: "3",
    },
    KeySlot {
        slot: 20,
        name: "E",
    },
    KeySlot {
        slot: 21,
        name: "D",
    },
    KeySlot {
        slot: 22,
        name: "C",
    },
    // Col 4
    KeySlot {
        slot: 24,
        name: "F3",
    },
    KeySlot {
        slot: 25,
        name: "4",
    },
    KeySlot {
        slot: 26,
        name: "R",
    },
    KeySlot {
        slot: 27,
        name: "F",
    },
    KeySlot {
        slot: 28,
        name: "V",
    },
    // Col 5
    KeySlot {
        slot: 30,
        name: "F4",
    },
    KeySlot {
        slot: 31,
        name: "5",
    },
    KeySlot {
        slot: 32,
        name: "T",
    },
    KeySlot {
        slot: 33,
        name: "G",
    },
    KeySlot {
        slot: 34,
        name: "B",
    },
    KeySlot {
        slot: 35,
        name: "Space",
    },
    // Col 6
    KeySlot {
        slot: 36,
        name: "F5",
    },
    KeySlot {
        slot: 37,
        name: "6",
    },
    KeySlot {
        slot: 38,
        name: "Y",
    },
    KeySlot {
        slot: 39,
        name: "H",
    },
    KeySlot {
        slot: 40,
        name: "N",
    },
    // Col 7
    KeySlot {
        slot: 42,
        name: "F6",
    },
    KeySlot {
        slot: 43,
        name: "7",
    },
    KeySlot {
        slot: 44,
        name: "U",
    },
    KeySlot {
        slot: 45,
        name: "J",
    },
    KeySlot {
        slot: 46,
        name: "M",
    },
    // Col 8
    KeySlot {
        slot: 48,
        name: "F7",
    },
    KeySlot {
        slot: 49,
        name: "8",
    },
    KeySlot {
        slot: 50,
        name: "I",
    },
    KeySlot {
        slot: 51,
        name: "K",
    },
    KeySlot {
        slot: 52,
        name: ",",
    },
    KeySlot {
        slot: 53,
        name: "Fn",
    },
    // Col 9
    KeySlot {
        slot: 54,
        name: "F8",
    },
    KeySlot {
        slot: 55,
        name: "9",
    },
    KeySlot {
        slot: 56,
        name: "O",
    },
    KeySlot {
        slot: 57,
        name: "L",
    },
    KeySlot {
        slot: 58,
        name: ".",
    },
    KeySlot {
        slot: 59,
        name: "Right Control",
    },
    // Col 10
    KeySlot {
        slot: 60,
        name: "F9",
    },
    KeySlot {
        slot: 61,
        name: "0",
    },
    KeySlot {
        slot: 62,
        name: "P",
    },
    KeySlot {
        slot: 63,
        name: ";",
    },
    KeySlot {
        slot: 64,
        name: "/",
    },
    // Col 11
    KeySlot {
        slot: 66,
        name: "F10",
    },
    KeySlot {
        slot: 67,
        name: "-",
    },
    KeySlot {
        slot: 68,
        name: "[",
    },
    KeySlot {
        slot: 69,
        name: "'",
    },
    KeySlot {
        slot: 70,
        name: "Right Shift",
    },
    // Col 12
    KeySlot {
        slot: 72,
        name: "F11",
    },
    KeySlot {
        slot: 73,
        name: "=",
    },
    KeySlot {
        slot: 74,
        name: "]",
    },
    KeySlot {
        slot: 77,
        name: "Left",
    },
    // Col 13
    KeySlot {
        slot: 78,
        name: "F12",
    },
    KeySlot {
        slot: 79,
        name: "Backspace",
    },
    KeySlot {
        slot: 80,
        name: "\\",
    },
    KeySlot {
        slot: 81,
        name: "Enter",
    },
    KeySlot {
        slot: 82,
        name: "Up",
    },
    KeySlot {
        slot: 83,
        name: "Down",
    },
    // Col 14
    KeySlot {
        slot: 85,
        name: "Delete",
    },
    KeySlot {
        slot: 86,
        name: "Page Up",
    },
    KeySlot {
        slot: 87,
        name: "Page Down",
    },
    KeySlot {
        slot: 88,
        name: "End",
    },
    KeySlot {
        slot: 89,
        name: "Right",
    },
];

// Compile-time invariants: F75_KEYS is strictly ascending and fits inside 15x6.
const _: () = {
    let mut i = 0;
    while i < F75_KEYS.len() {
        assert!((F75_KEYS[i].slot as usize) < F75_COLS * MATRIX_ROWS);
        if i > 0 {
            assert!(F75_KEYS[i - 1].slot < F75_KEYS[i].slot);
        }
        i += 1;
    }
};

/// Known BY relay keyboard models with verified key-slot layouts.
pub(crate) const KNOWN_MODELS: &[KeyboardModel] = &[
    // Aula F75 three-mode (docs/protocols/aula.md, sanshoku bench 2026-10).
    KeyboardModel {
        model_byte: MODEL_AULA_F75,
        vendor: "Aula",
        name: "Aula F75",
        cols: F75_COLS,
        rows: MATRIX_ROWS,
        keys: &F75_KEYS,
    },
];

/// Layout assumed when a keyboard on the receiver answers the battery query but not the
/// model query: the Aula F75 three-mode, the keyboard `3554:fa09` with a 20-byte report
/// `0x13` collection is matched for (`docs/protocols/aula.md`).
pub(crate) fn receiver_default_model() -> &'static KeyboardModel {
    &KNOWN_MODELS[0]
}

/// Look up a keyboard model with a known layout by its command `0x05` model byte.
pub(crate) fn lookup_model(model_byte: u8) -> Option<&'static KeyboardModel> {
    KNOWN_MODELS.iter().find(|m| m.model_byte == model_byte)
}

/// Build the single keyboard matrix [`Zone`] for `model`.
///
/// LED indices `0..model.keys.len()` follow `model.keys` order (ascending slot), and each
/// key is mapped into the row-major `cols x rows` cell grid at `(slot / rows, slot % rows)`.
pub(crate) fn build_zone(model: &KeyboardModel) -> Result<Zone> {
    let mut cells = vec![None; model.cols * model.rows];
    let mut names = Vec::with_capacity(model.keys.len());
    for (led_idx, key) in model.keys.iter().enumerate() {
        let slot = usize::from(key.slot);
        let col = slot / model.rows;
        let row = slot % model.rows;
        if col >= model.cols {
            return Err(Error::internal(format!(
                "slot {} (col {col}, row {row}) exceeds {}x{} matrix for {}",
                key.slot, model.cols, model.rows, model.name
            )));
        }
        cells[row * model.cols + col] = Some(led_idx);
        names.push(key.name.to_owned());
    }
    Zone::matrix("Keys", model.cols, model.rows, cells, names)
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ColorGroup {
    color: Rgb,
    slots: Vec<u8>,
}

fn body_size(groups: &[ColorGroup]) -> usize {
    groups
        .iter()
        .map(|g| GROUP_HEADER_LEN + g.slots.len())
        .sum()
}

/// Squared Euclidean distance in RGB space.
fn color_distance_sq(a: Rgb, b: Rgb) -> u32 {
    let dr = i32::from(a.r) - i32::from(b.r);
    let dg = i32::from(a.g) - i32::from(b.g);
    let db = i32::from(a.b) - i32::from(b.b);
    (dr * dr + dg * dg + db * db) as u32
}

/// Pair of indices `(a, b)` with `a < b` whose colours are closest; ties go to the earlier
/// pair so reduction is completely deterministic.
fn nearest_pair(groups: &[ColorGroup]) -> (usize, usize) {
    let mut best_dist = u32::MAX;
    let mut best = (0, 1);
    for i in 0..groups.len() {
        for j in (i + 1)..groups.len() {
            let d = color_distance_sq(groups[i].color, groups[j].color);
            if d < best_dist {
                best_dist = d;
                best = (i, j);
            }
        }
    }
    best
}

/// Merge two colour groups using their key-count-weighted mean colour and sorted slot list.
fn merge_groups(a: &ColorGroup, b: &ColorGroup) -> ColorGroup {
    let na = a.slots.len() as u32;
    let nb = b.slots.len() as u32;
    let total = na + nb;
    let mix = |ca: u8, cb: u8| -> u8 {
        ((u32::from(ca) * na + u32::from(cb) * nb + total / 2) / total) as u8
    };
    let color = Rgb::new(
        mix(a.color.r, b.color.r),
        mix(a.color.g, b.color.g),
        mix(a.color.b, b.color.b),
    );
    let mut slots = Vec::with_capacity(a.slots.len() + b.slots.len());
    slots.extend_from_slice(&a.slots);
    slots.extend_from_slice(&b.slots);
    slots.sort_unstable();
    ColorGroup { color, slots }
}

/// Deterministically merge nearest colour pairs until the frame fits within both
/// [`MAX_FRAME_BODY_BYTES`] and [`MAX_FRAME_COLORS`].
fn reduce_groups(mut groups: Vec<ColorGroup>) -> Vec<ColorGroup> {
    while (body_size(&groups) > MAX_FRAME_BODY_BYTES || groups.len() > MAX_FRAME_COLORS)
        && groups.len() > 1
    {
        let (a, b) = nearest_pair(&groups);
        groups[a] = merge_groups(&groups[a], &groups[b]);
        groups.remove(b);
    }
    groups
}

/// Encode a full per-key frame for `keys` into one `0x88` message (one or more 20-byte
/// packets).
///
/// - When all LEDs share one colour (including all-black for off), emits one mode-2
///   whole-board packet (`13 88 01 00 23 R G B ...`).
/// - Otherwise groups non-black LEDs by colour (mode 1), reduces to at most
///   [`MAX_FRAME_BODY_BYTES`] bytes and [`MAX_FRAME_COLORS`] colours, and splits into
///   14-byte packets.
pub(crate) fn encode_frame(colors: &[Rgb], keys: &[KeySlot]) -> Result<Vec<[u8; REPORT_LEN]>> {
    if colors.len() != keys.len() || keys.is_empty() {
        return Err(Error::invalid_params(format!(
            "BY relay frame length {} does not match layout key count {}",
            colors.len(),
            keys.len()
        )));
    }

    let first = colors[0];
    if colors.iter().all(|&c| c == first) {
        let pkt = encode_packet(cmd::LIVE_FRAME, 1, 0, flags::FRAME_BOARD, &first.to_array())?;
        return Ok(vec![pkt]);
    }

    // Group non-black keys in order of each colour's first slot (deterministic).
    let mut groups: Vec<ColorGroup> = Vec::new();
    for (key, &color) in keys.iter().zip(colors) {
        if color == Rgb::BLACK {
            continue;
        }
        if let Some(group) = groups.iter_mut().find(|g| g.color == color) {
            group.slots.push(key.slot);
        } else {
            groups.push(ColorGroup {
                color,
                slots: vec![key.slot],
            });
        }
    }

    if groups.is_empty() {
        let pkt = encode_packet(cmd::LIVE_FRAME, 1, 0, flags::FRAME_BOARD, &[0, 0, 0])?;
        return Ok(vec![pkt]);
    }

    let reduced = reduce_groups(groups);
    let mut body = Vec::with_capacity(body_size(&reduced));
    for g in &reduced {
        body.push(g.color.r);
        body.push(g.color.g);
        body.push(g.color.b);
        body.push(g.slots.len() as u8);
        body.extend_from_slice(&g.slots);
    }

    split_message(cmd::LIVE_FRAME, flags::FRAME_KEYS, &body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hid::by_relay::packet::{Reassembler, parse_packet};

    #[test]
    fn f75_matrix_geometry_matches_slot_formula() {
        let model = lookup_model(MODEL_AULA_F75).expect("F75");
        let zone = build_zone(model).expect("zone");
        assert_eq!(zone.name(), "Keys");
        assert_eq!(zone.len(), F75_KEY_COUNT);
        assert_eq!(zone.matrix_width(), Some(F75_COLS));
        assert_eq!(zone.matrix_height(), Some(MATRIX_ROWS));

        // Escape = slot 0 -> (col 0, row 0).
        assert_eq!(zone.leds()[0].name, "Escape");
        assert_eq!(zone.leds()[0].local_pos.x, 0.0);
        assert_eq!(zone.leds()[0].local_pos.y, 0.0);

        // Key U = slot 0x2c (44) -> col 7, row 2.
        let u_idx = F75_KEYS.iter().position(|k| k.slot == 0x2C).expect("U");
        assert_eq!(zone.leds()[u_idx].name, "U");
        assert_eq!(zone.leds()[u_idx].local_pos.x, 7.0);
        assert_eq!(zone.leds()[u_idx].local_pos.y, 2.0);

        // Right arrow = slot 89 -> col 14, row 5.
        let last = F75_KEY_COUNT - 1;
        assert_eq!(zone.leds()[last].name, "Right");
        assert_eq!(zone.leds()[last].local_pos.x, 14.0);
        assert_eq!(zone.leds()[last].local_pos.y, 5.0);
    }

    #[test]
    fn solid_red_and_all_black_use_whole_board_mode_2() {
        let red = vec![Rgb::new(255, 0, 0); F75_KEY_COUNT];
        let pkts = encode_frame(&red, &F75_KEYS).expect("solid red");
        assert_eq!(pkts.len(), 1);
        let mut want = [0u8; REPORT_LEN];
        want[..8].copy_from_slice(&[0x13, 0x88, 0x01, 0x00, 0x23, 0xFF, 0x00, 0x00]);
        want[19] = 0xBE;
        assert_eq!(pkts[0], want);

        let off = vec![Rgb::BLACK; F75_KEY_COUNT];
        let pkts = encode_frame(&off, &F75_KEYS).expect("off");
        assert_eq!(pkts.len(), 1);
        let mut want_off = [0u8; REPORT_LEN];
        want_off[..8].copy_from_slice(&[0x13, 0x88, 0x01, 0x00, 0x23, 0x00, 0x00, 0x00]);
        want_off[19] = 0xBF;
        assert_eq!(pkts[0], want_off);
    }

    #[test]
    fn single_key_u_dark_blue_matches_golden_example() {
        let mut frame = vec![Rgb::BLACK; F75_KEY_COUNT];
        let u_idx = F75_KEYS.iter().position(|k| k.slot == 0x2C).expect("U");
        frame[u_idx] = Rgb::new(0x00, 0x00, 0x8B);
        let pkts = encode_frame(&frame, &F75_KEYS).expect("single key");
        assert_eq!(pkts.len(), 1);
        let mut want = [0u8; REPORT_LEN];
        want[..10].copy_from_slice(&[0x13, 0x88, 0x01, 0x00, 0x15, 0x00, 0x00, 0x8B, 0x01, 0x2C]);
        want[19] = 0x69;
        assert_eq!(pkts[0], want);
    }

    #[test]
    fn more_than_37_colours_reduces_deterministically_within_limits() {
        // 80 distinct non-black colours across all 80 keys.
        let frame: Vec<Rgb> = (0..F75_KEY_COUNT)
            .map(|i| {
                Rgb::new(
                    (i as u8) * 3 + 1,
                    255 - (i as u8) * 3,
                    ((i * 7) % 256) as u8,
                )
            })
            .collect();
        let pkts1 = encode_frame(&frame, &F75_KEYS).expect("first encode");
        let pkts2 = encode_frame(&frame, &F75_KEYS).expect("second encode");
        assert_eq!(pkts1, pkts2, "reduction must be deterministic");

        // Reassemble the mode-1 body and verify group count, byte length and slot coverage.
        let mut reasm = Reassembler::new(cmd::LIVE_FRAME);
        for raw in &pkts1 {
            let mut p = parse_packet(raw).expect("valid packet");
            assert_eq!(p.flags, flags::FRAME_KEYS);
            // 0x88 naturally has bit 7 set; clear error flag only for reassembly check here.
            p.error = false;
            reasm.push(p).expect("push");
        }
        let body = reasm.take_body().expect("complete body");
        assert!(
            body.len() <= MAX_FRAME_BODY_BYTES,
            "body len {} exceeds {MAX_FRAME_BODY_BYTES}",
            body.len()
        );

        let mut offset = 0usize;
        let mut group_count = 0usize;
        let mut covered_slots = Vec::new();
        while offset < body.len() {
            let count = usize::from(body[offset + 3]);
            assert!(count > 0);
            covered_slots.extend_from_slice(&body[offset + 4..offset + 4 + count]);
            offset += 4 + count;
            group_count += 1;
        }
        assert_eq!(offset, body.len());
        assert!(
            group_count <= MAX_FRAME_COLORS,
            "{group_count} groups exceeds {MAX_FRAME_COLORS}"
        );
        covered_slots.sort_unstable();
        let expected_slots: Vec<u8> = F75_KEYS.iter().map(|k| k.slot).collect();
        assert_eq!(covered_slots, expected_slots, "every lit key stays lit");
    }

    #[test]
    fn forty_lit_keys_with_40_distinct_colours_still_caps_at_37_colours() {
        // 40 keys lit with 40 distinct colours, 40 keys black: body would be 200 <= 228 bytes
        // without the 37-colour cap, so the colour cap must still trigger.
        let mut frame = vec![Rgb::BLACK; F75_KEY_COUNT];
        for (i, pixel) in frame.iter_mut().take(40).enumerate() {
            *pixel = Rgb::new((i as u8) * 6 + 1, (i as u8) * 5 + 2, 128);
        }
        let pkts = encode_frame(&frame, &F75_KEYS).expect("40 colours");
        let mut body = Vec::new();
        for raw in &pkts {
            let p = parse_packet(raw).expect("valid");
            body.extend_from_slice(&p.body);
        }
        assert!(body.len() <= MAX_FRAME_BODY_BYTES);
        let mut offset = 0usize;
        let mut group_count = 0usize;
        while offset < body.len() {
            let count = usize::from(body[offset + 3]);
            offset += 4 + count;
            group_count += 1;
        }
        assert_eq!(group_count, MAX_FRAME_COLORS);
    }
}
