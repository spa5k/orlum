// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Selector resolution against published devices.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use orlum_core::{DeviceId, Error, Result, Selector, parse_selectors};

use crate::worker::WorkerShared;

/// How one device was targeted.
#[derive(Debug, Clone, Default)]
pub(crate) struct Target {
    /// Matched by an exact id or a `zone:` term (rejections fail the whole request).
    pub explicit: bool,
    /// `None` = the whole device; `Some` = only these zones (and the lights in `leds`).
    pub zones: Option<BTreeSet<String>>,
    /// Device-wide indices of single lights named by `led:` terms (only when `zones` is `Some`).
    pub leds: BTreeSet<usize>,
}

impl Target {
    pub(crate) fn has_zones(&self) -> bool {
        self.zones.is_some()
    }
}

/// Resolve a comma-separated selector into targets, deduplicated in device-id order.
pub(crate) fn resolve(
    input: &str,
    devices: &BTreeMap<DeviceId, Arc<WorkerShared>>,
) -> Result<BTreeMap<DeviceId, Target>> {
    let selectors = parse_selectors(input)?;
    let mut out: BTreeMap<DeviceId, Target> = BTreeMap::new();
    for sel in &selectors {
        let mut whole = |id: &DeviceId, explicit: bool| {
            let t = out.entry(id.clone()).or_default();
            t.zones = None;
            t.leds.clear();
            t.explicit |= explicit;
        };
        let matched = match sel {
            Selector::All => {
                if devices.is_empty() {
                    return Err(Error::not_found("selector 'all' matched no devices")
                        .with_hint("No devices are available. Run `orlum devices` to check, or enable a bus in config.toml."));
                }
                for id in devices.keys() {
                    whole(id, false);
                }
                true
            }
            Selector::Device(id) => {
                if devices.contains_key(id) {
                    whole(id, true);
                    true
                } else {
                    false
                }
            }
            Selector::Kind(kind) => {
                let mut any = false;
                for (id, d) in devices {
                    if d.info().kind == *kind {
                        whole(id, false);
                        any = true;
                    }
                }
                any
            }
            Selector::Name(glob) => {
                let mut any = false;
                for (id, d) in devices {
                    if glob.matches(&d.info().name) {
                        whole(id, false);
                        any = true;
                    }
                }
                any
            }
            Selector::Zone(id, zone) => {
                // Zone names match case-insensitively; the device's own spelling is kept.
                let found = devices.get(id).and_then(|d| {
                    d.info()
                        .zones
                        .iter()
                        .find(|z| z.name().eq_ignore_ascii_case(zone))
                        .map(|z| z.name().to_owned())
                });
                match found {
                    Some(name) => {
                        let t = out.entry(id.clone()).or_insert_with(|| Target {
                            explicit: true,
                            zones: Some(BTreeSet::new()),
                            leds: BTreeSet::new(),
                        });
                        t.explicit = true;
                        if let Some(zones) = t.zones.as_mut() {
                            zones.insert(name);
                        }
                        true
                    }
                    None => false,
                }
            }
            Selector::Led(id, zone, led) => {
                // Zone and light names match case-insensitively.
                let found = devices.get(id).and_then(|d| {
                    let info = d.info();
                    let mut offset = 0usize;
                    for z in &info.zones {
                        if z.name().eq_ignore_ascii_case(zone) {
                            return z
                                .leds()
                                .iter()
                                .position(|l| l.name.eq_ignore_ascii_case(led))
                                .map(|i| offset + i);
                        }
                        offset += z.leds().len();
                    }
                    None
                });
                match found {
                    Some(index) => {
                        let t = out.entry(id.clone()).or_insert_with(|| Target {
                            explicit: true,
                            zones: Some(BTreeSet::new()),
                            leds: BTreeSet::new(),
                        });
                        t.explicit = true;
                        // A whole-device term earlier in the request wins.
                        if t.zones.is_some() {
                            t.leds.insert(index);
                        }
                        true
                    }
                    None => false,
                }
            }
        };
        if !matched {
            if let Selector::Led(id, zone, _) = sel {
                return Err(
                    Error::not_found(format!("selector '{sel}' matched no light")).with_hint(
                        format!("Run `orlum info {id}` to list the lights of zone '{zone}'."),
                    ),
                );
            }
            return Err(
                Error::not_found(format!("selector '{sel}' matched no device"))
                    .with_hint("Run `orlum devices` to list device ids, kinds, names and zones."),
            );
        }
    }
    Ok(out)
}
