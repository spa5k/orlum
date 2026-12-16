// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! What Orlum drives on a bridge, from the CLIP v2 `entertainment_configuration`,
//! `entertainment` and `light` resources: one device per entertainment configuration (one
//! LED per channel) and one device per light that is in no entertainment configuration.

use std::collections::{HashMap, HashSet};

use serde_json::Value;

use super::stream::valid_config_id;

/// One channel of an entertainment configuration.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Channel {
    pub id: u8,
    pub name: String,
    /// Position in the area: x left (-1) to right (1), y back (-1) to front (1), z bottom
    /// (-1) to top (1).
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

/// One entertainment configuration (entertainment area).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Area {
    /// The configuration's UUID (36 characters).
    pub id: String,
    pub name: String,
    /// Sorted by channel id.
    pub channels: Vec<Channel>,
}

/// A light driven over REST.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Light {
    pub id: String,
    pub name: String,
    pub color: bool,
    pub dimming: bool,
}

/// The drivable parts of one bridge.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Resources {
    pub areas: Vec<Area>,
    /// Lights in no entertainment configuration, sorted by name then id.
    pub lights: Vec<Light>,
}

fn str_at<'a>(v: &'a Value, path: &[&str]) -> Option<&'a str> {
    let mut cur = v;
    for k in path {
        cur = cur.get(k)?;
    }
    cur.as_str()
}

fn name_of(v: &Value) -> Option<String> {
    str_at(v, &["metadata", "name"])
        .or_else(|| str_at(v, &["name"]))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

fn coord(v: &Value, k: &str) -> f32 {
    let c = v.get(k).and_then(Value::as_f64).unwrap_or(0.0) as f32;
    if c.is_finite() {
        c.clamp(-1.0, 1.0)
    } else {
        0.0
    }
}

/// Build [`Resources`] from the three resource lists.
pub(crate) fn parse(configs: &[Value], entertainment: &[Value], lights: &[Value]) -> Resources {
    let mut light_name: HashMap<&str, String> = HashMap::new();
    let mut light_of_device: HashMap<&str, &str> = HashMap::new();
    for l in lights {
        let Some(id) = str_at(l, &["id"]) else {
            continue;
        };
        light_name.insert(id, name_of(l).unwrap_or_else(|| "Hue light".to_owned()));
        if let Some(owner) = str_at(l, &["owner", "rid"]) {
            light_of_device.entry(owner).or_insert(id);
        }
    }
    // entertainment service id -> light id
    let mut light_of_ent: HashMap<&str, &str> = HashMap::new();
    for e in entertainment {
        let Some(id) = str_at(e, &["id"]) else {
            continue;
        };
        let light = str_at(e, &["renderer_reference", "rid"])
            .or_else(|| str_at(e, &["owner", "rid"]).and_then(|d| light_of_device.get(d).copied()));
        if let Some(l) = light {
            light_of_ent.insert(id, l);
        }
    }

    let mut in_area: HashSet<String> = HashSet::new();
    let mut areas = Vec::new();
    for c in configs {
        for s in c
            .get("light_services")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if let Some(rid) = str_at(s, &["rid"]) {
                in_area.insert(rid.to_owned());
            }
        }
        let Some(id) = str_at(c, &["id"]).filter(|id| valid_config_id(id)) else {
            continue;
        };
        let mut channels: Vec<Channel> = Vec::new();
        for ch in c
            .get("channels")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let Some(cid) = ch
                .get("channel_id")
                .and_then(Value::as_u64)
                .and_then(|n| u8::try_from(n).ok())
            else {
                continue;
            };
            if channels.iter().any(|x| x.id == cid) {
                continue;
            }
            let mut name = None;
            for m in ch
                .get("members")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                if let Some(light) =
                    str_at(m, &["service", "rid"]).and_then(|rid| light_of_ent.get(rid).copied())
                {
                    in_area.insert(light.to_owned());
                    if name.is_none() {
                        name = light_name.get(light).cloned();
                    }
                }
            }
            let pos = ch.get("position").cloned().unwrap_or(Value::Null);
            channels.push(Channel {
                id: cid,
                name: name.unwrap_or_else(|| format!("Channel {cid}")),
                x: coord(&pos, "x"),
                y: coord(&pos, "y"),
                z: coord(&pos, "z"),
            });
        }
        if channels.is_empty() {
            continue;
        }
        channels.sort_by_key(|c| c.id);
        // A light with several channels (gradient strips) gets numbered names.
        let mut count: HashMap<String, usize> = HashMap::new();
        for ch in &channels {
            *count.entry(ch.name.clone()).or_default() += 1;
        }
        for ch in &mut channels {
            if count.get(&ch.name).copied().unwrap_or(0) > 1 {
                ch.name = format!("{} ({})", ch.name, ch.id);
            }
        }
        areas.push(Area {
            id: id.to_owned(),
            name: name_of(c).unwrap_or_else(|| "Hue entertainment area".to_owned()),
            channels,
        });
    }
    areas.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));

    let mut out_lights: Vec<Light> = lights
        .iter()
        .filter_map(|l| {
            let id = str_at(l, &["id"])?;
            // Ids go into request paths: only UUIDs are accepted.
            if in_area.contains(id) || !valid_config_id(id) {
                return None;
            }
            Some(Light {
                id: id.to_owned(),
                name: light_name.get(id).cloned().unwrap_or_default(),
                color: l.get("color").is_some_and(Value::is_object),
                dimming: l.get("dimming").is_some_and(Value::is_object),
            })
        })
        .collect();
    out_lights.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
    Resources {
        areas,
        lights: out_lights,
    }
}
