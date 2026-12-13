// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! Small helpers shared by the vendor backends: device keys, display names and the colour
//! cache that keeps unchanged LEDs from being written again.

use lightsmith_core::Rgb;
use lightsmith_core::id::stable_hash_hex;

use crate::sdk::device::{MAX_KEY_LEN, MAX_NAME_LEN, clean_text, valid_key};

/// Longest readable part kept in a key built by [`key_from`].
const KEY_PREFIX_LEN: usize = 40;

/// A device key from an SDK identifier: the identifier itself when it is already a valid
/// key (`[A-Za-z0-9._-]`, 1-64 characters), otherwise up to 40 of its allowed characters
/// (others become `_`), `-` and a 12-digit hash of the whole identifier. Stable for the same
/// identifier.
pub(super) fn key_from(raw: &str) -> String {
    if valid_key(raw) {
        return raw.to_owned();
    }
    let prefix: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
                c
            } else {
                '_'
            }
        })
        .take(KEY_PREFIX_LEN)
        .collect();
    let hash = stable_hash_hex(raw.as_bytes());
    if prefix.trim_matches('_').is_empty() {
        hash
    } else {
        format!("{prefix}-{hash}")
    }
}

/// Make keys unique in list order: the second and later copies of a key get `-2`, `-3`, ...
/// (the base is shortened so the result stays within 64 characters).
pub(super) fn dedupe_keys(keys: &mut [String]) {
    for i in 1..keys.len() {
        if !keys[..i].contains(&keys[i]) {
            continue;
        }
        let base = keys[i].clone();
        for n in 2.. {
            let suffix = format!("-{n}");
            let cut = base.len().min(MAX_KEY_LEN - suffix.len());
            let candidate = format!("{}{suffix}", &base[..cut]);
            if !keys.contains(&candidate) {
                keys[i] = candidate;
                break;
            }
        }
    }
}

/// A device name: control and format characters removed, cut to 128 characters, and
/// `fallback` when nothing is left.
pub(super) fn display_name(raw: &str, fallback: &str) -> String {
    let s = clean_text(raw);
    if s.is_empty() {
        fallback.to_owned()
    } else {
        s.chars().take(MAX_NAME_LEN).collect()
    }
}

/// The last colour written to each LED of one device; `None` until the first write after
/// taking control.
#[derive(Debug, Default, Clone)]
pub(super) struct ColorCache(Option<Vec<Rgb>>);

impl ColorCache {
    /// Indices of the LEDs whose colour differs from the last write (all of them after
    /// [`ColorCache::forget`]), and remember `colors`.
    pub(super) fn changed(&mut self, colors: &[Rgb]) -> Vec<usize> {
        let out = match &self.0 {
            Some(last) if last.len() == colors.len() => (0..colors.len())
                .filter(|&i| last[i] != colors[i])
                .collect(),
            _ => (0..colors.len()).collect(),
        };
        self.0 = Some(colors.to_vec());
        out
    }

    /// The device's colours are no longer known (control was taken or given back).
    pub(super) fn forget(&mut self) {
        self.0 = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys() {
        assert_eq!(key_from("MSI_MB"), "MSI_MB");
        let k = key_from("{8a6b2c1d-0000} K70 RGB");
        assert!(valid_key(&k), "{k}");
        assert!(k.starts_with("_8a6b2c1d-0000__K70_RGB-"), "{k}");
        assert_eq!(k, key_from("{8a6b2c1d-0000} K70 RGB"));
        assert_ne!(k, key_from("{8a6b2c1d-0000} K70 RGB "));
        let long = "x".repeat(100);
        assert!(valid_key(&key_from(&long)));
        assert!(valid_key(&key_from("{}")));
        assert_eq!(key_from("{}").len(), 12);
    }

    #[test]
    fn duplicates() {
        let mut keys = vec![
            "a".to_owned(),
            "a".to_owned(),
            "a-2".to_owned(),
            "a".to_owned(),
        ];
        dedupe_keys(&mut keys);
        assert_eq!(keys, ["a", "a-3", "a-2", "a-4"]);
        let mut keys = vec!["k".repeat(64), "k".repeat(64)];
        dedupe_keys(&mut keys);
        assert!(keys.iter().all(|k| valid_key(k)));
        assert_ne!(keys[0], keys[1]);
    }

    #[test]
    fn names() {
        assert_eq!(display_name(" K70\u{200b} RGB\n", "x"), "K70 RGB");
        assert_eq!(display_name("\u{7}", "Fallback"), "Fallback");
        assert_eq!(display_name(&"n".repeat(300), "x").chars().count(), 128);
    }

    #[test]
    fn cache() {
        let red = Rgb::new(255, 0, 0);
        let blue = Rgb::new(0, 0, 255);
        let mut c = ColorCache::default();
        assert_eq!(c.changed(&[red, red]), [0, 1]);
        assert_eq!(c.changed(&[red, blue]), [1]);
        assert!(c.changed(&[red, blue]).is_empty());
        c.forget();
        assert_eq!(c.changed(&[red, blue]), [0, 1]);
    }
}
