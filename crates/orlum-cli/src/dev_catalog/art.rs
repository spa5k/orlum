// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! SVG subset and PNG checks (design D5): forbidden content, size, theme token colours,
//! image aspect, and a soft vendor-name scan.

use std::path::Path;

use super::Report;

/// Largest SVG accepted.
const MAX_SVG_BYTES: u64 = 256 * 1024;
/// Largest PNG accepted.
const MAX_PNG_BYTES: u64 = 1024 * 1024;
/// Longest PNG side accepted, in pixels.
const MAX_PNG_SIDE: u32 = 2048;
/// Allowed aspect deviation (2 %).
const ASPECT_TOLERANCE: f64 = 0.02;

/// Theme token colours (design D5): outline, surface, raised, detail, lit area.
pub(super) const TOKENS: &[&str] = &["#010101", "#020202", "#030303", "#040404", "#050505"];

/// Elements a catalog SVG must not contain.
const FORBIDDEN_ELEMENTS: &[&str] = &[
    "script",
    "foreignObject",
    "image",
    "feImage",
    "style",
    "text",
    "tspan",
    "textPath",
    "animate",
    "animateMotion",
    "animateTransform",
    "animateColor",
    "set",
    "discard",
    "iframe",
    "video",
    "audio",
    "canvas",
    "object",
    "embed",
];

/// Paint attributes whose values must be theme tokens when `tint` is `theme`.
const PAINT_ATTRS: &[&str] = &[
    "fill",
    "stroke",
    "stop-color",
    "flood-color",
    "lighting-color",
    "color",
];

/// Shapes that paint with the default black fill unless a fill is set on them or an
/// ancestor.
const SHAPES: &[&str] = &[
    "path", "rect", "circle", "ellipse", "polygon", "polyline", "line",
];

/// Vendor names that should not appear in art (soft scan; warning only).
const VENDOR_WORDS: &[&str] = &[
    "msi",
    "razer",
    "hyperx",
    "logitech",
    "corsair",
    "asus",
    "rog",
    "nvidia",
    "geforce",
    "radeon",
    "amd",
    "intel",
    "steelseries",
    "gigabyte",
    "aorus",
    "nzxt",
    "coolermaster",
    "thermaltake",
    "roccat",
    "glorious",
    "pixart",
    "hp",
];

/// How a file is used by the entries that reference it.
#[derive(Debug)]
pub(super) struct FileUse {
    /// The first entry that references it.
    pub entry: String,
    /// Path relative to that entry.
    pub rel: String,
    /// Referenced from an image set with `tint: theme`.
    pub theme_tint: bool,
    /// `(field, aspect)` of every image set that references it.
    pub aspects: Vec<(String, f64)>,
}

/// Check one referenced art file.
pub(super) fn check_file(path: &Path, u: &FileUse, report: &mut Report) {
    let lower = u.rel.to_ascii_lowercase();
    let size = match std::fs::symlink_metadata(path) {
        Ok(m) if !m.file_type().is_file() => {
            report.problem(
                &u.entry,
                Some(&u.rel),
                None,
                "file_type",
                "art must be a regular file",
            );
            return;
        }
        Ok(m) => m.len(),
        Err(e) => {
            report.problem(&u.entry, Some(&u.rel), None, "read", e.to_string());
            return;
        }
    };
    if Path::new(&lower)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("svg"))
    {
        if size > MAX_SVG_BYTES {
            report.problem(
                &u.entry,
                Some(&u.rel),
                None,
                "svg_size",
                format!(
                    "{size} bytes; SVG files are at most {} KiB",
                    MAX_SVG_BYTES / 1024
                ),
            );
            return;
        }
        match std::fs::read_to_string(path) {
            Ok(text) => check_svg(&text, u, report),
            Err(e) => report.problem(&u.entry, Some(&u.rel), None, "read", e.to_string()),
        }
    } else if Path::new(&lower)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
    {
        if size > MAX_PNG_BYTES {
            report.problem(
                &u.entry,
                Some(&u.rel),
                None,
                "png_size",
                format!("{size} bytes; PNG files are at most 1 MiB"),
            );
            return;
        }
        match std::fs::read(path) {
            Ok(bytes) => check_png(&bytes, u, report),
            Err(e) => report.problem(&u.entry, Some(&u.rel), None, "read", e.to_string()),
        }
    }
}

fn check_svg(text: &str, u: &FileUse, report: &mut Report) {
    let (entry, file) = (u.entry.as_str(), Some(u.rel.as_str()));
    if text.contains("<!DOCTYPE") || text.contains("<!ENTITY") {
        report.problem(
            entry,
            file,
            None,
            "svg_subset",
            "DOCTYPE and entity declarations are not allowed",
        );
        return;
    }
    let doc = match roxmltree::Document::parse(text) {
        Ok(d) => d,
        Err(e) => {
            report.problem(
                entry,
                file,
                None,
                "svg_parse",
                format!("not well-formed XML: {e}"),
            );
            return;
        }
    };
    let root = doc.root_element();
    if root.tag_name().name() != "svg" {
        report.problem(
            entry,
            file,
            None,
            "svg_parse",
            "the root element must be <svg>",
        );
        return;
    }

    let mut vendor_hits: Vec<String> = Vec::new();
    for node in doc.descendants() {
        if node.is_comment() {
            scan_words(node.text().unwrap_or(""), &mut vendor_hits);
            continue;
        }
        if !node.is_element() {
            continue;
        }
        let name = node.tag_name().name();
        if FORBIDDEN_ELEMENTS.contains(&name) {
            report.problem(
                entry,
                file,
                None,
                "svg_subset",
                format!("<{name}> is not allowed"),
            );
            continue;
        }
        if matches!(name, "title" | "desc") {
            scan_words(node.text().unwrap_or(""), &mut vendor_hits);
        }
        for attr in node.attributes() {
            let an = attr.name();
            let value = attr.value().trim();
            if an.to_ascii_lowercase().starts_with("on") {
                report.problem(
                    entry,
                    file,
                    None,
                    "svg_subset",
                    format!("event attribute '{an}' on <{name}> is not allowed"),
                );
            } else if an == "href" && !value.starts_with('#') {
                report.problem(
                    entry,
                    file,
                    None,
                    "svg_subset",
                    format!(
                        "<{name}> references '{value}'; only local `#id` references are allowed"
                    ),
                );
            } else if an == "style" {
                report.problem(entry, file, None, "svg_subset", format!("style attribute on <{name}>; use presentation attributes (fill, stroke, ...)"));
            } else if value.contains("url(") && !value.contains("url(#") {
                report.problem(
                    entry,
                    file,
                    None,
                    "svg_subset",
                    format!("{an}=\"{value}\" on <{name}> is an external reference"),
                );
            }
            if an == "id" {
                scan_words(value, &mut vendor_hits);
            }
            if u.theme_tint && PAINT_ATTRS.contains(&an) && !is_token_paint(value) {
                report.problem(
                    entry,
                    file,
                    None,
                    "svg_tokens",
                    format!("{an}=\"{value}\" on <{name}>; tint 'theme' art uses only {}, none, or url(#id)", TOKENS.join(", ")),
                );
            }
        }
        if u.theme_tint && SHAPES.contains(&name) {
            let has_fill = node
                .ancestors()
                .any(|a| a.is_element() && a.attribute("fill").is_some());
            if !has_fill {
                report.problem(
                    entry,
                    file,
                    None,
                    "svg_tokens",
                    format!("<{name}> has no fill on itself or a parent, so it paints black; set fill to a token or none"),
                );
            }
        }
    }
    if !vendor_hits.is_empty() {
        vendor_hits.sort();
        vendor_hits.dedup();
        report.warn(
            entry,
            file,
            None,
            "vendor_name",
            format!(
                "mentions {}; catalog art must not carry vendor names, logos or trademarks",
                vendor_hits.join(", ")
            ),
        );
    }

    match svg_aspect(&root) {
        Some(actual) => compare_aspects(actual, u, report),
        None => report.problem(
            entry,
            file,
            None,
            "aspect",
            "the <svg> element needs a viewBox (or numeric width and height)",
        ),
    }
}

fn is_token_paint(value: &str) -> bool {
    let v = value.to_ascii_lowercase();
    v == "none" || v.starts_with("url(#") || TOKENS.contains(&v.as_str())
}

fn scan_words(text: &str, hits: &mut Vec<String>) {
    for word in text
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
    {
        let w = word.to_ascii_lowercase();
        if VENDOR_WORDS.contains(&w.as_str()) {
            hits.push(w);
        }
    }
}

fn svg_aspect(root: &roxmltree::Node<'_, '_>) -> Option<f64> {
    if let Some(vb) = root.attribute("viewBox") {
        let nums: Vec<f64> = vb
            .split(|c: char| c == ',' || c.is_whitespace())
            .filter(|s| !s.is_empty())
            .filter_map(|s| s.parse().ok())
            .collect();
        if let [_, _, w, h] = nums[..]
            && w > 0.0
            && h > 0.0
        {
            return Some(w / h);
        }
        return None;
    }
    let num = |name: &str| -> Option<f64> {
        root.attribute(name)?
            .trim()
            .trim_end_matches("px")
            .parse()
            .ok()
    };
    let (w, h) = (num("width")?, num("height")?);
    (w > 0.0 && h > 0.0).then_some(w / h)
}

fn compare_aspects(actual: f64, u: &FileUse, report: &mut Report) {
    for (field, declared) in &u.aspects {
        if *declared > 0.0 && ((actual - declared) / declared).abs() > ASPECT_TOLERANCE {
            report.problem(
                &u.entry,
                Some(&u.rel),
                Some(field),
                "aspect",
                format!("the image is {actual:.3} wide per unit of height but the entry declares aspect {declared}"),
            );
        }
    }
}

fn check_png(bytes: &[u8], u: &FileUse, report: &mut Report) {
    let (entry, file) = (u.entry.as_str(), Some(u.rel.as_str()));
    const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
    if bytes.len() < 33 || &bytes[..8] != SIGNATURE || &bytes[12..16] != b"IHDR" {
        report.problem(entry, file, None, "png_header", "not a PNG file");
        return;
    }
    let be = |i: usize| u32::from_be_bytes([bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]);
    let (w, h) = (be(16), be(20));
    let color_type = bytes[25];
    if w == 0 || h == 0 {
        report.problem(entry, file, None, "png_header", "zero-sized image");
        return;
    }
    if w.max(h) > MAX_PNG_SIDE {
        report.problem(
            entry,
            file,
            None,
            "png_size",
            format!("{w} x {h} px; the long side is at most {MAX_PNG_SIDE} px"),
        );
    }
    if color_type != 4 && color_type != 6 {
        report.warn(
            entry,
            file,
            None,
            "png_alpha",
            "PNG has no alpha channel; catalog art should have a transparent background",
        );
    }
    // Walk the chunks for an embedded ICC profile (art should be plain sRGB).
    let mut i = 8;
    while i + 8 <= bytes.len() {
        let len = be(i) as usize;
        let kind = &bytes[i + 4..i + 8];
        if kind == b"iCCP" {
            report.warn(
                entry,
                file,
                None,
                "png_srgb",
                "PNG embeds an ICC profile; save it as plain sRGB",
            );
        }
        if kind == b"IEND" {
            break;
        }
        i = i.saturating_add(12).saturating_add(len);
    }
    compare_aspects(f64::from(w) / f64::from(h), u, report);
}
