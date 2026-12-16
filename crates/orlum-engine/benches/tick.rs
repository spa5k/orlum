// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! One full effect tick for each built-in (mvp-04-effects-profiles 5.7): render 500 LEDs,
//! slice them into 5 device workers of 100 LEDs, and have each worker apply brightness,
//! encode and write its frame.
//!
//! `cargo bench -p orlum-engine --bench tick`

use criterion::{Criterion, criterion_group, criterion_main};
use orlum_core::OutputFormat;
use orlum_effects::{NormalizedParams, Registry};
use orlum_engine::bench::{WorkerSlots, strip};
use orlum_engine::effect_host::TickBench;

const DEVICES: usize = 5;
const LEDS_EACH: usize = 100;

#[expect(
    clippy::expect_used,
    reason = "bench setup: fixed valid devices, and the built-ins accept their defaults"
)]
fn tick(c: &mut Criterion) {
    let registry = Registry::builtin();
    let mut group = c.benchmark_group("tick_5x100");
    for info in registry.list() {
        let devices = (0..DEVICES)
            .map(|i| strip(&format!("bench{i}"), LEDS_EACH, OutputFormat::Rgb))
            .collect::<Result<_, _>>()
            .expect("valid bench devices");
        let mut slots = WorkerSlots::new(devices, 0.8);
        let targets = slots
            .infos()
            .iter()
            .cloned()
            .zip(slots.sinks().iter().cloned())
            .collect();
        let effect = registry
            .create(&info.id, &NormalizedParams::new())
            .expect("a built-in effect with its defaults");
        let mut host = TickBench::new(effect, targets);
        group.bench_function(&info.id, |b| {
            b.iter(|| {
                host.tick();
                slots.drain();
            });
        });
        assert!(
            slots.frames_written() > 0,
            "{}: no frame reached a device",
            info.id
        );
    }
    group.finish();
}

criterion_group!(benches, tick);
criterion_main!(benches);
