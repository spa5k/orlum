// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Profile colour previews computed from a saved profile (add-scenes design D4).
//!
//! Pure computation: nothing here talks to a device.

use orlum_core::{LinearRgb, Rgb, Source};
use orlum_proto::types::{ProfileLook, ProfilePreview};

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
) -> ProfilePreview {
    let mut colors: Vec<Rgb> = Vec::new();
    for entry in snapshot.values() {
        let brightness = entry.brightness.clamp(0.0, 1.0);
        match &entry.source {
            None | Some(Source::Off | Source::External) => {}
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
        return ProfilePreview {
            colors: vec![Rgb::BLACK],
            lights_on: false,
            look: None,
        };
    }
    ProfilePreview {
        colors: sample_evenly(&colors, PREVIEW_MAX),
        lights_on,
        look: common_look(snapshot),
    }
}

/// The source every lit device shows, with the first one's brightness; `None` when they differ.
fn common_look(snapshot: &DesiredSnapshot) -> Option<ProfileLook> {
    let mut lit = snapshot.values().filter_map(|e| match &e.source {
        None | Some(Source::Off | Source::External) => None,
        Some(source) => Some((source, e.brightness)),
    });
    let (source, brightness) = lit.next()?;
    lit.all(|(other, _)| other == source).then(|| ProfileLook {
        source: source.clone(),
        brightness,
    })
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hooks::DesiredEntry;

    #[test]
    fn a_look_is_given_only_when_every_lit_device_shows_it() {
        let entry = |source: Source| DesiredEntry {
            source: Some(source),
            brightness: 0.5,
            ..DesiredEntry::default()
        };
        let solid = |c: Rgb| entry(Source::Static { colors: vec![c] });
        let of = |entries: Vec<DesiredEntry>| {
            let snapshot = (0u32..)
                .zip(entries)
                .map(|(i, e)| (format!("virtual:0000:0001:d{i}").parse().expect("id"), e))
                .collect();
            compute(&snapshot, None).look
        };
        let red = solid(Rgb::new(255, 0, 0));
        let look = of(vec![red.clone(), entry(Source::Off), red.clone()]).expect("same");
        assert_eq!(Some(look.source), red.source);
        assert_eq!(look.brightness, 0.5);
        assert_eq!(of(vec![red, solid(Rgb::new(0, 0, 255))]), None);
        assert_eq!(of(vec![entry(Source::Off)]), None);
    }
}
