// SPDX-License-Identifier: GPL-3.0-or-later
//! Hand-written Oklab and HSV color space conversions in linear light.

use orlum_core::LinearRgb;

/// Perceptually uniform Oklab color (Björn Ottosson, 2020).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct Oklab {
    pub l: f32,
    pub a: f32,
    pub b: f32,
}

impl Oklab {
    /// Convert linear sRGB to Oklab.
    #[inline]
    pub(crate) fn from_linear(c: LinearRgb) -> Self {
        let l = 0.412_221_47 * c.r + 0.536_332_55 * c.g + 0.051_445_995 * c.b;
        let m = 0.211_903_5 * c.r + 0.680_699_5 * c.g + 0.107_396_96 * c.b;
        let s = 0.088_302_46 * c.r + 0.281_718_84 * c.g + 0.629_978_7 * c.b;

        let l_ = l.cbrt();
        let m_ = m.cbrt();
        let s_ = s.cbrt();

        Self {
            l: 0.210_454_26 * l_ + 0.793_617_8 * m_ - 0.004_072_047 * s_,
            a: 1.977_998_5 * l_ - 2.428_592_2 * m_ + 0.450_593_7 * s_,
            b: 0.025_904_037 * l_ + 0.782_771_77 * m_ - 0.808_675_77 * s_,
        }
    }

    /// Convert Oklab to linear sRGB, clamped to `[0.0, 1.0]`.
    #[inline]
    pub(crate) fn to_linear(self) -> LinearRgb {
        let l_ = self.l + 0.396_337_78 * self.a + 0.215_803_76 * self.b;
        let m_ = self.l - 0.105_561_346 * self.a - 0.063_854_17 * self.b;
        let s_ = self.l - 0.089_484_18 * self.a - 1.291_485_5 * self.b;

        let l = l_ * l_ * l_;
        let m = m_ * m_ * m_;
        let s = s_ * s_ * s_;

        LinearRgb {
            r: (4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s).clamp(0.0, 1.0),
            g: (-1.268_438 * l + 2.609_757_4 * m - 0.341_319_38 * s).clamp(0.0, 1.0),
            b: (-0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s).clamp(0.0, 1.0),
        }
    }

    /// Linearly interpolate between two Oklab colors.
    #[inline]
    pub(crate) fn lerp(self, other: Self, t: f32) -> Self {
        Self {
            l: self.l + (other.l - self.l) * t,
            a: self.a + (other.a - self.a) * t,
            b: self.b + (other.b - self.b) * t,
        }
    }
}

/// Exact IEC 61966-2-1 sRGB EOTF for a single channel in `[0.0, 1.0]`.
#[inline]
pub(crate) fn srgb_channel_to_linear(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.040_45 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Convert an HSV hue (in turns, where `0.0` = red, `1/3` = green, `2/3` = blue)
/// at full saturation (`S = 1`) and full value (`V = 1`) in sRGB primaries to linear RGB.
#[inline]
pub(crate) fn hsv_hue_to_linear(hue_turns: f32) -> LinearRgb {
    let h = if hue_turns.is_finite() {
        hue_turns.rem_euclid(1.0)
    } else {
        0.0
    };
    let sector = h * 6.0;
    if sector < 1.0 {
        LinearRgb::new(1.0, srgb_channel_to_linear(sector), 0.0)
    } else if sector < 2.0 {
        LinearRgb::new(srgb_channel_to_linear(2.0 - sector), 1.0, 0.0)
    } else if sector < 3.0 {
        LinearRgb::new(0.0, 1.0, srgb_channel_to_linear(sector - 2.0))
    } else if sector < 4.0 {
        LinearRgb::new(0.0, srgb_channel_to_linear(4.0 - sector), 1.0)
    } else if sector < 5.0 {
        LinearRgb::new(srgb_channel_to_linear(sector - 4.0), 0.0, 1.0)
    } else {
        LinearRgb::new(1.0, 0.0, srgb_channel_to_linear(6.0 - sector))
    }
}
