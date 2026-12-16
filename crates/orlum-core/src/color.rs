// SPDX-License-Identifier: GPL-3.0-or-later
//! sRGB, RGBW, linear-light color types, quantization, and color string parsing.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::error::{Error, Result};

const COLOR_HINT: &str = "Accepted color formats: #rgb, #rrggbb, rrggbb, rgb(...), hsl(...), CSS named colors, Kelvin (1000k-40000k), or off.";
const KELVIN_HINT: &str = "Kelvin color temperature must be between 1000k and 40000k.";

/// Exact sRGB-to-linear EOTF lookup table for all 256 8-bit channel values.
const SRGB_TO_LINEAR_LUT: [f32; 256] = [
    0.0,
    0.000303527,
    0.000607054,
    0.000910581,
    0.001214108,
    0.001517635,
    0.001821162,
    0.0021246888,
    0.002428216,
    0.0027317428,
    0.00303527,
    0.0033465358,
    0.0036765074,
    0.004024717,
    0.004391442,
    0.0047769533,
    0.0051815165,
    0.0056053917,
    0.006048833,
    0.0065120906,
    0.00699541,
    0.007499032,
    0.008023193,
    0.008568126,
    0.009134059,
    0.009721218,
    0.010329823,
    0.010960094,
    0.011612245,
    0.012286488,
    0.0129830325,
    0.013702083,
    0.014443844,
    0.015208514,
    0.015996294,
    0.016807375,
    0.017641954,
    0.01850022,
    0.019382361,
    0.020288562,
    0.02121901,
    0.022173885,
    0.023153367,
    0.024157632,
    0.02518686,
    0.026241222,
    0.027320892,
    0.02842604,
    0.029556835,
    0.030713445,
    0.031896032,
    0.033104766,
    0.034339808,
    0.035601314,
    0.03688945,
    0.038204372,
    0.039546236,
    0.0409152,
    0.04231141,
    0.04373503,
    0.045186203,
    0.046665087,
    0.048171826,
    0.049706567,
    0.051269457,
    0.052860647,
    0.054480277,
    0.05612849,
    0.05780543,
    0.059511237,
    0.061246052,
    0.063010015,
    0.064803265,
    0.06662594,
    0.06847817,
    0.070360094,
    0.07227185,
    0.07421357,
    0.07618538,
    0.07818742,
    0.08021982,
    0.08228271,
    0.08437621,
    0.08650046,
    0.08865558,
    0.09084171,
    0.093058966,
    0.09530747,
    0.09758735,
    0.099898726,
    0.10224173,
    0.104616486,
    0.107023105,
    0.10946171,
    0.11193243,
    0.114435375,
    0.116970666,
    0.11953843,
    0.122138776,
    0.12477182,
    0.12743768,
    0.13013647,
    0.13286832,
    0.13563333,
    0.13843161,
    0.14126329,
    0.14412847,
    0.14702727,
    0.14995979,
    0.15292615,
    0.15592647,
    0.15896083,
    0.16202937,
    0.1651322,
    0.1682694,
    0.17144111,
    0.1746474,
    0.17788842,
    0.18116425,
    0.18447499,
    0.18782078,
    0.19120169,
    0.19461784,
    0.19806932,
    0.20155625,
    0.20507874,
    0.20863687,
    0.21223076,
    0.2158605,
    0.2195262,
    0.22322796,
    0.22696587,
    0.23074006,
    0.23455058,
    0.23839757,
    0.24228112,
    0.24620132,
    0.25015828,
    0.2541521,
    0.25818285,
    0.26225066,
    0.2663556,
    0.2704978,
    0.2746773,
    0.27889428,
    0.28314874,
    0.28744084,
    0.29177064,
    0.29613826,
    0.30054379,
    0.3049873,
    0.30946892,
    0.31398872,
    0.31854677,
    0.3231432,
    0.3277781,
    0.33245152,
    0.33716363,
    0.34191442,
    0.34670407,
    0.3515326,
    0.35640013,
    0.3613068,
    0.3662526,
    0.3712377,
    0.37626213,
    0.38132602,
    0.38642943,
    0.39157248,
    0.39675522,
    0.40197778,
    0.4072402,
    0.4125426,
    0.41788507,
    0.42326766,
    0.4286905,
    0.43415365,
    0.43965718,
    0.4452012,
    0.4507858,
    0.45641103,
    0.462077,
    0.4677838,
    0.47353148,
    0.47932017,
    0.48514995,
    0.49102086,
    0.49693298,
    0.5028865,
    0.50888133,
    0.5149177,
    0.52099556,
    0.5271151,
    0.5332764,
    0.5394795,
    0.54572445,
    0.55201143,
    0.5583404,
    0.5647115,
    0.57112485,
    0.57758045,
    0.58407843,
    0.59061885,
    0.59720176,
    0.60382736,
    0.61049557,
    0.6172066,
    0.6239604,
    0.63075715,
    0.63759685,
    0.6444797,
    0.65140563,
    0.65837485,
    0.6653873,
    0.67244315,
    0.6795425,
    0.6866853,
    0.69387174,
    0.7011019,
    0.70837575,
    0.7156935,
    0.7230551,
    0.73046076,
    0.7379104,
    0.7454042,
    0.7529422,
    0.7605245,
    0.76815116,
    0.7758222,
    0.7835378,
    0.7912979,
    0.7991027,
    0.80695224,
    0.8148466,
    0.82278574,
    0.8307699,
    0.838799,
    0.8468732,
    0.8549926,
    0.8631572,
    0.8713671,
    0.8796224,
    0.8879231,
    0.8962694,
    0.9046612,
    0.91309863,
    0.92158186,
    0.9301109,
    0.9386857,
    0.9473065,
    0.9559733,
    0.9646863,
    0.9734453,
    0.9822506,
    0.9911021,
    1.0,
];

/// Output pixel format supported by a device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OutputFormat {
    #[default]
    Rgb,
    Rgbw,
}

impl OutputFormat {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Rgb => "rgb",
            Self::Rgbw => "rgbw",
        }
    }
}

impl fmt::Display for OutputFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for OutputFormat {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self> {
        match s {
            "rgb" => Ok(Self::Rgb),
            "rgbw" => Ok(Self::Rgbw),
            _ => Err(
                Error::invalid_params(format!("unknown output format '{s}'"))
                    .with_hint("Valid output formats: rgb, rgbw."),
            ),
        }
    }
}

/// 8-bit sRGB color. Serializes as `"#rrggbb"` and deserializes through [`parse_color`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const BLACK: Self = Self { r: 0, g: 0, b: 0 };
    pub const WHITE: Self = Self {
        r: 255,
        g: 255,
        b: 255,
    };

    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    /// The channels as `[r, g, b]`. For another wire order use [`ChannelOrder::pack`].
    pub const fn to_array(self) -> [u8; 3] {
        let Self { r, g, b } = self;
        [r, g, b]
    }

    /// Convert from sRGB to linear light using the exact sRGB transfer function.
    pub const fn to_linear(self) -> LinearRgb {
        LinearRgb {
            r: SRGB_TO_LINEAR_LUT[self.r as usize],
            g: SRGB_TO_LINEAR_LUT[self.g as usize],
            b: SRGB_TO_LINEAR_LUT[self.b as usize],
        }
    }

    /// Format as lowercase `#rrggbb`.
    pub fn to_hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }
}

/// The order a device expects the three colour channels of an LED in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ChannelOrder {
    #[default]
    Rgb,
    Rbg,
    Grb,
    Gbr,
    Brg,
    Bgr,
}

impl ChannelOrder {
    /// Parse a permutation of `"rgb"` (lowercase), such as `"grb"`.
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "rgb" => Self::Rgb,
            "rbg" => Self::Rbg,
            "grb" => Self::Grb,
            "gbr" => Self::Gbr,
            "brg" => Self::Brg,
            "bgr" => Self::Bgr,
            _ => return None,
        })
    }

    /// The three bytes of `c` in this order.
    pub const fn pack(self, c: Rgb) -> [u8; 3] {
        let Rgb { r, g, b } = c;
        match self {
            Self::Rgb => [r, g, b],
            Self::Rbg => [r, b, g],
            Self::Grb => [g, r, b],
            Self::Gbr => [g, b, r],
            Self::Brg => [b, r, g],
            Self::Bgr => [b, g, r],
        }
    }

    /// The bytes of `colors`, three per LED in this order.
    pub fn pack_all(self, colors: &[Rgb]) -> impl Iterator<Item = u8> + '_ {
        colors.iter().flat_map(move |&c| self.pack(c))
    }
}

impl fmt::Display for Rgb {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }
}

impl FromStr for Rgb {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self> {
        parse_color(s)
    }
}

impl Serialize for Rgb {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_hex())
    }
}

impl<'de> Deserialize<'de> for Rgb {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        parse_color(&s).map_err(serde::de::Error::custom)
    }
}

/// 8-bit sRGBW color.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct Rgbw {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub w: u8,
}

impl Rgbw {
    pub const BLACK: Self = Self {
        r: 0,
        g: 0,
        b: 0,
        w: 0,
    };

    pub const fn new(r: u8, g: u8, b: u8, w: u8) -> Self {
        Self { r, g, b, w }
    }
}

/// Linear-light `f32` RGB color used by effect rendering. Serializes as `{r, g, b}`.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct LinearRgb {
    pub r: f32,
    pub g: f32,
    pub b: f32,
}

impl LinearRgb {
    pub const BLACK: Self = Self {
        r: 0.0,
        g: 0.0,
        b: 0.0,
    };
    pub const WHITE: Self = Self {
        r: 1.0,
        g: 1.0,
        b: 1.0,
    };

    pub const fn new(r: f32, g: f32, b: f32) -> Self {
        Self { r, g, b }
    }

    /// Quantize to 8-bit sRGB, clamping to `[0.0, 1.0]` and mapping `NaN` to `0`.
    pub fn to_rgb(self) -> Rgb {
        Rgb {
            r: linear_to_srgb_u8(self.r),
            g: linear_to_srgb_u8(self.g),
            b: linear_to_srgb_u8(self.b),
        }
    }

    /// Quantize to 8-bit RGBW by extracting `min(r, g, b)` into white in linear space.
    pub fn to_rgbw(self) -> Rgbw {
        let r = sanitize_channel(self.r);
        let g = sanitize_channel(self.g);
        let b = sanitize_channel(self.b);
        let w = r.min(g).min(b);
        Rgbw {
            r: linear_to_srgb_u8(r - w),
            g: linear_to_srgb_u8(g - w),
            b: linear_to_srgb_u8(b - w),
            w: linear_to_srgb_u8(w),
        }
    }
}

fn sanitize_channel(c: f32) -> f32 {
    if c.is_nan() || c <= 0.0 {
        0.0
    } else if c >= 1.0 {
        1.0
    } else {
        c
    }
}

fn linear_to_srgb_u8(c: f32) -> u8 {
    let c = sanitize_channel(c);
    let s = if c <= 0.003_130_8 {
        12.92 * c
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (s * 255.0).round().clamp(0.0, 255.0) as u8
}

/// Parse a user-facing color string into an [`Rgb`] value.
///
/// Accepts `#rgb`, `#rrggbb`, bare `rrggbb`, `rgb(...)`, `rgba(...)`, `hsl(...)`,
/// `hsla(...)`, CSS named colors, `off`, and Kelvin temperatures (`1000k`–`40000k`).
pub fn parse_color(input: &str) -> Result<Rgb> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(Error::invalid_params("color cannot be empty").with_hint(COLOR_HINT));
    }
    if !trimmed.is_ascii() {
        return Err(
            Error::invalid_params(format!("invalid color '{trimmed}'")).with_hint(COLOR_HINT)
        );
    }

    let lower = trimmed.to_ascii_lowercase();

    // 1. "off"
    if lower == "off" {
        return Ok(Rgb::BLACK);
    }

    // 2. Kelvin: <digits>k (including signed to give clear range errors on negative temps)
    if let Some(prefix) = lower.strip_suffix('k')
        && is_kelvin_literal(prefix)
    {
        return parse_kelvin(prefix, trimmed);
    }

    // 3. '#' hex (#rgb or #rrggbb only)
    if let Some(hex) = lower.strip_prefix('#') {
        return parse_prefixed_hex(hex, trimmed);
    }

    // 4. Bare 6-digit hex (bare 3-digit hex is deliberately rejected)
    if lower.len() == 6 && lower.bytes().all(|b| b.is_ascii_hexdigit()) {
        return parse_hex6(&lower);
    }

    // 5. Functional forms: rgb(), rgba(), hsl(), hsla()
    if let Some(open_idx) = lower.find('(') {
        return parse_functional(&lower, open_idx, trimmed);
    }

    // 6. CSS named colors (using NAMED_COLORS directly to avoid csscolorparser's
    // bare-3-hex and `transparent` fallbacks)
    if let Some(&[r, g, b]) = csscolorparser::NAMED_COLORS.get(lower.as_str().into()) {
        return Ok(Rgb { r, g, b });
    }

    Err(Error::invalid_params(format!("invalid color '{trimmed}'")).with_hint(COLOR_HINT))
}

/// Parse strictly `#rrggbb` (case-insensitive, no whitespace). Used by [`crate::ParamValue`].
pub(crate) fn parse_strict_hex6(s: &str) -> Option<Rgb> {
    let hex = s.strip_prefix('#')?;
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    parse_hex6(hex).ok()
}

fn is_kelvin_literal(prefix: &str) -> bool {
    let digits = prefix
        .strip_prefix('-')
        .or_else(|| prefix.strip_prefix('+'))
        .unwrap_or(prefix);
    !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
}

fn parse_kelvin(prefix: &str, original: &str) -> Result<Rgb> {
    let value: i64 = prefix.parse().map_err(|_| {
        Error::invalid_params(format!("color temperature '{original}' is out of range"))
            .with_hint(KELVIN_HINT)
    })?;
    if !(1000..=40000).contains(&value) {
        return Err(Error::invalid_params(format!(
            "color temperature '{original}' is out of range"
        ))
        .with_hint(KELVIN_HINT));
    }
    Ok(kelvin_to_rgb(value as u32))
}

/// Tanner Helland blackbody approximation (1000 K – 40000 K).
fn kelvin_to_rgb(kelvin: u32) -> Rgb {
    let temp = f64::from(kelvin) / 100.0;
    let r = if temp <= 66.0 {
        255.0
    } else {
        329.698_727_446 * (temp - 60.0).powf(-0.133_204_759_2)
    };
    let g = if temp <= 66.0 {
        99.470_802_586_1 * temp.ln() - 161.119_568_166_1
    } else {
        288.122_169_528_3 * (temp - 60.0).powf(-0.075_514_849_2)
    };
    let b = if temp >= 66.0 {
        255.0
    } else if temp <= 19.0 {
        0.0
    } else {
        138.517_731_223_1 * (temp - 10.0).ln() - 305.044_792_730_7
    };
    Rgb {
        r: r.round().clamp(0.0, 255.0) as u8,
        g: g.round().clamp(0.0, 255.0) as u8,
        b: b.round().clamp(0.0, 255.0) as u8,
    }
}

fn parse_prefixed_hex(hex: &str, original: &str) -> Result<Rgb> {
    if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(
            Error::invalid_params(format!("invalid hex color '{original}'")).with_hint(COLOR_HINT),
        );
    }
    match hex.len() {
        3 => {
            let bytes = hex.as_bytes();
            let r = hex_nibble(bytes[0]) * 17;
            let g = hex_nibble(bytes[1]) * 17;
            let b = hex_nibble(bytes[2]) * 17;
            Ok(Rgb { r, g, b })
        }
        6 => parse_hex6(hex),
        _ => Err(
            Error::invalid_params(format!("invalid hex color '{original}'")).with_hint(COLOR_HINT),
        ),
    }
}

fn parse_hex6(hex: &str) -> Result<Rgb> {
    let bytes = hex.as_bytes();
    let r = (hex_nibble(bytes[0]) << 4) | hex_nibble(bytes[1]);
    let g = (hex_nibble(bytes[2]) << 4) | hex_nibble(bytes[3]);
    let b = (hex_nibble(bytes[4]) << 4) | hex_nibble(bytes[5]);
    Ok(Rgb { r, g, b })
}

fn hex_nibble(b: u8) -> u8 {
    match b {
        b'0'..=b'9' => b - b'0',
        b'a'..=b'f' => b - b'a' + 10,
        b'A'..=b'F' => b - b'A' + 10,
        _ => 0,
    }
}

fn parse_functional(lower: &str, open_idx: usize, original: &str) -> Result<Rgb> {
    let Some(without_close) = lower.strip_suffix(')') else {
        return Err(
            Error::invalid_params(format!("invalid color '{original}'")).with_hint(COLOR_HINT)
        );
    };
    let fname = without_close[..open_idx].trim_end();
    if !matches!(fname, "rgb" | "rgba" | "hsl" | "hsla") {
        return Err(
            Error::invalid_params(format!("unsupported color function '{original}'"))
                .with_hint(COLOR_HINT),
        );
    }

    let inner = without_close[open_idx + 1..].trim();
    // Disallow CSS Color 4 relative color syntax (`from ...`) so unsupported color spaces
    // cannot slip through nested inside rgb()/hsl().
    if inner == "from"
        || inner.starts_with("from ")
        || inner.starts_with("from\t")
        || inner.starts_with("from\n")
    {
        return Err(
            Error::invalid_params(format!("invalid color '{original}'")).with_hint(COLOR_HINT)
        );
    }

    if matches!(fname, "rgb" | "rgba") {
        validate_rgb_components(inner, original)?;
    }

    let parsed = csscolorparser::parse(lower).map_err(|_| {
        Error::invalid_params(format!("invalid color '{original}'")).with_hint(COLOR_HINT)
    })?;

    if (parsed.a - 1.0).abs() > 1e-6 {
        return Err(Error::invalid_params(format!(
            "invalid color '{original}': transparency is not supported"
        ))
        .with_hint(COLOR_HINT));
    }

    let [r, g, b, _] = parsed.to_rgba8();
    Ok(Rgb { r, g, b })
}

/// Reject out-of-range `rgb()`/`rgba()` channel values before `csscolorparser` clamps them.
fn validate_rgb_components(inner: &str, original: &str) -> Result<()> {
    let mut slash_parts = inner.split('/');
    let channels_part = slash_parts.next().unwrap_or("").trim();
    let alpha_part = slash_parts.next();
    if slash_parts.next().is_some() {
        return Err(
            Error::invalid_params(format!("invalid color '{original}'")).with_hint(COLOR_HINT)
        );
    }

    let tokens: Vec<&str> = if channels_part.contains(',') {
        if alpha_part.is_some() {
            return Err(
                Error::invalid_params(format!("invalid color '{original}'")).with_hint(COLOR_HINT)
            );
        }
        channels_part.split(',').map(str::trim).collect()
    } else {
        channels_part.split_ascii_whitespace().collect()
    };

    if tokens.len() < 3 || tokens.len() > 4 || (alpha_part.is_some() && tokens.len() != 3) {
        return Err(
            Error::invalid_params(format!("invalid color '{original}'")).with_hint(COLOR_HINT)
        );
    }

    for &tok in &tokens[..3] {
        let valid = if let Some(pct) = tok.strip_suffix('%') {
            pct.parse::<f64>()
                .is_ok_and(|v| v.is_finite() && (0.0..=100.0).contains(&v))
        } else {
            tok.parse::<f64>()
                .is_ok_and(|v| v.is_finite() && (0.0..=255.0).contains(&v))
        };
        if !valid {
            return Err(Error::invalid_params(format!(
                "invalid color '{original}': RGB component '{tok}' is out of range"
            ))
            .with_hint(COLOR_HINT));
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channel_orders_pack_and_parse() {
        let c = Rgb::new(1, 2, 3);
        assert_eq!(c.to_array(), [1, 2, 3]);
        let cases = [
            ("rgb", ChannelOrder::Rgb, [1, 2, 3]),
            ("rbg", ChannelOrder::Rbg, [1, 3, 2]),
            ("grb", ChannelOrder::Grb, [2, 1, 3]),
            ("gbr", ChannelOrder::Gbr, [2, 3, 1]),
            ("brg", ChannelOrder::Brg, [3, 1, 2]),
            ("bgr", ChannelOrder::Bgr, [3, 2, 1]),
        ];
        for (name, order, bytes) in cases {
            assert_eq!(ChannelOrder::parse(name), Some(order));
            assert_eq!(order.pack(c), bytes);
        }
        for bad in ["", "rg", "rgbw", "rrb", "RGB"] {
            assert_eq!(ChannelOrder::parse(bad), None, "{bad}");
        }
        let two = [Rgb::new(1, 2, 3), Rgb::new(4, 5, 6)];
        let packed: Vec<u8> = ChannelOrder::Grb.pack_all(&two).collect();
        assert_eq!(packed, [2, 1, 3, 5, 4, 6]);
    }
}
