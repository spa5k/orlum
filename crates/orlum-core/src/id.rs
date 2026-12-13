// SPDX-License-Identifier: GPL-3.0-or-later
//! Stable device identifiers and deterministic discriminator hashing.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::error::{Error, Result};

const FNV1A_64_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV1A_64_PRIME: u64 = 0x0000_0100_0000_01b3;

const RESERVED_BUSES: &[&str] = &["all", "kind", "name", "zone"];

/// Compute deterministic FNV-1a 64-bit hash over `bytes`.
pub fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash = FNV1A_64_OFFSET;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(FNV1A_64_PRIME);
    }
    hash
}

/// Render the first 12 lowercase hex characters of [`fnv1a_64`] over `bytes`.
pub fn stable_hash_hex(bytes: &[u8]) -> String {
    format!("{:012x}", fnv1a_64(bytes) >> 16)
}

/// Derive a stable discriminator from identifying bytes (serial, container ID, or port chain).
///
/// Uses `bytes` verbatim if it already matches `[A-Za-z0-9._-]{1,64}`, otherwise returns
/// [`stable_hash_hex`].
pub fn discriminator_from(bytes: &[u8]) -> String {
    if (1..=64).contains(&bytes.len()) && bytes.iter().copied().all(is_valid_disc_byte) {
        // Every allowed byte is ASCII, hence valid UTF-8.
        return String::from_utf8(bytes.to_vec()).expect("ASCII bytes are valid UTF-8");
    }
    stable_hash_hex(bytes)
}

/// Derive a network device discriminator (`h` + 12-char stable hash) for a manually configured host.
pub fn hashed_net_discriminator(host: &str) -> String {
    format!("h{}", stable_hash_hex(host.as_bytes()))
}

fn is_valid_bus(bus: &str) -> bool {
    let bytes = bus.as_bytes();
    if bytes.is_empty() || bytes.len() > 16 {
        return false;
    }
    if !bytes[0].is_ascii_lowercase() {
        return false;
    }
    if !bytes[1..]
        .iter()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'_')
    {
        return false;
    }
    !RESERVED_BUSES.contains(&bus)
}

fn is_valid_disc_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-')
}

fn is_valid_discriminator(disc: &str) -> bool {
    (1..=64).contains(&disc.len()) && disc.bytes().all(is_valid_disc_byte)
}

fn parse_hex4(s: &str, field: &str, original: &str) -> Result<u16> {
    if s.len() != 4 || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(Error::invalid_params(format!(
            "invalid device id '{original}': {field} must be exactly 4 hex digits"
        )));
    }
    u16::from_str_radix(s, 16).map_err(|_| {
        Error::invalid_params(format!(
            "invalid device id '{original}': {field} must be 4 hex digits"
        ))
    })
}

/// Validated canonical device identifier: `<bus>:<vid4>:<pid4>:<discriminator>[#<n>]`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DeviceId {
    bus: String,
    vid: u16,
    pid: u16,
    discriminator: String,
    ordinal: Option<u32>,
}

impl DeviceId {
    /// Construct a validated [`DeviceId`] without a sibling ordinal.
    pub fn new(
        bus: impl Into<String>,
        vid: u16,
        pid: u16,
        discriminator: impl Into<String>,
    ) -> Result<Self> {
        Self::new_with_ordinal(bus, vid, pid, discriminator, None)
    }

    /// Construct a validated [`DeviceId`] with an optional sibling ordinal (`>= 2`).
    pub fn new_with_ordinal(
        bus: impl Into<String>,
        vid: u16,
        pid: u16,
        discriminator: impl Into<String>,
        ordinal: Option<u32>,
    ) -> Result<Self> {
        let bus = bus.into();
        let discriminator = discriminator.into();

        if !is_valid_bus(&bus) {
            return Err(Error::invalid_params(format!(
                "invalid bus name '{bus}' in device id"
            ))
            .with_hint(
                "Bus name must match [a-z][a-z0-9_]{0,15} and must not be all, kind, name or zone.",
            ));
        }

        if !is_valid_discriminator(&discriminator) {
            return Err(Error::invalid_params(format!(
                "invalid discriminator '{discriminator}' in device id"
            ))
            .with_hint("Discriminator must match [A-Za-z0-9._-]{1,64}."));
        }

        if let Some(n) = ordinal
            && n < 2
        {
            return Err(Error::invalid_params(format!(
                "invalid sibling ordinal #{n} in device id: ordinal must be >= 2"
            )));
        }

        Ok(Self {
            bus,
            vid,
            pid,
            discriminator,
            ordinal,
        })
    }

    /// Return a copy of this id with sibling ordinal `#n` (`n >= 2`).
    pub fn with_ordinal(mut self, ordinal: u32) -> Result<Self> {
        if ordinal < 2 {
            return Err(Error::invalid_params(format!(
                "invalid sibling ordinal #{ordinal} in device id: ordinal must be >= 2"
            )));
        }
        self.ordinal = Some(ordinal);
        Ok(self)
    }

    pub fn bus(&self) -> &str {
        &self.bus
    }

    pub fn vid(&self) -> u16 {
        self.vid
    }

    pub fn pid(&self) -> u16 {
        self.pid
    }

    pub fn discriminator(&self) -> &str {
        &self.discriminator
    }

    pub fn ordinal(&self) -> Option<u32> {
        self.ordinal
    }
}

impl fmt::Display for DeviceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.ordinal {
            Some(n) => write!(
                f,
                "{}:{:04x}:{:04x}:{}#{}",
                self.bus, self.vid, self.pid, self.discriminator, n
            ),
            None => write!(
                f,
                "{}:{:04x}:{:04x}:{}",
                self.bus, self.vid, self.pid, self.discriminator
            ),
        }
    }
}

impl FromStr for DeviceId {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self> {
        let mut parts = s.split(':');
        let (Some(bus), Some(vid_str), Some(pid_str), Some(disc_part), None) = (
            parts.next(),
            parts.next(),
            parts.next(),
            parts.next(),
            parts.next(),
        ) else {
            return Err(Error::invalid_params(format!(
                "invalid device id '{s}': expected <bus>:<vid4>:<pid4>:<discriminator>"
            )));
        };

        if !is_valid_bus(bus) {
            return Err(Error::invalid_params(format!(
                "invalid device id '{s}': invalid bus '{bus}'"
            ))
            .with_hint(
                "Bus name must match [a-z][a-z0-9_]{0,15} and must not be all, kind, name or zone.",
            ));
        }

        let vid = parse_hex4(vid_str, "vid", s)?;
        let pid = parse_hex4(pid_str, "pid", s)?;

        let (disc, ordinal) = if let Some((disc, ord_str)) = disc_part.split_once('#') {
            if ord_str.is_empty()
                || ord_str.starts_with('0')
                || !ord_str.bytes().all(|b| b.is_ascii_digit())
            {
                return Err(Error::invalid_params(format!(
                    "invalid device id '{s}': invalid sibling ordinal '#{ord_str}'"
                )));
            }
            let n: u32 = ord_str.parse().map_err(|_| {
                Error::invalid_params(format!(
                    "invalid device id '{s}': invalid sibling ordinal '#{ord_str}'"
                ))
            })?;
            if n < 2 {
                return Err(Error::invalid_params(format!(
                    "invalid device id '{s}': sibling ordinal must be >= 2"
                )));
            }
            (disc, Some(n))
        } else {
            (disc_part, None)
        };

        if !is_valid_discriminator(disc) {
            return Err(Error::invalid_params(format!(
                "invalid device id '{s}': invalid discriminator '{disc}'"
            ))
            .with_hint("Discriminator must match [A-Za-z0-9._-]{1,64}."));
        }

        Ok(Self {
            bus: bus.to_owned(),
            vid,
            pid,
            discriminator: disc.to_owned(),
            ordinal,
        })
    }
}

impl Serialize for DeviceId {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for DeviceId {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        s.parse().map_err(serde::de::Error::custom)
    }
}
