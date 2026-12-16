// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Render each built-in effect over 500 LEDs (mvp-04-effects-profiles 3.7).
//!
//! `cargo bench -p orlum-effects --bench render`

use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use orlum_core::{LedPos, LinearRgb};
use orlum_effects::{NormalizedParams, Registry};

const LEDS: usize = 500;

/// A 25 x 20 grid spanning the unit square, as a layout of 500 LEDs looks to an effect.
fn grid() -> Vec<LedPos> {
    (0..LEDS)
        .map(|i| LedPos {
            x: (i % 25) as f32 / 24.0,
            y: (i / 25) as f32 / 19.0,
        })
        .collect()
}

#[expect(
    clippy::expect_used,
    reason = "bench setup: the built-ins accept their defaults"
)]
fn render(c: &mut Criterion) {
    let registry = Registry::builtin();
    let layout = grid();
    let mut out = vec![LinearRgb::BLACK; LEDS];
    let mut group = c.benchmark_group("render_500");
    for info in registry.list() {
        let mut effect = registry
            .create(&info.id, &NormalizedParams::new())
            .expect("a built-in effect with its defaults");
        let mut t = 0.0;
        group.bench_function(&info.id, |b| {
            b.iter(|| {
                t += 1.0 / 60.0;
                effect.render(black_box(t), black_box(&layout), black_box(&mut out));
            });
        });
    }
    group.finish();
}

criterion_group!(benches, render);
criterion_main!(benches);
