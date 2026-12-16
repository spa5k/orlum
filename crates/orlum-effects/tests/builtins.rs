// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! What every built-in effect must do, and the frames the Windows app's previews must match.
#![expect(
    clippy::unwrap_used,
    reason = "test code: a failure here is the test failing"
)]

use std::collections::BTreeMap;
use std::path::Path;

use orlum_core::{LedPos, LinearRgb, ParamKind, ParamValue, Rgb};
use orlum_effects::{Effect, NormalizedParams, Registry, validate};
use serde_json::{Value, json};

/// Effect ids in contract order (`openspec/config.yaml`).
const IDS: [&str; 18] = [
    "static",
    "breathing",
    "spectrum-cycle",
    "rainbow-wave",
    "gradient",
    "color-fade",
    "heartbeat",
    "candle",
    "fire",
    "aurora",
    "rain",
    "twinkle",
    "ripple",
    "comet",
    "scanner",
    "stripes",
    "color-wipe",
    "confetti",
];

fn strip(n: usize) -> Vec<LedPos> {
    (0..n)
        .map(|i| LedPos {
            x: (i as f32 + 0.5) / n as f32,
            y: 0.5,
        })
        .collect()
}

fn grid(w: usize, h: usize) -> Vec<LedPos> {
    (0..w * h)
        .map(|i| LedPos {
            x: ((i % w) as f32 + 0.5) / w as f32,
            y: ((i / w) as f32 + 0.5) / h as f32,
        })
        .collect()
}

fn make(id: &str, params: &Value) -> Box<dyn Effect> {
    let registry = Registry::builtin();
    let raw: BTreeMap<String, Value> = serde_json::from_value(params.clone()).unwrap();
    let params = validate(registry.info(id).unwrap(), &raw).unwrap();
    registry.create(id, &params).unwrap()
}

fn frame(effect: &mut dyn Effect, t: f64, layout: &[LedPos]) -> Vec<LinearRgb> {
    let mut out = vec![LinearRgb::BLACK; layout.len()];
    effect.render(t, layout, &mut out);
    out
}

fn luminance(c: LinearRgb) -> f64 {
    0.2126 * f64::from(c.r) + 0.7152 * f64::from(c.g) + 0.0722 * f64::from(c.b)
}

#[test]
fn ids_are_the_contract() {
    let ids: Vec<String> = Registry::builtin()
        .list()
        .into_iter()
        .map(|i| i.id)
        .collect();
    assert_eq!(ids, IDS);
}

#[test]
fn every_effect_is_lit_at_the_start_and_stays_in_range() {
    let layout = grid(12, 5);
    for info in Registry::builtin().list() {
        let mut effect = make(&info.id, &json!({}));
        let lit = frame(effect.as_mut(), 0.0, &layout)
            .iter()
            .filter(|c| luminance(**c) > 0.02)
            .count();
        assert!(lit > 2, "{} starts dark: {lit} lights lit", info.id);
        for t in [0.0, 0.4, 17.3, 1e7, -3.0, f64::NAN] {
            for c in frame(effect.as_mut(), t, &layout) {
                let legal = |v: f32| (0.0..=1.0).contains(&v);
                assert!(
                    legal(c.r) && legal(c.g) && legal(c.b),
                    "{} at {t}: {c:?}",
                    info.id
                );
            }
        }
    }
}

#[test]
fn animated_effects_move_and_every_parameter_matters() {
    let layout = grid(12, 5);
    let registry = Registry::builtin();
    for info in registry.list() {
        let mut plain = make(&info.id, &json!({}));
        let at = |e: &mut dyn Effect| -> Vec<Vec<LinearRgb>> {
            [0.3, 1.1, 2.9].map(|t| frame(e, t, &layout)).to_vec()
        };
        let base = at(plain.as_mut());
        assert_eq!(
            plain.is_animated(),
            base[0] != base[1] || base[1] != base[2],
            "{}",
            info.id
        );
        for spec in &info.params {
            let other = match &spec.kind {
                ParamKind::Color => ParamValue::Color(Rgb::new(10, 200, 30)),
                ParamKind::ColorList { .. } => {
                    ParamValue::ColorList(vec![Rgb::new(10, 200, 30), Rgb::new(1, 2, 3)])
                }
                ParamKind::Number { min, max, .. } => {
                    let ParamValue::Number(now) = spec.default else {
                        panic!("number default")
                    };
                    ParamValue::Number(if now == *max { *min } else { *max })
                }
                ParamKind::Enum { options } => ParamValue::Enum(options[0].clone()),
                ParamKind::Bool => continue,
            };
            if other == spec.default {
                continue;
            }
            let params = NormalizedParams::from([(spec.key.clone(), other)]);
            let mut changed = registry.create(&info.id, &params).unwrap();
            assert_ne!(at(changed.as_mut()), base, "{}.{}", info.id, spec.key);
        }
        assert!(
            plain
                .set_param("nonsense", &ParamValue::Number(1.0))
                .is_err(),
            "{}",
            info.id
        );
    }
}

/// No light flashes more than three times in any second (WCAG 2.3.1), at the fastest setting and
/// in the starkest colors, so no group of lights can either. A flash is the brightness going up
/// and back down by a tenth of full or more.
#[test]
fn no_effect_flashes_more_than_three_times_a_second() {
    const FPS: usize = 60;
    for layout in [strip(1), strip(10), grid(12, 5)] {
        for info in Registry::builtin().list() {
            let mut params = serde_json::Map::new();
            for spec in &info.params {
                match &spec.kind {
                    ParamKind::Number { min, .. } if spec.key == "period_s" => {
                        params.insert(spec.key.clone(), json!(min));
                    }
                    ParamKind::Number { max, .. } if spec.key == "speed" => {
                        params.insert(spec.key.clone(), json!(max));
                    }
                    ParamKind::Number { .. } if spec.key == "min_level" => {
                        params.insert(spec.key.clone(), json!(0.0));
                    }
                    ParamKind::Color => {
                        let c = if spec.key == "background" {
                            "#000000"
                        } else {
                            "#ffffff"
                        };
                        params.insert(spec.key.clone(), json!(c));
                    }
                    _ => {}
                }
            }
            let mut effect = make(&info.id, &Value::Object(params));
            let frames: Vec<Vec<LinearRgb>> = (0..FPS * 20)
                .map(|i| frame(effect.as_mut(), i as f64 / FPS as f64, &layout))
                .collect();
            for led in 0..layout.len() {
                let levels: Vec<f64> = frames.iter().map(|f| luminance(f[led])).collect();
                let worst = levels.windows(FPS).map(flashes).max().unwrap();
                assert!(worst <= 3, "{}, light {led}: {worst}", info.id);
            }
        }
    }
}

/// Pairs of opposing changes of at least a tenth.
fn flashes(levels: &[f64]) -> usize {
    const STEP: f64 = 0.1;
    let first = levels.first().copied().unwrap_or_default();
    let (mut low, mut high) = (first, first);
    let mut rising = None;
    let mut turns = 0;
    for &v in levels {
        low = low.min(v);
        high = high.max(v);
        if rising != Some(true) && v - low >= STEP {
            (rising, high, turns) = (Some(true), v, turns + 1);
        } else if rising != Some(false) && high - v >= STEP {
            (rising, low, turns) = (Some(false), v, turns + 1);
        }
    }
    turns / 2
}

#[test]
fn flashes_counts_ups_and_downs() {
    assert_eq!(flashes(&[0.5; 60]), 0);
    assert_eq!(flashes(&[0.0, 1.0, 0.0, 1.0, 0.0]), 2);
    assert_eq!(flashes(&[0.0, 0.05, 0.0, 0.05, 0.0]), 0);
    assert_eq!(flashes(&[0.0, 0.2, 0.4, 0.6, 0.8]), 0);
}

/// Frames of every effect, also checked by the Windows app (`EffectFramesTests.cs`), which draws
/// its previews with its own copy of the maths. After changing an effect on purpose, run
/// `ORLUM_BLESS=1 cargo test -p orlum-effects` and change the app to match.
#[test]
fn frames_match_testdata() {
    let cases: Vec<(&str, Value)> = IDS
        .iter()
        .map(|id| (*id, json!({})))
        .chain([
            ("breathing", json!({"color": "#4080ff", "period_s": 2, "min_level": 0.2})),
            ("rainbow-wave", json!({"wavelength": 0.5, "direction": "up"})),
            ("gradient", json!({"colors": ["#ff0000", "#00ff00", "#0000ff"], "speed": 0.25})),
            ("color-fade", json!({"colors": ["#ff0000", "#000000"], "period_s": 1.5})),
            ("heartbeat", json!({"color": "#ffffff", "period_s": 2, "min_level": 0})),
            ("candle", json!({"color": "#ffd0a0", "period_s": 5, "min_level": 0.1})),
            ("fire", json!({"colors": ["#0000ff", "#00ffff"], "height": 1, "period_s": 3})),
            ("aurora", json!({"colors": ["#ff0000", "#ffff00"], "period_s": 4})),
            ("rain", json!({"background": "#202020", "density": 1, "period_s": 3})),
            ("twinkle", json!({"background": "#400000", "density": 0.8})),
            ("ripple", json!({"color": "#ff8000", "width": 0.6})),
            ("comet", json!({"background": "#001020", "tail": 0.8, "direction": "down"})),
            ("comet", json!({"direction": "left"})),
            ("scanner", json!({"width": 0.5, "direction": "vertical"})),
            ("stripes", json!({"colors": ["#ff0000", "#00ff00", "#0000ff"], "width": 0.1, "direction": "up"})),
            ("color-wipe", json!({"direction": "left", "period_s": 3})),
            ("confetti", json!({"colors": ["#ffffff", "#ff00ff"], "density": 1})),
        ])
        .collect();
    let mut frames = Vec::new();
    for (id, params) in &cases {
        for (w, h) in [(7, 1), (5, 3)] {
            let layout = if h == 1 { strip(w) } else { grid(w, h) };
            let mut effect = make(id, params);
            for t in [0.0, 0.85, 7.3, 4321.1] {
                let colors: Vec<String> = frame(effect.as_mut(), t, &layout)
                    .into_iter()
                    .map(|c| c.to_rgb().to_string())
                    .collect();
                frames.push(json!({
                    "effect": id, "params": params, "width": w, "height": h, "t": t,
                    "colors": colors,
                }));
            }
        }
    }
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/frames.json");
    let lines: Vec<String> = frames.iter().map(Value::to_string).collect();
    let text = format!("[\n{}\n]\n", lines.join(",\n"));
    if std::env::var_os("ORLUM_BLESS").is_some() {
        std::fs::write(&path, text).unwrap();
        return;
    }
    let saved = std::fs::read_to_string(&path).unwrap();
    assert!(
        saved.replace("\r\n", "\n") == text,
        "an effect draws other frames than testdata/frames.json (see this test's comment)"
    );
}
