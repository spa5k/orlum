// SPDX-License-Identifier: GPL-3.0-or-later
// Ported from OpenRGB: Controllers/MSIMotherboardController/MSIMotherboardControllerDetect.cpp @ efb0857028a05ed28ad186a5c0ca322935bc89e9 (upstream GPL-2.0-or-later)
// Upstream: part of the OpenRGB project (no individual author line in this file).
//! MSI Mystic Light motherboard controller (`0db0:0076`), openspec change
//! add-msi-mysticlight-driver.
//!
//! Only the 761 protocol variant is driven (design D2). Opening is read-only: it reads the
//! report descriptor and the `0x50` setup report and resolves the board config from the
//! registry (`HKLM\HARDWARE\DESCRIPTION\System\BIOS\BaseBoardProduct`, design D3). Any
//! mismatch is returned as an `unsupported`-reason error with a hint and nothing is written.
//! Upstream's detector sends an all-zero 761-byte `0x51` report as a probe; this driver
//! does not.

pub mod boards;
pub mod device;
pub mod protocol;

pub use boards::{BoardConfig, ZoneSet, board_config, config_key};

use lightsmith_core::{DeviceId, Error, Result};

use super::{HidCandidate, HidInterface};
use crate::{Candidate, Detector, Device};

/// Vendor id used by the "common" Mystic Light controllers.
pub const VID: u16 = 0x0DB0;
/// Product id of the "common" Mystic Light controllers.
pub const PID: u16 = 0x0076;
/// Driver name.
pub const DRIVER: &str = "msi_mysticlight";

/// Configured LED count per zone (`[hid.msi_mysticlight]`), keyed by lowercased zone name.
static ZONE_LEDS: std::sync::RwLock<std::collections::BTreeMap<String, usize>> =
    std::sync::RwLock::new(std::collections::BTreeMap::new());

/// Set the configured LED counts (called when the HID bus is built).
pub fn configure(zone_leds: &std::collections::BTreeMap<String, usize>) {
    let mut map = ZONE_LEDS
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    *map = zone_leds
        .iter()
        .map(|(k, v)| (k.trim().to_ascii_lowercase(), *v))
        .collect();
}

/// Configured LED count for `zone`, if any.
pub fn configured_leds(zone: &str) -> Option<usize> {
    ZONE_LEDS
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(&zone.to_ascii_lowercase())
        .copied()
}

/// The MSI Mystic Light detector (registered before LampArray).
pub static DETECTOR: MysticLightDetector = MysticLightDetector;

/// Claims `0db0:0076` candidates that expose the vendor lighting collection.
pub struct MysticLightDetector;

fn hid(c: &Candidate) -> Option<&HidCandidate> {
    #[allow(unreachable_patterns)]
    match c {
        Candidate::Hid(h) => Some(h),
        _ => None,
    }
}

/// The lighting collection: usage page `0xFF00` usage `0x01` ("X870"), else the legacy
/// `0x0001`/`0x00` collection ("Common"). Other interfaces are never opened.
pub fn vendor_interface(h: &HidCandidate) -> Option<&HidInterface> {
    h.interfaces
        .iter()
        .find(|i| i.usage_page == 0xFF00 && i.usage == 0x01)
        .or_else(|| {
            h.interfaces
                .iter()
                .find(|i| i.usage_page == 0x0001 && i.usage == 0x00)
        })
}

impl Detector for MysticLightDetector {
    fn name(&self) -> &'static str {
        DRIVER
    }

    fn matches(&self, c: &Candidate) -> bool {
        hid(c).is_some_and(|h| h.vid == VID && h.pid == PID && vendor_interface(h).is_some())
    }

    fn identify(&self, c: &Candidate) -> Option<DeviceId> {
        hid(c).map(|h| h.id.clone())
    }

    fn open(&self, c: &Candidate) -> Result<Box<dyn Device>> {
        let h = hid(c).ok_or_else(|| Error::internal("msi_mysticlight: not a HID candidate"))?;
        open_hid(h)
    }
}

fn unsupported(message: String, hint: impl Into<String>) -> Error {
    Error::unsupported(message)
        .with_reason("unsupported")
        .with_hint(hint)
}

/// DMI baseboard product name from the registry (works as LocalSystem; no WMI).
#[cfg(windows)]
pub fn board_name() -> Option<String> {
    use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
    use windows::core::w;

    let mut buf = [0u16; 256];
    let mut size = u32::try_from(std::mem::size_of_val(&buf)).unwrap_or(0);
    // SAFETY: `buf` is a valid writable buffer of `size` bytes and both strings are
    // NUL-terminated literals; RegGetValueW writes at most `size` bytes and updates `size`.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!("HARDWARE\\DESCRIPTION\\System\\BIOS"),
            w!("BaseBoardProduct"),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    if status.is_err() {
        return None;
    }
    let chars = (size as usize / 2).min(buf.len());
    let s = String::from_utf16_lossy(&buf[..chars]);
    let s = s.trim_end_matches('\0').trim().to_owned();
    (!s.is_empty()).then_some(s)
}

/// DMI baseboard product name (not available on this OS).
#[cfg(not(windows))]
pub fn board_name() -> Option<String> {
    None
}

#[cfg(windows)]
fn open_hid(h: &HidCandidate) -> Result<Box<dyn Device>> {
    use crate::hid::descriptor::ReportDescriptor;
    use crate::transport::Transport;
    use protocol::{SETUP_LEN, SETUP_REPORT_ID, SetupReport, Variant};

    let iface = vendor_interface(h).ok_or_else(|| {
        unsupported(
            format!("{} has no Mystic Light vendor collection", h.id),
            "expected HID usage page 0xFF00 usage 0x01 (or 0x0001/0x00)",
        )
    })?;

    let product = board_name().ok_or_else(|| {
        unsupported(
            format!("{}: could not read the motherboard name", h.id),
            "HKLM\\HARDWARE\\DESCRIPTION\\System\\BIOS\\BaseBoardProduct is missing; the board config cannot be chosen",
        )
    })?;
    let key = config_key(&product);
    let config = board_config(&key).ok_or_else(|| {
        unsupported(
            format!("{}: no Mystic Light config for board '{key}'", h.id),
            format!("board '{key}' is not in the MSI Mystic Light board table yet; nothing was written to it"),
        )
    })?;
    if config.zones != ZoneSet::Set1 {
        return Err(unsupported(
            format!("{}: board '{key}' has a JPIPE 1 zone", h.id),
            "boards with an IO Shield (JPIPE 1) zone are not implemented yet; nothing was written",
        ));
    }

    let what = format!("Mystic Light interface of {}", h.id);
    let mut transport = crate::hid::transport::open_interface(&iface.path, &what)?;

    let descriptor = transport.report_descriptor()?;
    let variant = Variant::from_descriptor(&ReportDescriptor::parse(&descriptor));
    if variant != Variant::V761 {
        return Err(unsupported(
            format!(
                "{}: protocol variant {} not implemented yet",
                h.id,
                variant.name()
            ),
            format!(
                "this controller speaks the {} Mystic Light protocol; only the 761 variant is supported. Nothing was written",
                variant.name()
            ),
        ));
    }

    let mut buf = vec![0u8; SETUP_LEN];
    buf[0] = SETUP_REPORT_ID;
    let n = transport.get_feature_report(&mut buf).map_err(|e| {
        e.with_hint(
            "reading the Mystic Light setup report failed; another program (MSI Center, OpenRGB, SignalRGB) may be using the controller",
        )
    })?;
    buf.truncate(n);
    let shadow = SetupReport::parse(&buf).map_err(|e| {
        unsupported(
            format!("{}: {}", h.id, e.message()),
            format!(
                "the setup report read back {n} bytes that do not match the 761 layout; nothing was written"
            ),
        )
    })?;

    let meta = device::DeviceMeta {
        id: h.id.clone(),
        name: format!("MSI Mystic Light ({product})"),
        location: format!("HID: {}", h.location),
        serial: h.serial.clone(),
    };
    let dev = device::MysticLightDevice::new(meta, Box::new(transport), shadow)?;
    tracing::info!(
        device_id = %h.id,
        bus = "hid",
        driver = DRIVER,
        board = %key,
        variant = "761",
        "MSI Mystic Light opened (read-only probe)"
    );
    Ok(Box::new(dev))
}

#[cfg(not(windows))]
fn open_hid(h: &HidCandidate) -> Result<Box<dyn Device>> {
    Err(unsupported(
        format!("HID devices are not supported on this OS ({})", h.id),
        "MSI Mystic Light is only supported on Windows",
    ))
}
