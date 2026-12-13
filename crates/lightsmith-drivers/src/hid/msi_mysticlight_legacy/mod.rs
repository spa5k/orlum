// SPDX-License-Identifier: GPL-3.0-or-later
// Ported from OpenRGB: Controllers/MSIMotherboardController/MSIMotherboardControllerDetect.cpp @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Upstream: part of the OpenRGB project (no individual author line in this file).
//! MSI Mystic Light motherboard controllers that use the legacy `0x52` feature report
//! (112, 162 and 185 byte variants), openspec change add-native-drivers-round-3, design D4.
//! Experimental.
//!
//! Claims the board PIDs under `1462` that upstream registers, and the common `0db0:0076`
//! controller when it exposes only the `0x0001`/`0x00` collection. The verified
//! [`msi_mysticlight`](super::msi_mysticlight) driver (761 variant) is untouched:
//!
//! - this detector sits before it in [`CODE_DETECTORS`](super::CODE_DETECTORS). While it is
//!   switched off (the default) the claim falls through to the verified detector, so every
//!   `0db0:0076` device is opened (or published `unsupported`) exactly as before;
//! - it never matches a `0db0:0076` device with the `0xFF00`/`0x01` collection (the X870
//!   generation, which the verified driver drives);
//! - when it is switched on and a `0db0:0076` controller turns out not to have a legacy
//!   `0x52` report, it hands the candidate to the verified detector's `open` unchanged.
//!
//! Open is read-only: report descriptor, `0x52` GET_FEATURE (and, for the one board whose
//! upstream row needs it, the firmware-version query). Frames change only the static-colour
//! bytes of the driven zone records and always send save byte 0. Close sends nothing.
//! Protocol notes: docs/protocols/msi.md, family 1.

pub mod boards;
pub mod device;
pub mod protocol;
#[cfg(test)]
mod tests;

pub use protocol::{Area, Board, Layout};

use lightsmith_core::{DeviceId, Error, Result};

use super::msi_mysticlight;
use super::{HidCandidate, HidInterface};
use crate::{Candidate, Detector, Device, Stability};

/// Driver name.
pub const DRIVER: &str = "msi_mysticlight_legacy";

/// The detector (registered before [`msi_mysticlight::DETECTOR`]).
pub static DETECTOR: LegacyDetector = LegacyDetector;

/// Claims the legacy Mystic Light controllers; see the module docs.
pub struct LegacyDetector;

fn hid(c: &Candidate) -> Option<&HidCandidate> {
    #[allow(unreachable_patterns)]
    match c {
        Candidate::Hid(h) => Some(h),
        _ => None,
    }
}

/// The collection upstream registers the legacy boards on: usage page `0x0001`, usage `0x00`.
pub fn legacy_interface(h: &HidCandidate) -> Option<&HidInterface> {
    h.interfaces
        .iter()
        .find(|i| i.usage_page == 0x0001 && i.usage == 0x00)
}

/// Whether `h` is the common `0db0:0076` controller the verified driver also claims.
pub fn is_common(h: &HidCandidate) -> bool {
    h.vid == msi_mysticlight::VID && h.pid == msi_mysticlight::PID
}

/// Whether `h` has the X870-generation collection (usage page `0xFF00`, usage `0x01`).
fn has_x870_collection(h: &HidCandidate) -> bool {
    h.interfaces
        .iter()
        .any(|i| i.usage_page == 0xFF00 && i.usage == 0x01)
}

impl Detector for LegacyDetector {
    fn name(&self) -> &'static str {
        DRIVER
    }

    fn stability(&self) -> Stability {
        Stability::Experimental
    }

    fn matches(&self, c: &Candidate) -> bool {
        hid(c).is_some_and(|h| {
            if legacy_interface(h).is_none() {
                return false;
            }
            if h.vid == boards::VID {
                boards::PIDS.contains(&h.pid)
            } else {
                is_common(h) && !has_x870_collection(h)
            }
        })
    }

    fn identify(&self, c: &Candidate) -> Option<DeviceId> {
        hid(c).map(|h| h.id.clone())
    }

    fn open(&self, c: &Candidate) -> Result<Box<dyn Device>> {
        let h =
            hid(c).ok_or_else(|| Error::internal("msi_mysticlight_legacy: not a HID candidate"))?;
        open_hid(c, h)
    }
}

fn unsupported(message: String, hint: impl Into<String>) -> Error {
    Error::unsupported(message)
        .with_reason("unsupported")
        .with_hint(hint)
}

#[cfg(windows)]
fn open_hid(c: &Candidate, h: &HidCandidate) -> Result<Box<dyn Device>> {
    use crate::hid::descriptor::ReportDescriptor;
    use msi_mysticlight::protocol::Variant;

    let iface = legacy_interface(h).ok_or_else(|| {
        unsupported(
            format!("{} has no Mystic Light 0x0001/0x00 collection", h.id),
            "the legacy Mystic Light controllers use HID usage page 0x0001 usage 0x00",
        )
    })?;
    let what = format!("Mystic Light interface of {}", h.id);
    let transport = crate::hid::transport::open_interface(&iface.path, &what)?;
    let variant =
        Variant::from_descriptor(&ReportDescriptor::parse(&transport.report_descriptor()?));
    let layout = match variant {
        Variant::Legacy(len) => Layout::from_len(len),
        _ => None,
    };
    let Some(layout) = layout else {
        drop(transport);
        if is_common(h) {
            // Not a legacy controller: the verified driver opens it, unchanged.
            tracing::debug!(
                device_id = %h.id,
                bus = "hid",
                driver = DRIVER,
                variant = %variant.name(),
                "not a legacy Mystic Light controller; handing over to msi_mysticlight"
            );
            return msi_mysticlight::DETECTOR.open(c);
        }
        return Err(unsupported(
            format!(
                "{}: Mystic Light protocol variant {} is not a legacy 112/162/185-byte variant",
                h.id,
                variant.name()
            ),
            "msi_mysticlight_legacy only drives controllers with a 112, 162 or 185 byte 0x52 report; nothing was written",
        ));
    };
    let board_id = if is_common(h) && layout == Layout::L185 {
        boards::common_board_id(h.serial.as_deref()).ok_or_else(|| {
            unsupported(
                format!("{}: cannot read the board id from the serial number", h.id),
                "185-byte boards on 0db0:0076 carry their board id in the first four characters of the USB serial number; it is missing or not hex. Nothing was written",
            )
        })?
    } else {
        h.pid
    };
    let product = msi_mysticlight::board_name();
    let name = match &product {
        Some(p) => format!("MSI Mystic Light ({p})"),
        None => format!("MSI Mystic Light (board {board_id:04X})"),
    };
    let meta = device::DeviceMeta {
        id: h.id.clone(),
        name,
        location: format!("HID: {}", h.location),
        serial: h.serial.clone(),
        model: product.map(|p| p.trim().to_owned()),
    };
    let dev = device::open(meta, Box::new(transport), layout, board_id)?;
    tracing::info!(
        device_id = %h.id,
        bus = "hid",
        driver = DRIVER,
        variant = layout.name(),
        board = %format_args!("0x{board_id:04x}"),
        "MSI Mystic Light (legacy) opened (read-only)"
    );
    Ok(Box::new(dev))
}

#[cfg(not(windows))]
fn open_hid(_c: &Candidate, h: &HidCandidate) -> Result<Box<dyn Device>> {
    Err(unsupported(
        format!("HID devices are not supported on this OS ({})", h.id),
        "MSI Mystic Light is only supported on Windows",
    ))
}
