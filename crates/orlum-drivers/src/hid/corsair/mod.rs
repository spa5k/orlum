// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Corsair code drivers for the protocols that negotiate at run time (openspec change
//! add-native-drivers-round-3, design D3). All experimental.
//!
//! - [`bragi`] (`corsair_bragi`): Bragi V2 keyboards, mice, mousepads and Slipstream
//!   receivers.
//! - [`commander_core`] (`corsair_commander_core`): Commander Core, Core XT and ST.
//! - [`icue_link`] (`corsair_icue_link`): iCUE LINK System Hub.
//! - [`legacy`] (`corsair_legacy`): legacy K55/K65/K68/K70/K95/Strafe keyboards, the wired
//!   legacy mice and the K55 RGB PRO XT.
//! - [`hydro_platinum`] (`corsair_hydro_platinum`): Hydro Platinum, Pro XT and Elite RGB
//!   coolers, lighting only.
//!
//! Every driver switches the device to software lighting on open and back to hardware
//! lighting on close (also when the device is dropped). No profile, onboard-memory, fan,
//! pump or firmware command is implemented. All reports from these drivers go out under
//! one process-wide lock ([`traffic_lock`]), because several Corsair devices misbehave under
//! concurrent writes.
//!
//! Protocol notes: docs/protocols/corsair.md

pub(crate) mod bragi;
pub(crate) mod commander_core;
pub(crate) mod hydro_platinum;
pub(crate) mod icue_link;
pub(crate) mod legacy;

use std::sync::{Mutex, MutexGuard, PoisonError};

use orlum_core::{Caps, Error, OutputFormat};

use super::{HidCandidate, HidInterface};

/// Corsair USB vendor id.
pub(crate) const VID: u16 = 0x1B1C;

static TRAFFIC: Mutex<()> = Mutex::new(());

/// Process-wide lock serialising the HID traffic of the Corsair code drivers. Held for a
/// whole transaction (an open sequence, one frame, a close), never nested.
pub(crate) fn traffic_lock() -> MutexGuard<'static, ()> {
    TRAFFIC.lock().unwrap_or_else(PoisonError::into_inner)
}

/// First interface of `h` with this USB interface number and usage page (and usage, when
/// given).
fn find_interface(
    h: &HidCandidate,
    number: i32,
    usage_page: u16,
    usage: Option<u16>,
) -> Option<&HidInterface> {
    h.interfaces.iter().find(|i| {
        i.interface_number == number
            && i.usage_page == usage_page
            && usage.is_none_or(|u| i.usage == u)
    })
}

/// Direct, per-LED RGB, nothing else.
fn direct_caps() -> Caps {
    let mut caps = Caps::default();
    caps.direct = true;
    caps.per_led = true;
    caps.hardware_brightness = false;
    caps.resizable_zones = false;
    caps.save_to_flash = false;
    caps.hardware_modes = false;
    caps.output_format = OutputFormat::Rgb;
    caps
}

/// Prefix an error message with the device id, keeping code, reason and hint.
fn with_device(id: &impl std::fmt::Display, e: &Error) -> Error {
    let mut out = Error::new(e.code(), format!("{id}: {}", e.message()));
    if let Some(reason) = e.reason() {
        out = out.with_reason(reason);
    }
    if let Some(hint) = e.hint() {
        out = out.with_hint(hint);
    }
    out
}

fn unsupported(message: String, hint: impl Into<String>) -> Error {
    Error::unsupported(message)
        .with_reason(orlum_core::reason::UNSUPPORTED)
        .with_hint(hint)
}
