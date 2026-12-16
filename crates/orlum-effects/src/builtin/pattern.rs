// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Deterministic building blocks for patterns: random values that depend only on their inputs,
//! smooth noise, and color mixing.
//!
//! The Windows app draws its previews with a copy of this maths
//! (`ui/windows/Orlum.App.Core/Services/EffectPreview.Patterns.cs`); `testdata/frames.json` holds both
//! to the same frames. Change them together.

use orlum_core::{LedPos, LinearRgb};

use crate::builtin::params::Heading;
use crate::color_math::Oklab;

/// Periods passed at `t` (0 for a time that is not a number).
#[inline]
pub(crate) fn cycles(t: f64, period_s: f64) -> f64 {
    if t.is_finite() { t / period_s } else { 0.0 }
}

/// The part of `v` above the whole number below it, in `[0, 1)`.
#[inline]
pub(crate) fn fract(v: f64) -> f64 {
    v - v.floor()
}

/// `v` in the precision colors are kept in.
#[inline]
#[expect(
    clippy::cast_possible_truncation,
    reason = "a color has no use for the digits that are lost"
)]
pub(crate) fn narrow(v: f64) -> f32 {
    v as f32
}

/// The whole number at or below `v`, wrapped into 32 bits, to seed [`hash`].
#[inline]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "wrapping is the point: any 32 bits are a good seed"
)]
pub(crate) fn cell(v: f64) -> u32 {
    v.floor() as i64 as u32
}

/// A value in `[0, 1)` that looks random but is always the same for the same inputs.
#[inline]
pub(crate) fn hash(a: u32, b: u32, seed: u32) -> f64 {
    let mut h =
        a.wrapping_mul(0x9E37_79B1) ^ b.wrapping_mul(0x85EB_CA77) ^ seed.wrapping_mul(0xC2B2_AE3D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^= h >> 15;
    f64::from(h) / 4_294_967_296.0
}

/// Ease in and out over `[0, 1]`; clamped outside.
#[inline]
pub(crate) fn smooth(v: f64) -> f64 {
    let v = v.clamp(0.0, 1.0);
    v * v * (3.0 - 2.0 * v)
}

/// Smooth random hills in `[0, 1)`, about one per unit in each direction.
pub(crate) fn noise(x: f64, y: f64, seed: u32) -> f64 {
    let (cx, cy) = (cell(x), cell(y));
    let (fx, fy) = (smooth(fract(x)), smooth(fract(y)));
    let at = |dx: u32, dy: u32| hash(cx.wrapping_add(dx), cy.wrapping_add(dy), seed);
    let top = at(0, 0) + (at(1, 0) - at(0, 0)) * fx;
    let bottom = at(0, 1) + (at(1, 1) - at(0, 1)) * fx;
    top + (bottom - top) * fy
}

/// A light's position, with 0 for a coordinate that is not a number.
#[inline]
pub(crate) fn xy(pos: LedPos) -> (f64, f64) {
    let clean = |v: f32| if v.is_finite() { f64::from(v) } else { 0.0 };
    (clean(pos.x), clean(pos.y))
}

/// How far along `heading` a light is, in `[0, 1]`.
#[inline]
pub(crate) fn along(heading: Heading, pos: LedPos) -> f64 {
    let (x, y) = xy(pos);
    match heading {
        Heading::Right => x,
        Heading::Left => 1.0 - x,
        Heading::Down => y,
        Heading::Up => 1.0 - y,
    }
}

/// Brightness of a moving dot with a fading tail: `behind` is how far behind the head the light
/// is (negative is ahead of it).
#[inline]
pub(crate) fn tail(behind: f64, length: f64) -> f64 {
    const EDGE: f64 = 0.04;
    if behind < 0.0 {
        (1.0 + behind / EDGE).max(0.0)
    } else {
        let k = (1.0 - behind / length).max(0.0);
        k * k
    }
}

/// `color` dimmed to `level`.
#[inline]
pub(crate) fn dim(color: LinearRgb, level: f64) -> LinearRgb {
    let k = narrow(level);
    LinearRgb::new(color.r * k, color.g * k, color.b * k)
}

/// `a` turning into `b` as `k` goes from 0 to 1, in linear light.
#[inline]
pub(crate) fn mix(a: LinearRgb, b: LinearRgb, k: f64) -> LinearRgb {
    let k = narrow(k);
    LinearRgb::new(
        a.r + (b.r - a.r) * k,
        a.g + (b.g - a.g) * k,
        a.b + (b.b - a.b) * k,
    )
}

/// The color at `u` in `[0, 1]` along `stops`, first to last.
pub(crate) fn ramp(stops: &[Oklab], u: f64) -> LinearRgb {
    let last = stops.len().saturating_sub(1) as f64;
    let scaled = u.clamp(0.0, 1.0) * last;
    let (from, to) = (turn(stops, scaled), turn(stops, (scaled + 1.0).min(last)));
    from.lerp(to, narrow(fract(scaled))).to_linear()
}

/// The color at `u` around `stops`, where the last leads back to the first; one turn per unit.
pub(crate) fn ring(stops: &[Oklab], u: f64) -> LinearRgb {
    let scaled = fract(u) * stops.len() as f64;
    let (from, to) = (turn(stops, scaled), turn(stops, scaled + 1.0));
    from.lerp(to, narrow(fract(scaled))).to_linear()
}

/// The item of `list` whose turn it is at `step`, which may be negative; the list repeats.
#[inline]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "rem_euclid leaves a whole number from 0 to below the length"
)]
pub(crate) fn turn<T: Copy + Default>(list: &[T], step: f64) -> T {
    let i = step.floor().rem_euclid(list.len() as f64) as usize;
    list.get(i).copied().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_and_noise_stay_in_range_and_repeat() {
        for i in 0..2000u32 {
            let h = hash(i, i / 7, 3);
            assert!((0.0..1.0).contains(&h), "{h}");
            let n = noise(f64::from(i) * 0.137 - 90.0, f64::from(i) * 0.011, 5);
            assert!((0.0..1.0).contains(&n), "{n}");
        }
        assert_eq!(hash(4, 5, 6), hash(4, 5, 6));
        assert_ne!(hash(4, 5, 6), hash(5, 4, 6));
    }

    #[test]
    fn steps_below_zero_wrap() {
        assert_eq!(turn(&[5, 6, 7], -0.5), 7);
        assert_eq!(turn(&[5, 6, 7], 3.2), 5);
        assert_eq!(turn::<u8>(&[], 1.0), 0);
        assert!((fract(-0.25) - 0.75).abs() < 1e-12);
    }

    #[test]
    fn a_tail_fades_behind_the_head_only() {
        assert_eq!(tail(0.0, 0.5), 1.0);
        assert_eq!(tail(0.5, 0.5), 0.0);
        assert_eq!(tail(-0.1, 0.5), 0.0);
        assert!(tail(0.1, 0.5) > tail(0.2, 0.5));
    }
}
