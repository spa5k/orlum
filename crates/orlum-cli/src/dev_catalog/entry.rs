// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Typed `device.json` and `pack.json` (openspec change add-device-catalog-assets, design
//! D3 and D9). These mirror `assets/devices/catalog.schema.json`; both reject unknown
//! fields so the two stay in step.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// The only `schema` value this tool understands.
pub(super) const ENTRY_SCHEMA: u32 = 1;

/// A normalized `[x, y]` position in the hero image box.
pub(super) type Point = [f64; 2];

/// One `device.json`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Entry {
    /// Editor hint (`"$schema": "../../catalog.schema.json"`); ignored.
    #[serde(rename = "$schema", default)]
    #[allow(dead_code)]
    pub json_schema: Option<String>,
    pub schema: u32,
    pub id: String,
    pub display_name: String,
    #[serde(default)]
    pub short_name: Option<String>,
    #[serde(default)]
    pub vendor: Option<String>,
    pub kind: String,
    #[serde(rename = "match", default)]
    pub matches: Vec<MatchKey>,
    #[serde(default)]
    pub inherits: Option<String>,
    #[serde(default)]
    pub images: Images,
    /// Drawings used instead of `images` for a device with that many fans.
    #[serde(default)]
    pub images_by_fans: BTreeMap<String, Images>,
    /// Number of fans, when known.
    #[serde(default)]
    pub fans: Option<u8>,
    #[serde(default)]
    pub connectors: Vec<Connector>,
    #[serde(default)]
    pub zones: Vec<ZoneEntry>,
    #[serde(default)]
    pub callouts: Vec<Callout>,
    #[serde(default)]
    pub license: Option<License>,
}

/// One `match` key: `{bus, vid, pid, model?}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct MatchKey {
    pub bus: String,
    pub vid: String,
    pub pid: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
}

impl Entry {
    /// `(field, set)` for every declared image: `images.<role>` and `images_by_fans.<n>.<role>`.
    pub(super) fn image_sets(&self) -> Vec<(String, &ImageSet)> {
        let plain = self
            .images
            .roles()
            .into_iter()
            .map(|(role, set)| (format!("images.{role}"), set));
        let by_fans = self.images_by_fans.iter().flat_map(|(fans, images)| {
            images
                .roles()
                .into_iter()
                .map(move |(role, set)| (format!("images_by_fans.{fans}.{role}"), set))
        });
        plain.chain(by_fans).collect()
    }
}

/// Image roles.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Images {
    #[serde(default)]
    pub hero: Option<ImageSet>,
    #[serde(default)]
    pub tile: Option<ImageSet>,
}

impl Images {
    /// `(role, set)` for every declared role.
    pub(super) fn roles(&self) -> Vec<(&'static str, &ImageSet)> {
        let mut out = Vec::new();
        if let Some(h) = &self.hero {
            out.push(("hero", h));
        }
        if let Some(t) = &self.tile {
            out.push(("tile", t));
        }
        out
    }
}

/// How an image takes its colours.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Tint {
    /// Token colours, recoloured to the theme (design D5).
    Theme,
    /// Full-colour art drawn as is.
    None,
}

/// One image role: aspect, tint and theme variants.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ImageSet {
    pub aspect: f64,
    pub tint: Tint,
    pub light: Variant,
    #[serde(default)]
    pub dark: Option<Variant>,
}

impl ImageSet {
    /// `(theme, variant)` for every declared variant.
    pub(super) fn variants(&self) -> Vec<(&'static str, &Variant)> {
        let mut out = vec![("light", &self.light)];
        if let Some(d) = &self.dark {
            out.push(("dark", d));
        }
        out
    }
}

/// One theme variant: an SVG and/or PNGs per scale.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Variant {
    #[serde(default)]
    pub svg: Option<String>,
    #[serde(default)]
    pub png: Option<PngSet>,
}

/// PNG files per display scale.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PngSet {
    #[serde(rename = "1x", default)]
    pub x1: Option<String>,
    #[serde(rename = "2x", default)]
    pub x2: Option<String>,
    #[serde(rename = "4x", default)]
    pub x4: Option<String>,
}

impl PngSet {
    /// `(scale key, file)` for every declared scale.
    pub(super) fn files(&self) -> Vec<(&'static str, &str)> {
        [("1x", &self.x1), ("2x", &self.x2), ("4x", &self.x4)]
            .into_iter()
            .filter_map(|(k, v)| v.as_deref().map(|f| (k, f)))
            .collect()
    }
}

/// Which side of the anchor a label sits on.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

/// Connector types (design D3).
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum ConnectorType {
    ArgbHeader,
    RgbHeader,
    FanHeader,
    PumpHeader,
    Usb,
}

/// A motherboard or hub connector.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Connector {
    pub id: String,
    #[serde(default)]
    pub zone: Option<String>,
    pub label: String,
    #[serde(rename = "type")]
    #[allow(dead_code)]
    pub kind: ConnectorType,
    pub anchor: Point,
    #[allow(dead_code)]
    pub side: Side,
}

/// Per-zone presentation data.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ZoneEntry {
    /// Daemon zone name (case-insensitive), or `*` for the generic layout used for any zone
    /// the entry does not name.
    pub zone: String,
    #[serde(default)]
    #[allow(dead_code)]
    pub friendly_name: Option<String>,
    #[serde(default)]
    #[allow(dead_code)]
    pub editable_name: Option<bool>,
    pub layout: Layout,
}

/// Where a zone's lights are drawn.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Layout {
    /// One position per LED.
    Points { leds: Vec<Point> },
    /// LEDs spread evenly along a polyline.
    Path {
        points: Vec<Point>,
        #[serde(default)]
        #[allow(dead_code)]
        closed: bool,
    },
    /// One region with the zone's average colour: `[x, y, w, h]`.
    Area { rect: [f64; 4] },
}

/// A labelled leader line from a point on the art.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Callout {
    pub id: String,
    pub label: String,
    pub anchor: Point,
    #[allow(dead_code)]
    pub side: Side,
    #[serde(default)]
    pub binds: Option<String>,
}

/// Licence record (design D7; enforcement deferred, so problems only warn).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct License {
    pub spdx: String,
    pub author: String,
    pub source: String,
    #[serde(default)]
    pub notes: Option<String>,
}

/// `pack.json` (design D9).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Pack {
    #[serde(rename = "$schema", default)]
    #[allow(dead_code)]
    pub json_schema: Option<String>,
    pub schema: u32,
    pub id: String,
    pub name: String,
    pub version: String,
    pub license: String,
    #[serde(default)]
    #[allow(dead_code)]
    pub homepage: Option<String>,
}
