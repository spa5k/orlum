// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! Attach validation, text cleaning, limits and the `sdk` device id scheme (design D2, D3).

use std::collections::{BTreeMap, BTreeSet};
use std::str::FromStr;
use std::time::Duration;

use lightsmith_core::id::stable_hash_hex;
use lightsmith_core::{Caps, DeviceId, DeviceInfo, DeviceKind, Error, Result, Zone};
use lightsmith_proto::bridge::{BridgeAttachParams, BridgeDevice, BridgeState, BridgeZone, UsbIds};

use super::BUS;
use super::spec::{self, BridgeSpec, KindGroup, kind_group};

/// Most devices one bridge may offer.
pub const MAX_DEVICES_PER_BRIDGE: usize = 64;
/// Longest device key, in characters (`[A-Za-z0-9._-]`).
pub const MAX_KEY_LEN: usize = 64;
/// Longest device name (and vendor, model, serial), in characters after cleaning.
pub const MAX_NAME_LEN: usize = 128;
/// Longest zone name, in characters after cleaning.
pub const MAX_ZONE_NAME_LEN: usize = 64;
/// Most zones per device.
pub const MAX_ZONES: usize = 64;
/// Most rows and columns of a matrix zone.
pub const MAX_MATRIX_SIDE: u32 = 64;
/// Most LEDs per device.
pub const MAX_LEDS_PER_DEVICE: u64 = 4096;
/// Most LEDs over all devices of one attach.
pub const MAX_LEDS_PER_ATTACH: u64 = 32_768;
/// Allowed `min_frame_interval_ms`.
pub const FRAME_INTERVAL_MS: std::ops::RangeInclusive<u64> = 16..=1000;
/// `min_frame_interval_ms` when the host gives none.
pub const DEFAULT_FRAME_INTERVAL_MS: u64 = 33;
/// Bridge messages and hints are cut to this many characters.
pub const MAX_TEXT_LEN: usize = 512;

/// One validated, cleaned device of an attach, ready to be published on the `sdk` bus.
#[derive(Debug, Clone, PartialEq)]
pub struct SdkDevice {
    pub bridge: &'static BridgeSpec,
    pub key: String,
    /// Full description; `info.id` is the device's `sdk` id.
    pub info: DeviceInfo,
    pub usb: Option<UsbIds>,
}

impl SdkDevice {
    pub fn id(&self) -> &DeviceId {
        &self.info.id
    }

    /// Kind group for the ownership rules.
    pub fn group(&self) -> KindGroup {
        kind_group(self.info.kind)
    }
}

/// One validated bridge of an attach.
#[derive(Debug, Clone, PartialEq)]
pub struct ValidOffer {
    pub spec: &'static BridgeSpec,
    pub state: BridgeState,
    pub message: Option<String>,
    pub hint: Option<String>,
    pub devices: Vec<SdkDevice>,
}

/// Whether `c` is a Unicode format character (general category Cf).
fn is_format_char(c: char) -> bool {
    matches!(
        u32::from(c),
        0x00AD
            | 0x0600..=0x0605
            | 0x061C
            | 0x06DD
            | 0x070F
            | 0x0890..=0x0891
            | 0x08E2
            | 0x180E
            | 0x200B..=0x200F
            | 0x202A..=0x202E
            | 0x2060..=0x2064
            | 0x2066..=0x206F
            | 0xFEFF
            | 0xFFF9..=0xFFFB
            | 0x110BD
            | 0x110CD
            | 0x13430..=0x1343F
            | 0x1BCA0..=0x1BCA3
            | 0x1D173..=0x1D17A
            | 0xE0001
            | 0xE0020..=0xE007F
    )
}

/// Remove control and Unicode format characters and trim the result.
pub fn clean_text(s: &str) -> String {
    s.chars()
        .filter(|&c| !c.is_control() && !is_format_char(c))
        .collect::<String>()
        .trim()
        .to_owned()
}

/// [`clean_text`], cut to [`MAX_TEXT_LEN`] characters; `None` when nothing is left.
fn clean_note(s: Option<&str>) -> Option<String> {
    let s = clean_text(s?);
    (!s.is_empty()).then(|| s.chars().take(MAX_TEXT_LEN).collect())
}

fn invalid(msg: String) -> Error {
    Error::invalid_params(msg).with_reason("bridge_limits")
}

/// Clean a required text field and check its length.
fn field(what: &str, raw: &str, max: usize) -> Result<String> {
    let s = clean_text(raw);
    let n = s.chars().count();
    if n == 0 {
        return Err(invalid(format!("{what} is empty")));
    }
    if n > max {
        return Err(invalid(format!(
            "{what} has {n} characters; at most {max} are allowed"
        )));
    }
    Ok(s)
}

fn optional_field(what: &str, raw: Option<&str>, max: usize) -> Result<Option<String>> {
    match raw.map(clean_text) {
        Some(s) if s.is_empty() => Ok(None),
        Some(s) if s.chars().count() > max => {
            Err(invalid(format!("{what} is longer than {max} characters")))
        }
        other => Ok(other),
    }
}

/// Whether `key` is 1-64 characters of `[A-Za-z0-9._-]`.
pub fn valid_key(key: &str) -> bool {
    (1..=MAX_KEY_LEN).contains(&key.len())
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

/// The `sdk` ids of a bridge's devices, in the order of `keys`: `sdk:0000:0000:
/// <bridge>-<hash12>` with the hash over the bridge name and the key; keys whose hashes
/// collide get `-2`, `-3`, ... in key order.
pub fn device_ids(bridge: &str, keys: &[&str]) -> Vec<DeviceId> {
    let base: Vec<String> = keys
        .iter()
        .map(|k| {
            let mut bytes = Vec::with_capacity(bridge.len() + 1 + k.len());
            bytes.extend_from_slice(bridge.as_bytes());
            bytes.push(0);
            bytes.extend_from_slice(k.as_bytes());
            format!("{bridge}-{}", stable_hash_hex(&bytes))
        })
        .collect();
    let mut groups: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (i, b) in base.iter().enumerate() {
        groups.entry(b).or_default().push(i);
    }
    let mut disc = base.clone();
    for idx in groups.values().filter(|v| v.len() > 1) {
        let mut sorted = idx.clone();
        sorted.sort_by_key(|&i| keys[i]);
        for (n, &i) in sorted.iter().enumerate().skip(1) {
            disc[i] = format!("{}-{}", base[i], n + 1);
        }
    }
    disc.into_iter()
        .map(|d| DeviceId::new(BUS, 0, 0, d).expect("sdk ids use only valid characters"))
        .collect()
}

/// Build the zones of an offered device, de-duplicating zone names case-insensitively.
fn zones(dev: &BridgeDevice, key: &str) -> Result<Vec<Zone>> {
    if dev.zones.is_empty() {
        return Err(invalid(format!("device '{key}' has no zones")));
    }
    if dev.zones.len() > MAX_ZONES {
        return Err(invalid(format!(
            "device '{key}' has {} zones; at most {MAX_ZONES} are allowed",
            dev.zones.len()
        )));
    }
    let mut seen = BTreeSet::new();
    let mut out = Vec::with_capacity(dev.zones.len());
    for z in &dev.zones {
        let base = field(
            &format!("zone name of device '{key}'"),
            z.name(),
            MAX_ZONE_NAME_LEN,
        )?;
        let mut name = base.clone();
        let mut n = 2;
        while !seen.insert(name.to_lowercase()) {
            name = format!("{base} {n}");
            n += 1;
        }
        let zone = match *z {
            BridgeZone::Linear { leds, .. } => {
                if leds == 0 {
                    return Err(invalid(format!(
                        "zone '{name}' of device '{key}' has no LEDs"
                    )));
                }
                Zone::linear(name, leds as usize, None)?
            }
            BridgeZone::Matrix { rows, cols, .. } => {
                if !(1..=MAX_MATRIX_SIDE).contains(&rows) || !(1..=MAX_MATRIX_SIDE).contains(&cols)
                {
                    return Err(invalid(format!(
                        "matrix zone '{name}' of device '{key}' is {rows}x{cols}; rows and columns must be 1-{MAX_MATRIX_SIDE}"
                    )));
                }
                let (rows, cols) = (rows as usize, cols as usize);
                let names = (0..rows * cols)
                    .map(|i| format!("R{}C{}", i / cols + 1, i % cols + 1))
                    .collect();
                Zone::matrix(
                    name,
                    cols,
                    rows,
                    (0..rows * cols).map(Some).collect(),
                    names,
                )?
            }
        };
        out.push(zone);
    }
    Ok(out)
}

fn device(spec: &'static BridgeSpec, dev: &BridgeDevice, id: DeviceId) -> Result<SdkDevice> {
    let key = dev.key.clone();
    let leds = dev.led_count();
    if leds > MAX_LEDS_PER_DEVICE {
        return Err(invalid(format!(
            "device '{key}' has {leds} LEDs; at most {MAX_LEDS_PER_DEVICE} are allowed"
        )));
    }
    let name = field(&format!("name of device '{key}'"), &dev.name, MAX_NAME_LEN)?;
    let vendor = optional_field("vendor", Some(&dev.vendor), MAX_NAME_LEN)?
        .unwrap_or_else(|| spec.vendor.to_owned());
    let model = optional_field("model", dev.model.as_deref(), MAX_NAME_LEN)?;
    let serial = optional_field("serial", dev.serial.as_deref(), MAX_NAME_LEN)?;
    let interval = match dev.min_frame_interval_ms {
        None => DEFAULT_FRAME_INTERVAL_MS,
        Some(ms) if FRAME_INTERVAL_MS.contains(&ms) => ms,
        Some(ms) => {
            return Err(invalid(format!(
                "device '{key}' asks for min_frame_interval_ms {ms}; allowed are {}-{}",
                FRAME_INTERVAL_MS.start(),
                FRAME_INTERVAL_MS.end()
            )));
        }
    };
    // SDK types with no matching kind are `other`.
    let kind = DeviceKind::from_str(clean_text(&dev.kind).as_str()).unwrap_or(DeviceKind::Other);
    let mut caps = Caps::default();
    caps.direct = true;
    caps.per_led = true;
    let info = DeviceInfo {
        id,
        kind,
        vendor,
        name,
        location: format!("{} SDK, device {key}", spec.name),
        serial,
        zones: zones(dev, &key)?,
        modes: Vec::new(),
        caps,
        min_frame_interval: Duration::from_millis(interval),
        keepalive_interval: None,
        model,
        firmware_version: None,
        properties: Vec::new(),
    };
    info.validate()
        .map_err(|e| invalid(e.message().to_owned()))?;
    Ok(SdkDevice {
        bridge: spec,
        key,
        info,
        usb: dev.usb,
    })
}

/// Validate and clean a `bridge.attach` request (design D2 limits). `enabled` says whether
/// a bridge's driver is allowed by `[drivers]`; `loopback` admits the loopback bridge.
/// Any violation fails the whole attach with `invalid_params`.
pub fn validate_attach(
    params: &BridgeAttachParams,
    enabled: &dyn Fn(&BridgeSpec) -> bool,
    loopback: bool,
) -> Result<Vec<ValidOffer>> {
    let known = spec::specs(loopback).count();
    if params.bridges.len() > known {
        return Err(invalid(format!(
            "{} bridges offered; at most {known} exist",
            params.bridges.len()
        )));
    }
    let mut names = BTreeSet::new();
    let mut total: u64 = 0;
    let mut out = Vec::with_capacity(params.bridges.len());
    for offer in &params.bridges {
        let Some(spec) = spec::spec(&offer.name, loopback) else {
            return Err(
                invalid(format!("unknown bridge '{}'", clean_text(&offer.name))).with_hint(
                    "Bridge names: icue, chroma, logitech, gamesense, aura, mysticlight, wooting.",
                ),
            );
        };
        if !names.insert(spec.name) {
            return Err(invalid(format!("bridge '{}' is offered twice", spec.name)));
        }
        if !enabled(spec) {
            return Err(invalid(format!(
                "bridge '{}' is not enabled (driver '{}')",
                spec.name, spec.driver
            ))
            .with_hint(spec.hint(BridgeState::Disabled).unwrap_or_default()));
        }
        if matches!(offer.state, BridgeState::Disabled | BridgeState::NoHost) {
            return Err(invalid(format!(
                "bridge '{}' reports state '{}', which only the daemon sets",
                spec.name,
                offer.state.as_str()
            )));
        }
        if offer.devices.len() > MAX_DEVICES_PER_BRIDGE {
            return Err(invalid(format!(
                "bridge '{}' offers {} devices; at most {MAX_DEVICES_PER_BRIDGE} are allowed",
                spec.name,
                offer.devices.len()
            )));
        }
        let mut keys = BTreeSet::new();
        for d in &offer.devices {
            if !valid_key(&d.key) {
                return Err(invalid(format!(
                    "bridge '{}' offers a device key that is not 1-{MAX_KEY_LEN} characters of A-Z, a-z, 0-9, '.', '_' and '-'",
                    spec.name
                )));
            }
            if !keys.insert(d.key.as_str()) {
                return Err(invalid(format!(
                    "bridge '{}' offers the key '{}' twice",
                    spec.name, d.key
                )));
            }
            total = total.saturating_add(d.led_count());
        }
        if total > MAX_LEDS_PER_ATTACH {
            return Err(invalid(format!(
                "the attach offers more than {MAX_LEDS_PER_ATTACH} LEDs"
            )));
        }
        let key_list: Vec<&str> = offer.devices.iter().map(|d| d.key.as_str()).collect();
        let ids = device_ids(spec.name, &key_list);
        let devices = offer
            .devices
            .iter()
            .zip(ids)
            .map(|(d, id)| device(spec, d, id))
            .collect::<Result<Vec<_>>>()?;
        out.push(ValidOffer {
            spec,
            state: offer.state,
            message: clean_note(offer.message.as_deref()),
            hint: clean_note(offer.hint.as_deref()),
            devices,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use lightsmith_core::ZoneShape;
    use lightsmith_proto::bridge::{BridgeHostInfo, BridgeOffer};

    use super::*;

    fn dev(key: &str, zones: Vec<BridgeZone>) -> BridgeDevice {
        BridgeDevice {
            key: key.into(),
            name: format!("Device {key}"),
            vendor: String::new(),
            kind: "keyboard".into(),
            model: None,
            usb: None,
            serial: None,
            min_frame_interval_ms: None,
            zones,
        }
    }

    fn linear(n: u32) -> BridgeZone {
        BridgeZone::Linear {
            name: "Keys".into(),
            leds: n,
        }
    }

    fn attach(name: &str, devices: Vec<BridgeDevice>) -> BridgeAttachParams {
        BridgeAttachParams {
            protocol: 1,
            host: BridgeHostInfo::default(),
            bridges: vec![BridgeOffer {
                name: name.into(),
                state: BridgeState::Ok,
                message: None,
                hint: None,
                devices,
            }],
            caller: None,
        }
    }

    fn all(_: &BridgeSpec) -> bool {
        true
    }

    #[test]
    fn ids_are_stable_and_collisions_get_suffixes() {
        let ids = device_ids("icue", &["a", "b"]);
        assert_eq!(ids, device_ids("icue", &["a", "b"]));
        assert_ne!(ids[0], ids[1]);
        let s = ids[0].to_string();
        assert!(s.starts_with("sdk:0000:0000:icue-"), "{s}");
        assert_eq!(s.len(), "sdk:0000:0000:icue-".len() + 12);
        assert_ne!(device_ids("chroma", &["a"])[0], ids[0]);
        // Equal keys stand in for a hash collision: the key-order first keeps the plain id.
        let ids = device_ids("icue", &["z", "a", "a"]);
        assert_eq!(ids[2].to_string(), format!("{}-2", ids[1]));
    }

    #[test]
    fn cleaning_removes_control_and_format_characters() {
        assert_eq!(clean_text(" K\u{0}1\u{202e}00\u{200b} RGB\n"), "K100 RGB");
        assert_eq!(clean_text("\u{feff}"), "");
    }

    #[test]
    fn valid_attach_builds_devices() {
        let mut d = dev("dev.1_A-b", vec![linear(110)]);
        d.kind = "toaster".into();
        d.name = "K100\u{7} RGB".into();
        let mut m = dev(
            "grid",
            vec![BridgeZone::Matrix {
                name: "Grid".into(),
                rows: 2,
                cols: 3,
            }],
        );
        m.min_frame_interval_ms = Some(50);
        let offers = validate_attach(&attach("icue", vec![d, m]), &all, false).expect("valid");
        let devs = &offers[0].devices;
        assert_eq!(devs[0].info.name, "K100 RGB");
        assert_eq!(devs[0].info.kind, DeviceKind::Other);
        assert_eq!(devs[0].info.vendor, "Corsair");
        assert_eq!(devs[0].info.led_count(), 110);
        assert!(devs[0].info.caps.direct && devs[0].info.modes.is_empty());
        assert_eq!(devs[0].info.min_frame_interval, Duration::from_millis(33));
        assert_eq!(devs[1].info.zones[0].shape(), ZoneShape::Matrix);
        assert_eq!(devs[1].info.led_count(), 6);
        assert_eq!(devs[1].info.min_frame_interval, Duration::from_millis(50));
    }

    #[test]
    fn limits_are_enforced() {
        let check = |p: BridgeAttachParams| validate_attach(&p, &all, false);
        assert!(check(attach("icue", vec![dev("k", vec![linear(4096)])])).is_ok());
        let e = check(attach("icue", vec![dev("k", vec![linear(4097)])])).expect_err("leds");
        assert_eq!(e.code(), lightsmith_core::ErrorCode::InvalidParams);
        assert!(check(attach("icue", vec![dev("bad key", vec![linear(1)])])).is_err());
        assert!(check(attach("icue", vec![dev(&"k".repeat(65), vec![linear(1)])])).is_err());
        assert!(
            check(attach(
                "icue",
                vec![dev("k", vec![linear(1)]), dev("k", vec![linear(1)])]
            ))
            .is_err()
        );
        assert!(check(attach("icue", vec![dev("k", vec![linear(0)])])).is_err());
        assert!(check(attach("icue", vec![dev("k", vec![])])).is_err());
        assert!(check(attach("nope", vec![])).is_err());
        assert!(check(attach("loopback", vec![])).is_err());
        assert!(validate_attach(&attach("loopback", vec![]), &all, true).is_ok());
        let mut long = dev("k", vec![linear(1)]);
        long.name = "x".repeat(129);
        assert!(check(attach("icue", vec![long])).is_err());
        let mut fast = dev("k", vec![linear(1)]);
        fast.min_frame_interval_ms = Some(5);
        assert!(check(attach("icue", vec![fast])).is_err());
        let big = BridgeZone::Matrix {
            name: "M".into(),
            rows: 65,
            cols: 1,
        };
        assert!(check(attach("icue", vec![dev("k", vec![big])])).is_err());
        let many: Vec<_> = (0..65)
            .map(|i| dev(&format!("k{i}"), vec![linear(1)]))
            .collect();
        assert!(check(attach("icue", many)).is_err());
        let total: Vec<_> = (0..9)
            .map(|i| dev(&format!("k{i}"), vec![linear(4000)]))
            .collect();
        assert!(check(attach("icue", total)).is_err());
        let mut twice = attach("icue", vec![]);
        twice.bridges.push(twice.bridges[0].clone());
        assert!(check(twice).is_err());
        let mut daemon_state = attach("icue", vec![]);
        daemon_state.bridges[0].state = BridgeState::NoHost;
        assert!(check(daemon_state).is_err());
        let off = |s: &BridgeSpec| s.name != "icue";
        assert!(validate_attach(&attach("icue", vec![]), &off, false).is_err());
    }

    #[test]
    fn duplicate_zone_names_are_renamed() {
        let d = dev("k", vec![linear(1), linear(2)]);
        let offers = validate_attach(&attach("icue", vec![d]), &all, false).expect("valid");
        let names: Vec<_> = offers[0].devices[0]
            .info
            .zones
            .iter()
            .map(|z| z.name().to_owned())
            .collect();
        assert_eq!(names, ["Keys", "Keys 2"]);
    }
}
