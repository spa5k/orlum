// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! HueStream v2 frames (Entertainment API v2), written from the layout in
//! docs/protocols/philips-hue.md: a 16-byte header, the 36-character entertainment
//! configuration id, then 7 bytes per channel (channel id, then red, green and blue as
//! big-endian u16). 8-bit colours are widened by repeating the byte (`0xAB` → `0xABAB`).

use orlum_core::{Error, Result, Rgb};

/// Protocol name at the start of every frame.
pub(crate) const MAGIC: &[u8; 9] = b"HueStream";
/// Header length shared by v1 and v2.
pub(crate) const HEADER_LEN: usize = 16;
/// Length of the entertainment configuration id (a UUID with dashes).
pub(crate) const CONFIG_ID_LEN: usize = 36;
/// Bytes per channel entry.
pub(crate) const CHANNEL_LEN: usize = 7;
/// Channels per message.
pub(crate) const MAX_CHANNELS: usize = 20;
/// Colour space byte: RGB.
pub(crate) const COLOR_SPACE_RGB: u8 = 0x00;

/// Whether `id` can be put into a v2 frame: 36 ASCII characters of hex digits and dashes in
/// the 8-4-4-4-12 UUID layout.
pub(crate) fn valid_config_id(id: &str) -> bool {
    let b = id.as_bytes();
    b.len() == CONFIG_ID_LEN
        && b.iter().enumerate().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => *c == b'-',
            _ => c.is_ascii_hexdigit(),
        })
}

/// Widen an 8-bit value to 16 bits by repeating it.
pub(crate) const fn widen(v: u8) -> [u8; 2] {
    [v, v]
}

/// One v2 message for up to [`MAX_CHANNELS`] channels.
pub(crate) fn encode_v2(config_id: &str, seq: u8, channels: &[(u8, Rgb)]) -> Result<Vec<u8>> {
    if !valid_config_id(config_id) {
        return Err(Error::invalid_params(format!(
            "'{config_id}' is not an entertainment configuration id"
        )));
    }
    if channels.len() > MAX_CHANNELS {
        return Err(Error::invalid_params(format!(
            "a HueStream message holds at most {MAX_CHANNELS} channels, got {}",
            channels.len()
        )));
    }
    let mut out = Vec::with_capacity(HEADER_LEN + CONFIG_ID_LEN + CHANNEL_LEN * channels.len());
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&[0x02, 0x00, seq, 0x00, 0x00, COLOR_SPACE_RGB, 0x00]);
    out.extend_from_slice(config_id.as_bytes());
    for (id, c) in channels {
        out.push(*id);
        out.extend_from_slice(&widen(c.r));
        out.extend_from_slice(&widen(c.g));
        out.extend_from_slice(&widen(c.b));
    }
    Ok(out)
}

/// The messages for any number of channels: one per [`MAX_CHANNELS`] channels, all with the
/// same sequence number.
pub(crate) fn encode_v2_all(
    config_id: &str,
    seq: u8,
    channels: &[(u8, Rgb)],
) -> Result<Vec<Vec<u8>>> {
    if channels.is_empty() {
        return Ok(vec![encode_v2(config_id, seq, &[])?]);
    }
    channels
        .chunks(MAX_CHANNELS)
        .map(|chunk| encode_v2(config_id, seq, chunk))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "1a8d99cc-967b-44f2-9202-43f976c0fa6b";

    #[test]
    fn golden_two_channels() {
        let frame = encode_v2(
            ID,
            7,
            &[
                (0, Rgb { r: 255, g: 0, b: 0 }),
                (
                    3,
                    Rgb {
                        r: 0x12,
                        g: 0x80,
                        b: 0xfe,
                    },
                ),
            ],
        )
        .unwrap();
        let mut want = Vec::new();
        want.extend_from_slice(b"HueStream");
        want.extend_from_slice(&[0x02, 0x00, 0x07, 0x00, 0x00, 0x00, 0x00]);
        want.extend_from_slice(b"1a8d99cc-967b-44f2-9202-43f976c0fa6b");
        want.extend_from_slice(&[0x00, 0xff, 0xff, 0x00, 0x00, 0x00, 0x00]);
        want.extend_from_slice(&[0x03, 0x12, 0x12, 0x80, 0x80, 0xfe, 0xfe]);
        assert_eq!(frame, want);
        assert_eq!(frame.len(), 52 + 2 * 7);
        assert_eq!(&frame[16..52], ID.as_bytes());
    }

    #[test]
    fn header_only_and_limits() {
        let frame = encode_v2(ID, 0, &[]).unwrap();
        assert_eq!(
            frame[..16],
            [
                b'H', b'u', b'e', b'S', b't', b'r', b'e', b'a', b'm', 2, 0, 0, 0, 0, 0, 0
            ]
        );
        assert_eq!(frame.len(), 52);
        let many: Vec<(u8, Rgb)> = (0..21).map(|i| (i, Rgb { r: i, g: 0, b: 0 })).collect();
        assert!(encode_v2(ID, 0, &many).is_err());
        let all = encode_v2_all(ID, 9, &many).unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].len(), 52 + 20 * 7);
        assert_eq!(all[1].len(), 52 + 7);
        assert_eq!(all[1][52], 20);
        assert!(all.iter().all(|m| m[11] == 9));
    }

    #[test]
    fn config_id_checks() {
        assert!(valid_config_id(ID));
        assert!(!valid_config_id("1a8d99cc967b44f2920243f976c0fa6b"));
        assert!(!valid_config_id("1a8d99cc-967b-44f2-9202-43f976c0fa6g"));
        assert!(encode_v2("x", 0, &[]).is_err());
    }
}
