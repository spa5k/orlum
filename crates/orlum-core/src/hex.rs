// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Lowercase hex formatting of byte strings, for logs, hashes and protocol dumps.

/// `bytes` as lowercase hex pairs with no separator, e.g. `"01abff"`.
pub fn encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().saturating_mul(2));
    for &b in bytes {
        push_byte(&mut out, b);
    }
    out
}

/// `bytes` as lowercase hex pairs separated by single spaces, e.g. `"01 ab ff"`.
pub fn encode_spaced(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().saturating_mul(3));
    for (i, &b) in bytes.iter().enumerate() {
        if i > 0 {
            out.push(' ');
        }
        push_byte(&mut out, b);
    }
    out
}

fn push_byte(out: &mut String, b: u8) {
    for nibble in [b >> 4, b & 0x0f] {
        out.push(char::from_digit(u32::from(nibble), 16).unwrap_or('0'));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_lowercase_pairs() {
        assert_eq!(encode(&[]), "");
        assert_eq!(encode(&[0x01, 0xAB, 0xFF]), "01abff");
        assert_eq!(encode_spaced(&[]), "");
        assert_eq!(encode_spaced(&[0x0A]), "0a");
        assert_eq!(encode_spaced(&[0x01, 0xAB, 0xFF]), "01 ab ff");
    }
}
