// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! Scene colour previews computed from a saved profile (add-scenes design D4).
//!
//! Pure computation: nothing here talks to a device.

use lightsmith_core::{LinearRgb, Rgb, Source};
use lightsmith_proto::types::ScenePreview;

use crate::hooks::{DesiredSnapshot, EffectProvider};

/// Most colours in a preview.
pub(crate) const PREVIEW_MAX: usize = 16;

/// Shown for a hardware mode without colour params, or an effect that cannot be sampled.
const NEUTRAL_GREY: Rgb = Rgb::new(0x80, 0x80, 0x80);

/// Compute the preview of `snapshot`: colours of every lit device in device-id order, with
/// brightness applied, sampled evenly down to [`PREVIEW_MAX`].
pub(crate) fn compute(
    snapshot: &DesiredSnapshot,
    effects: Option<&dyn EffectProvider>,
) -> ScenePreview {
    let mut colors: Vec<Rgb> = Vec::new();
    for entry in snapshot.values() {
        let brightness = entry.brightness.clamp(0.0, 1.0);
        match &entry.source {
            None | Some(Source::Off) | Some(Source::External) => {}
            Some(Source::Static { colors: list }) => {
                colors.extend(list.iter().map(|c| scale(c.to_linear(), brightness)));
            }
            Some(Source::Effect { effect_id, params }) => {
                match effects.and_then(|p| p.preview(effect_id, params, PREVIEW_MAX)) {
                    Some(frame) => colors.extend(frame.into_iter().map(|c| scale(c, brightness))),
                    None => colors.push(scale(NEUTRAL_GREY.to_linear(), brightness)),
                }
            }
            // The desired-state brightness does not scale hardware modes (the device's own
            // `params.brightness` does), so the preview shows the mode colours as stored.
            Some(Source::HardwareMode { params, .. }) => {
                if params.colors.is_empty() {
                    colors.push(NEUTRAL_GREY);
                } else {
                    colors.extend(params.colors.iter().copied());
                }
            }
        }
    }

    let lights_on = colors.iter().any(|c| *c != Rgb::BLACK);
    if !lights_on {
        return ScenePreview {
            colors: vec![Rgb::BLACK],
            lights_on: false,
        };
    }
    ScenePreview {
        colors: sample_evenly(&colors, PREVIEW_MAX),
        lights_on,
    }
}

fn scale(c: LinearRgb, brightness: f32) -> Rgb {
    LinearRgb::new(c.r * brightness, c.g * brightness, c.b * brightness).to_rgb()
}

/// Pick at most `max` items spread evenly across `items`, keeping the first and last.
fn sample_evenly(items: &[Rgb], max: usize) -> Vec<Rgb> {
    if items.len() <= max {
        return items.to_vec();
    }
    let last = items.len() - 1;
    (0..max)
        .map(|i| items[(i * last + (max - 1) / 2) / (max - 1)])
        .collect()
}
