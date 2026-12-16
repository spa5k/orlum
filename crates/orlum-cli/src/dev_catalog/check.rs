// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Catalog rules that need no file contents beyond `device.json` (design D3, D4, D8),
//! plus the per-file art rules in [`super::art`].

use std::collections::{BTreeMap, BTreeSet};

use orlum_core::DeviceKind;

use super::Report;
use super::art::{self, FileUse};
use super::entry::{ENTRY_SCHEMA, Entry, Layout, Point, Tint};
use super::load::{Catalog, DEVICE_JSON, ROOT_FILES};

/// Licences allowed for catalog art and metadata (design D7). Enforcement is deferred by
/// the owner, so anything else only warns.
pub(super) const ALLOWED_LICENSES: &[&str] =
    &["CC0-1.0", "CC-BY-4.0", "CC-BY-SA-4.0", "GPL-3.0-or-later"];

/// Prefix of category entry ids.
pub(super) const CATEGORIES: &str = "categories";

/// Wire names of every device kind this build knows.
pub(super) fn kind_names() -> Vec<&'static str> {
    DeviceKind::ALL.iter().map(|k| k.as_str()).collect()
}

/// Folder of generic shape entries (`shapes/<kind>-<shape>`): art for a type of device
/// (a basic mouse, an MMO mouse), chosen by the app from what the device reports.
pub(super) const SHAPES: &str = "shapes";

/// Whether `id` names a category entry, and its kind.
pub(super) fn category_kind(id: &str) -> Option<&str> {
    id.strip_prefix(CATEGORIES)?.strip_prefix('/')
}

/// Whether `id` names a shape entry, and its folder name (`mouse-basic`).
pub(super) fn shape_name(id: &str) -> Option<&str> {
    id.strip_prefix(SHAPES)?.strip_prefix('/')
}

/// Run every rule over a loaded catalog.
pub(super) fn check(catalog: &Catalog, report: &mut Report) {
    let is_pack = catalog.pack.is_some();
    let kinds = kind_names();

    if let Some(pack) = &catalog.pack {
        check_pack(pack, report);
    } else if !catalog.files.iter().any(|f| f == "catalog.schema.json") {
        report.problem(
            "(catalog)",
            Some("catalog.schema.json"),
            None,
            "layout",
            "the built-in catalog must ship catalog.schema.json",
        );
    } else if let Err(e) = std::fs::read_to_string(catalog.root.join("catalog.schema.json"))
        .map_err(|e| e.to_string())
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).map_err(|e| e.to_string()))
    {
        report.problem(
            "(catalog)",
            Some("catalog.schema.json"),
            None,
            "schema",
            format!("not valid JSON: {e}"),
        );
    }

    // Files that belong to no entry.
    let entry_dirs: Vec<String> = catalog.entries.keys().map(|id| format!("{id}/")).collect();
    let mut referenced: BTreeSet<String> = BTreeSet::new();
    for rel in &catalog.files {
        let owners: Vec<&String> = entry_dirs.iter().filter(|d| rel.starts_with(*d)).collect();
        if owners.is_empty() {
            if !ROOT_FILES.contains(&rel.as_str()) {
                report.problem(
                    "(catalog)",
                    Some(rel),
                    None,
                    "unreferenced",
                    "file is outside every entry folder",
                );
            }
        } else if owners.len() > 1 {
            report.problem(
                "(catalog)",
                Some(rel),
                None,
                "layout",
                "entry folders cannot be nested",
            );
        }
    }

    // Per-entry rules.
    let mut uses: BTreeMap<String, FileUse> = BTreeMap::new();
    for (id, loaded) in &catalog.entries {
        check_id_layout(id, &kinds, report);
        let Some(entry) = &loaded.entry else {
            continue;
        };
        check_entry(catalog, id, entry, is_pack, &kinds, report);
        // Referenced files.
        for (prefix, set) in entry.image_sets() {
            if !(set.aspect.is_finite() && set.aspect > 0.0) {
                report.problem(
                    id,
                    Some(DEVICE_JSON),
                    Some(&format!("{prefix}.aspect")),
                    "aspect",
                    "aspect must be a positive number (width / height)",
                );
            }
            for (theme, variant) in set.variants() {
                let field = format!("{prefix}.{theme}");
                if variant.svg.is_none()
                    && variant.png.as_ref().is_none_or(|p| p.files().is_empty())
                {
                    report.problem(
                        id,
                        Some(DEVICE_JSON),
                        Some(&field),
                        "image",
                        "a variant needs an svg, png files, or both",
                    );
                }
                let mut refs: Vec<(String, &str)> = Vec::new();
                if let Some(svg) = &variant.svg {
                    refs.push((format!("{field}.svg"), svg.as_str()));
                }
                if let Some(png) = &variant.png {
                    for (scale, file) in png.files() {
                        refs.push((format!("{field}.png.{scale}"), file));
                    }
                }
                for (field, file) in refs {
                    let Some(rel) = safe_relative(file) else {
                        report.problem(
                            id,
                            Some(DEVICE_JSON),
                            Some(&field),
                            "file_ref",
                            format!("'{file}' must be a relative path inside the entry folder (no `..`, `\\` or drive)"),
                        );
                        continue;
                    };
                    let full = format!("{id}/{rel}");
                    let want_svg = std::path::Path::new(&field)
                        .extension()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("svg"));
                    let ext_ok = if want_svg {
                        rel.to_ascii_lowercase().ends_with(".svg")
                    } else {
                        rel.to_ascii_lowercase().ends_with(".png")
                    };
                    if !ext_ok {
                        report.problem(
                            id,
                            Some(&rel),
                            Some(&field),
                            "file_ref",
                            format!("expected a .{} file", if want_svg { "svg" } else { "png" }),
                        );
                    }
                    if !catalog.files.contains(&full) {
                        report.problem(
                            id,
                            Some(&rel),
                            Some(&field),
                            "missing_file",
                            format!("{field} references {rel}, which does not exist"),
                        );
                        continue;
                    }
                    referenced.insert(full.clone());
                    let u = uses.entry(full).or_insert_with(|| FileUse {
                        entry: id.clone(),
                        rel: rel.clone(),
                        theme_tint: false,
                        aspects: Vec::new(),
                    });
                    u.theme_tint |= set.tint == Tint::Theme;
                    u.aspects.push((field.clone(), set.aspect));
                }
            }
        }
    }

    // Unreferenced files inside entry folders.
    for rel in &catalog.files {
        if let Some(owner) = entry_dirs.iter().find(|d| rel.starts_with(*d)) {
            let id = owner.trim_end_matches('/');
            let name = &rel[owner.len()..];
            if name == DEVICE_JSON || referenced.contains(rel) {
                continue;
            }
            if catalog.entries.get(id).is_some_and(|l| l.entry.is_some()) {
                report.problem(
                    id,
                    Some(name),
                    None,
                    "unreferenced",
                    "file is not referenced by device.json",
                );
            }
        }
    }

    // Art files.
    for (full, u) in &uses {
        art::check_file(&catalog.root.join(full), u, report);
    }

    check_matches(catalog, report);

    // Every device kind has a category (built-in catalog only; packs add to it).
    if !is_pack {
        for kind in &kinds {
            let id = format!("{CATEGORIES}/{kind}");
            if !catalog.entries.contains_key(&id) {
                report.problem(
                    &id,
                    None,
                    None,
                    "category_missing",
                    format!("device kind '{kind}' has no category entry"),
                );
            }
        }
    }
}

fn check_pack(pack: &super::entry::Pack, report: &mut Report) {
    if pack.schema != ENTRY_SCHEMA {
        report.problem(
            "(pack)",
            Some("pack.json"),
            Some("schema"),
            "schema",
            format!(
                "unsupported schema {} (expected {ENTRY_SCHEMA})",
                pack.schema
            ),
        );
    }
    if !is_slug(&pack.id) {
        report.problem(
            "(pack)",
            Some("pack.json"),
            Some("id"),
            "id",
            "pack id must be lower-case a-z, 0-9 and single hyphens",
        );
    }
    for (field, value) in [
        ("name", &pack.name),
        ("version", &pack.version),
        ("license", &pack.license),
    ] {
        if value.trim().is_empty() {
            report.problem(
                "(pack)",
                Some("pack.json"),
                Some(field),
                "schema",
                "must not be empty",
            );
        }
    }
}

/// Folder layout: `categories/<kind>` or `<vendor>/<model>`.
fn check_id_layout(id: &str, kinds: &[&str], report: &mut Report) {
    let parts: Vec<&str> = id.split('/').collect();
    if parts.len() != 2 {
        report.problem(
            id,
            None,
            None,
            "layout",
            "entry folders are `<vendor>/<model>/` or `categories/<kind>/`",
        );
        return;
    }
    if parts[0] == CATEGORIES {
        if !kinds.contains(&parts[1]) {
            report.problem(
                id,
                None,
                None,
                "layout",
                format!(
                    "'{}' is not a device kind; category folders are named after one of: {}",
                    parts[1],
                    kinds.join(", ")
                ),
            );
        }
    } else if !is_slug(parts[0]) || !is_slug(parts[1]) {
        report.problem(
            id,
            None,
            None,
            "layout",
            "folder names are lower-case a-z, 0-9 and single hyphens",
        );
    }
}

/// A shape is generic art like a category: no match keys, no inheritance, a theme-tinted
/// hero image, and a folder named `<kind>-<shape>`.
fn check_shape(id: &str, shape: &str, e: &Entry, report: &mut Report) {
    let f = Some(DEVICE_JSON);
    if !shape
        .strip_prefix(e.kind.as_str())
        .is_some_and(|rest| rest.starts_with('-') && rest.len() > 1)
    {
        report.problem(
            id,
            f,
            Some("kind"),
            "kind",
            format!(
                "a shape's folder is '<kind>-<shape>' (e.g. '{}-basic')",
                e.kind
            ),
        );
    }
    if !e.matches.is_empty() {
        report.problem(
            id,
            f,
            Some("match"),
            "match",
            "shape entries are chosen by the app from the device's features and take no match keys",
        );
    }
    if e.inherits.is_some() {
        report.problem(
            id,
            f,
            Some("inherits"),
            "inherits",
            "shape entries cannot inherit",
        );
    }
    match &e.images.hero {
        None => report.problem(
            id,
            f,
            Some("images.hero"),
            "category_image",
            "a shape needs a hero image",
        ),
        Some(s) if s.tint != Tint::Theme && s.dark.is_none() => report.problem(
            id,
            f,
            Some("images.hero.dark"),
            "category_image",
            "shape art either follows the theme (tint 'theme') or has both a light and a dark variant",
        ),
        Some(_) => {}
    }
}

fn check_entry(
    catalog: &Catalog,
    id: &str,
    e: &Entry,
    is_pack: bool,
    kinds: &[&str],
    report: &mut Report,
) {
    let f = Some(DEVICE_JSON);
    if e.schema != ENTRY_SCHEMA {
        report.problem(
            id,
            f,
            Some("schema"),
            "schema",
            format!("unsupported schema {} (expected {ENTRY_SCHEMA})", e.schema),
        );
    }
    if e.id != id {
        report.problem(
            id,
            f,
            Some("id"),
            "id",
            format!("id '{}' does not match the folder '{id}'", e.id),
        );
    }
    if e.display_name.trim().is_empty() {
        report.problem(id, f, Some("display_name"), "schema", "must not be empty");
    }
    if !kinds.contains(&e.kind.as_str()) {
        report.problem(
            id,
            f,
            Some("kind"),
            "kind",
            format!("'{}' is not a device kind ({})", e.kind, kinds.join(", ")),
        );
    }

    let category = category_kind(id);
    if let Some(kind) = category {
        if e.kind != kind {
            report.problem(
                id,
                f,
                Some("kind"),
                "kind",
                format!("a category's kind must be its folder name '{kind}'"),
            );
        }
        if !e.matches.is_empty() {
            report.problem(
                id,
                f,
                Some("match"),
                "match",
                "category entries are chosen by kind and take no match keys",
            );
        }
        if e.inherits.is_some() {
            report.problem(
                id,
                f,
                Some("inherits"),
                "inherits",
                "category entries cannot inherit",
            );
        }
        for (role, set) in [("hero", &e.images.hero), ("tile", &e.images.tile)] {
            match set {
                None => report.problem(
                    id,
                    f,
                    Some(&format!("images.{role}")),
                    "category_image",
                    format!("a category needs a {role} image"),
                ),
                Some(s) if s.tint != Tint::Theme => report.problem(
                    id,
                    f,
                    Some(&format!("images.{role}.tint")),
                    "category_image",
                    "category art is monochrome with tint 'theme'",
                ),
                Some(_) => {}
            }
        }
        if !e.zones.iter().any(|z| z.zone == "*") {
            report.problem(
                id,
                f,
                Some("zones"),
                "category_layout",
                "a category needs a generic zone layout (`\"zone\": \"*\"`)",
            );
        }
    } else if let Some(shape) = shape_name(id) {
        check_shape(id, shape, e, report);
    } else if e.matches.is_empty() {
        report.problem(
            id,
            f,
            Some("match"),
            "match",
            "a device entry needs at least one match key, or it can never be chosen",
        );
    }

    let fan_counts = e.fans.map(|n| n.to_string()).into_iter();
    for n in fan_counts.chain(e.images_by_fans.keys().cloned()) {
        if !matches!(n.as_str(), "1" | "2" | "3" | "4") {
            report.problem(
                id,
                f,
                Some("fans"),
                "fans",
                format!("'{n}': a fan count is 1 to 4"),
            );
        }
    }

    for (i, m) in e.matches.iter().enumerate() {
        let field = format!("match[{i}]");
        if !is_bus(&m.bus) {
            report.problem(
                id,
                f,
                Some(&format!("{field}.bus")),
                "match",
                "bus is lower-case a-z, 0-9 or `_` (e.g. hid, net, os)",
            );
        }
        for (name, v) in [("vid", &m.vid), ("pid", &m.pid)] {
            if !is_hex4(v) {
                report.problem(
                    id,
                    f,
                    Some(&format!("{field}.{name}")),
                    "match",
                    format!("'{v}' must be 4 lower-case hex digits"),
                );
            }
        }
        if m.model.as_deref().is_some_and(|s| s.trim().is_empty()) {
            report.problem(
                id,
                f,
                Some(&format!("{field}.model")),
                "match",
                "model must not be empty (leave it out instead)",
            );
        }
    }

    if let Some(target) = &e.inherits {
        match catalog.entries.get(target.as_str()) {
            Some(t) => {
                if t.entry.as_ref().is_some_and(|t| t.inherits.is_some()) {
                    report.problem(
                        id,
                        f,
                        Some("inherits"),
                        "inherits",
                        format!(
                            "'{target}' inherits another entry itself; only one level is allowed"
                        ),
                    );
                }
            }
            // A pack may inherit the built-in categories it does not ship.
            None if is_pack && category_kind(target).is_some_and(|k| kinds.contains(&k)) => {}
            None => report.problem(
                id,
                f,
                Some("inherits"),
                "inherits",
                format!("inherits '{target}', which is not an entry in this catalog"),
            ),
        }
        if target == id {
            report.problem(
                id,
                f,
                Some("inherits"),
                "inherits",
                "an entry cannot inherit itself",
            );
        }
    }

    // Callouts.
    let mut seen = BTreeSet::new();
    for (i, c) in e.callouts.iter().enumerate() {
        let field = format!("callouts[{i}]");
        if !seen.insert(c.id.as_str()) {
            report.problem(
                id,
                f,
                Some(&format!("{field}.id")),
                "unique",
                format!("duplicate callout id '{}'", c.id),
            );
        }
        if c.label.trim().is_empty() {
            report.problem(
                id,
                f,
                Some(&format!("{field}.label")),
                "schema",
                "must not be empty",
            );
        }
        point(id, &format!("{field}.anchor"), c.anchor, report);
        if let Some(b) = &c.binds
            && !is_binding(b)
        {
            report.problem(
                id,
                f,
                Some(&format!("{field}.binds")),
                "binds",
                format!(
                    "'{b}' must be a property id or prefix (e.g. buttons.4) or zone:<zone-name>"
                ),
            );
        }
    }

    // Connectors.
    let mut seen = BTreeSet::new();
    for (i, c) in e.connectors.iter().enumerate() {
        let field = format!("connectors[{i}]");
        if !seen.insert(c.id.as_str()) {
            report.problem(
                id,
                f,
                Some(&format!("{field}.id")),
                "unique",
                format!("duplicate connector id '{}'", c.id),
            );
        }
        if c.label.trim().is_empty() {
            report.problem(
                id,
                f,
                Some(&format!("{field}.label")),
                "schema",
                "must not be empty",
            );
        }
        if c.zone.as_deref().is_some_and(|z| z.trim().is_empty()) {
            report.problem(
                id,
                f,
                Some(&format!("{field}.zone")),
                "schema",
                "must not be empty (leave it out instead)",
            );
        }
        point(id, &format!("{field}.anchor"), c.anchor, report);
    }

    // Zones.
    let mut seen = BTreeSet::new();
    for (i, z) in e.zones.iter().enumerate() {
        let field = format!("zones[{i}]");
        if z.zone.trim().is_empty() {
            report.problem(
                id,
                f,
                Some(&format!("{field}.zone")),
                "schema",
                "must not be empty",
            );
        }
        if !seen.insert(z.zone.to_lowercase()) {
            report.problem(
                id,
                f,
                Some(&format!("{field}.zone")),
                "unique",
                format!("zone '{}' is listed twice", z.zone),
            );
        }
        let lf = format!("{field}.layout");
        match &z.layout {
            Layout::Points { leds } => {
                if leds.is_empty() {
                    report.problem(
                        id,
                        f,
                        Some(&format!("{lf}.leds")),
                        "layout",
                        "needs at least one position",
                    );
                }
                for (j, p) in leds.iter().enumerate() {
                    point(id, &format!("{lf}.leds[{j}]"), *p, report);
                }
            }
            Layout::Path { points, .. } => {
                if points.len() < 2 {
                    report.problem(
                        id,
                        f,
                        Some(&format!("{lf}.points")),
                        "layout",
                        "a path needs at least two points",
                    );
                }
                for (j, p) in points.iter().enumerate() {
                    point(id, &format!("{lf}.points[{j}]"), *p, report);
                }
            }
            Layout::Area { rect } => {
                let [x, y, w, h] = *rect;
                let ok = [x, y, w, h].iter().all(|v| v.is_finite())
                    && x >= 0.0
                    && y >= 0.0
                    && w > 0.0
                    && h > 0.0
                    && x + w <= 1.0 + 1e-9
                    && y + h <= 1.0 + 1e-9;
                if !ok {
                    report.problem(
                        id,
                        f,
                        Some(&format!("{lf}.rect")),
                        "coordinates",
                        format!("[{x}, {y}, {w}, {h}] must lie within 0..1 with a positive size"),
                    );
                }
            }
        }
    }

    // Licence (warnings only: owner decision 2026-12-12, PLAN §18e).
    match &e.license {
        None => report.warn(
            id,
            f,
            Some("license"),
            "license",
            format!(
                "no license block; record the source and one of {}",
                ALLOWED_LICENSES.join(", ")
            ),
        ),
        Some(l) => {
            if !ALLOWED_LICENSES.contains(&l.spdx.as_str()) {
                report.warn(
                    id,
                    f,
                    Some("license.spdx"),
                    "license",
                    format!(
                        "'{}' is not an allowed licence ({})",
                        l.spdx,
                        ALLOWED_LICENSES.join(", ")
                    ),
                );
            }
            if l.author.trim().is_empty() {
                report.warn(id, f, Some("license.author"), "license", "author is empty");
            }
            if l.source.trim().is_empty() {
                report.warn(id, f, Some("license.source"), "license", "source is empty");
            }
        }
    }
}

/// Two entries must not share their most specific key.
fn check_matches(catalog: &Catalog, report: &mut Report) {
    let mut keys: BTreeMap<(String, String, String, String), Vec<&str>> = BTreeMap::new();
    for (id, loaded) in &catalog.entries {
        let Some(e) = &loaded.entry else { continue };
        for m in &e.matches {
            let key = (
                m.bus.clone(),
                m.vid.to_ascii_lowercase(),
                m.pid.to_ascii_lowercase(),
                m.model.as_deref().unwrap_or("").trim().to_lowercase(),
            );
            keys.entry(key).or_default().push(id);
        }
    }
    for ((bus, vid, pid, model), ids) in keys {
        if ids.len() > 1 {
            let key = if model.is_empty() {
                format!("{bus}:{vid}:{pid}")
            } else {
                format!("{bus}:{vid}:{pid} model '{model}'")
            };
            report.problem(
                ids[0],
                Some(DEVICE_JSON),
                Some("match"),
                "duplicate_match",
                format!("match key {key} is declared by {}", ids.join(" and ")),
            );
        }
    }
}

fn point(id: &str, field: &str, p: Point, report: &mut Report) {
    let [x, y] = p;
    if !(x.is_finite() && y.is_finite() && (0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y)) {
        report.problem(
            id,
            Some(DEVICE_JSON),
            Some(field),
            "coordinates",
            format!("[{x}, {y}] is outside 0..1"),
        );
    }
}

/// `a-z0-9` words joined by single hyphens.
pub(super) fn is_slug(s: &str) -> bool {
    !s.is_empty()
        && s.split('-').all(|w| {
            !w.is_empty()
                && w.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
}

fn is_bus(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

pub(super) fn is_hex4(s: &str) -> bool {
    s.len() == 4
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn is_binding(s: &str) -> bool {
    if let Some(zone) = s.strip_prefix("zone:") {
        return !zone.trim().is_empty();
    }
    !s.is_empty()
        && s.split('.').all(|w| {
            !w.is_empty()
                && w.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        })
}

/// A referenced file name that stays inside the entry folder.
fn safe_relative(file: &str) -> Option<String> {
    if file.is_empty()
        || file.starts_with('/')
        || file.contains('\\')
        || file.contains(':')
        || file
            .split('/')
            .any(|p| p.is_empty() || p == "." || p == "..")
    {
        return None;
    }
    Some(file.to_owned())
}
