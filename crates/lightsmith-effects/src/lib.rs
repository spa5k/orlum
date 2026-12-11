// SPDX-License-Identifier: GPL-3.0-or-later
//! The `Effect` trait, parameter validation, registry, and built-in lighting effects.
#![forbid(unsafe_code)]

mod builtin;
mod color_math;
pub mod config;
pub mod host;
pub mod layout;
mod registry;
mod validate;

use std::collections::BTreeMap;

use lightsmith_core::{EffectInfo, LedPos, LinearRgb, ParamValue, Result};

pub use host::EffectHost;
pub use layout::Layout;
pub use registry::Registry;
pub use validate::validate;

/// Canonical, validated parameter map passed to [`Registry::create`] and stored in `Source::Effect`.
pub type NormalizedParams = BTreeMap<String, ParamValue>;

/// Pure software lighting effect rendered as linear-light RGB frames.
pub trait Effect: Send {
    /// Static metadata and parameter specifications describing this effect.
    fn info(&self) -> &EffectInfo;

    /// Set one already-validated parameter.
    fn set_param(&mut self, key: &str, value: &ParamValue) -> Result<()>;

    /// Whether output changes over time with the current params (gradient: only when speed > 0).
    fn is_animated(&self) -> bool;

    /// Render one frame.
    ///
    /// `t` is seconds since the effect started; `layout` contains LED positions normalized so
    /// `x` and `y` lie in `0.0..=1.0` across the whole layout (origin top-left, `+y` down);
    /// `out.len() == layout.len()`.
    fn render(&mut self, t: f64, layout: &[LedPos], out: &mut [LinearRgb]);
}
