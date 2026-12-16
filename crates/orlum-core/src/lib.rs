// SPDX-License-Identifier: GPL-3.0-or-later
//! Shared device model, colors, selectors, errors, paths and logging.
#![forbid(unsafe_code)]

pub mod bootloader;
pub mod color;
pub mod device;
pub mod error;
pub mod hex;
pub mod id;
pub mod kind;
#[cfg(feature = "logging")]
pub mod logging;
pub mod mode;
pub mod params;
pub mod paths;
pub mod property;
pub mod reason;
pub mod selector;
pub mod source;
pub mod status;
pub mod version;
pub mod zone;

pub use bootloader::is_known_bootloader;
pub use color::{ChannelOrder, LinearRgb, OutputFormat, Rgb, Rgbw, parse_color};
pub use device::{Caps, DeviceInfo};
pub use error::{Error, ErrorCode, Result};
pub use id::{DeviceId, discriminator_from, fnv1a_64, hashed_net_discriminator, stable_hash_hex};
pub use kind::DeviceKind;
pub use mode::{Direction, ModeInfo, ModeParams, ModeSettings};
pub use params::{EffectInfo, ParamKind, ParamSpec, ParamValue};
pub use paths::{Paths, Scope, normalize_profile_name, validate_profile_name};
pub use property::{
    PropertyAccess, PropertyGroup, PropertyOption, PropertyPersistence, PropertySpec, PropertyType,
    PropertyUnit,
};
pub use selector::{NameGlob, Selector, format_selectors, parse_selectors};
pub use source::Source;
pub use status::{DeviceStatus, StatusInfo};
pub use version::VERSION_STRING;
pub use zone::{Led, LedPos, MatrixMap, Zone, ZoneShape};
