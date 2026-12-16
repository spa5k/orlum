// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! The ready-made profiles (openspec change more-effects-and-profiles, design D4): looks people
//! can add to their own profiles. Adding one only writes a profile file; no light changes.

use std::collections::BTreeMap;

use orlum_core::{ParamValue, Rgb, Source};
use orlum_proto::types::ReadyMadeProfile;

/// The profiles `orlum profile starter` adds.
pub const STARTERS: [&str; 4] = ["lights-off", "work", "evening", "gaming"];

/// Every ready-made profile, in the order lists show them.
pub(crate) fn all() -> Vec<ReadyMadeProfile> {
    let mut out = everyday();
    out.extend(nature());
    out.extend(fun());
    out
}

fn everyday() -> Vec<ReadyMadeProfile> {
    vec![
        ready(
            "lights-off",
            "Lights off",
            "power",
            "Every light off",
            Source::Off,
            1.0,
        ),
        ready(
            "work",
            "Work",
            "work",
            "Bright warm white",
            solid("#fff1dc"),
            0.7,
        ),
        ready(
            "focus",
            "Focus",
            "focus",
            "Cool, clear white",
            solid("#dbe9ff"),
            0.8,
        ),
        ready(
            "evening",
            "Evening",
            "moon",
            "Warm light that breathes slowly",
            effect(
                "breathing",
                [
                    ("color", one("#ffb05c")),
                    ("period_s", ParamValue::Number(10.0)),
                    ("min_level", ParamValue::Number(0.5)),
                ],
            ),
            0.35,
        ),
        ready(
            "movie-night",
            "Movie night",
            "film",
            "A dim blue that stays out of the way",
            solid("#1b2cff"),
            0.15,
        ),
        ready(
            "bedtime",
            "Bedtime",
            "sleep",
            "A faint deep orange",
            solid("#ff5a1f"),
            0.08,
        ),
    ]
}

fn nature() -> Vec<ReadyMadeProfile> {
    vec![
        ready(
            "candlelight",
            "Candlelight",
            "fire",
            "A soft, uneven flicker",
            effect("candle", []),
            0.6,
        ),
        ready(
            "fireplace",
            "Fireplace",
            "fire",
            "Flames that rise from the bottom",
            effect("fire", []),
            0.8,
        ),
        ready(
            "sunset",
            "Sunset",
            "sun",
            "Orange, pink and purple drifting by",
            effect(
                "gradient",
                [
                    (
                        "colors",
                        list(&["#ff3d00", "#ff9a00", "#ff2e7e", "#5b2bd9"]),
                    ),
                    ("speed", ParamValue::Number(0.05)),
                ],
            ),
            0.8,
        ),
        ready(
            "ocean",
            "Ocean",
            "water",
            "Slow waves of blue and turquoise",
            effect(
                "aurora",
                [
                    ("colors", list(&["#0030ff", "#008cff", "#00ffd0"])),
                    ("period_s", ParamValue::Number(9.0)),
                ],
            ),
            0.8,
        ),
        ready(
            "northern-lights",
            "Northern lights",
            "star",
            "Green, blue and violet curtains",
            effect("aurora", []),
            0.9,
        ),
        ready(
            "starry-night",
            "Starry night",
            "moon",
            "White stars on a dark blue sky",
            effect("twinkle", []),
            0.8,
        ),
        ready(
            "rainy-day",
            "Rainy day",
            "cloud",
            "Blue drops falling in the dark",
            effect("rain", []),
            0.8,
        ),
        ready(
            "forest",
            "Forest",
            "leaf",
            "Greens with a little sunlight",
            effect(
                "aurora",
                [
                    ("colors", list(&["#0b6b22", "#2fd44f", "#c8ff4a"])),
                    ("period_s", ParamValue::Number(14.0)),
                ],
            ),
            0.8,
        ),
        ready(
            "lava",
            "Lava",
            "fire",
            "Slow red and orange glow",
            effect(
                "aurora",
                [
                    ("colors", list(&["#ff1a00", "#ff7a00", "#8a0000"])),
                    ("period_s", ParamValue::Number(10.0)),
                ],
            ),
            0.8,
        ),
    ]
}

fn fun() -> Vec<ReadyMadeProfile> {
    vec![
        ready(
            "gaming",
            "Gaming",
            "game",
            "A rainbow that runs along the lights",
            effect("rainbow-wave", []),
            1.0,
        ),
        ready(
            "neon",
            "Neon",
            "game",
            "Pink and cyan chasing each other",
            effect(
                "gradient",
                [
                    ("colors", list(&["#ff00c8", "#7a00ff", "#00e5ff"])),
                    ("speed", ParamValue::Number(0.2)),
                ],
            ),
            1.0,
        ),
        ready(
            "party",
            "Party",
            "party",
            "Single lights popping up all over",
            effect("confetti", []),
            1.0,
        ),
        ready(
            "heartbeat",
            "Heartbeat",
            "heart",
            "Two red beats, then a rest",
            effect("heartbeat", []),
            0.9,
        ),
        ready(
            "candy-cane",
            "Candy cane",
            "party",
            "Red and white stripes",
            effect("stripes", [("period_s", ParamValue::Number(3.0))]),
            0.8,
        ),
    ]
}

fn ready(
    name: &str,
    display_name: &str,
    icon: &str,
    description: &str,
    source: Source,
    brightness: f32,
) -> ReadyMadeProfile {
    ReadyMadeProfile {
        name: name.to_owned(),
        display_name: display_name.to_owned(),
        description: description.to_owned(),
        icon: icon.to_owned(),
        source,
        brightness,
    }
}

fn solid(hex: &str) -> Source {
    Source::Static {
        colors: vec![rgb(hex)],
    }
}

fn effect<const N: usize>(id: &str, params: [(&str, ParamValue); N]) -> Source {
    Source::Effect {
        effect_id: id.to_owned(),
        params: params
            .into_iter()
            .map(|(k, v)| (k.to_owned(), v))
            .collect::<BTreeMap<_, _>>(),
    }
}

fn one(hex: &str) -> ParamValue {
    ParamValue::Color(rgb(hex))
}

fn list(hex: &[&str]) -> ParamValue {
    ParamValue::ColorList(hex.iter().map(|h| rgb(h)).collect())
}

/// `#rrggbb` from the tables above; the tests check every one.
fn rgb(hex: &str) -> Rgb {
    orlum_core::parse_color(hex).unwrap_or(Rgb::WHITE)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use orlum_proto::types::{check_profile_display_name, check_profile_icon};

    use super::*;
    use crate::persist::profiles::normalize_name;
    use crate::persist::schema::validate_effect_against_infos;

    #[test]
    fn every_ready_made_profile_can_be_saved_and_shown() {
        let effects = orlum_effects::Registry::builtin().list();
        let id = "virtual:0000:0001:a".parse().expect("id");
        let all = all();
        let names: BTreeSet<_> = all.iter().map(|p| p.name.clone()).collect();
        assert_eq!(names.len(), all.len(), "names are unique");
        assert!(STARTERS.iter().all(|s| names.contains(*s)));
        for p in all {
            assert_eq!(normalize_name(&p.name).expect("name"), p.name);
            check_profile_display_name(&p.display_name).expect("display name");
            check_profile_icon(&p.icon).expect("icon");
            assert!((0.0..=1.0).contains(&p.brightness));
            if let Source::Effect { effect_id, params } = &p.source {
                validate_effect_against_infos(&p.name, &id, effect_id, params, &effects)
                    .expect("effect");
            }
        }
    }

    #[test]
    fn the_source_has_no_color_typos() {
        let text = include_str!("ready_made.rs");
        let mut seen = 0;
        for quoted in text.split("\"#").skip(1) {
            let hex = quoted.split('"').next().unwrap_or_default();
            if hex.len() == 6 {
                orlum_core::parse_color(&format!("#{hex}")).expect(hex);
                seen += 1;
            }
        }
        assert!(seen > 20, "{seen}");
    }
}
