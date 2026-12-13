// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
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

pub mod bragi;
pub mod commander_core;
pub mod hydro_platinum;
pub mod icue_link;
pub mod legacy;

use std::sync::{Mutex, MutexGuard, PoisonError};

use lightsmith_core::{Caps, Error, OutputFormat};

use super::{HidCandidate, HidInterface};
use crate::Candidate;
#[cfg(windows)]
use crate::transport::Transport;

/// Corsair USB vendor id.
pub const VID: u16 = 0x1B1C;

static TRAFFIC: Mutex<()> = Mutex::new(());

/// Process-wide lock serialising the HID traffic of the Corsair code drivers. Held for a
/// whole transaction (an open sequence, one frame, a close), never nested.
pub fn traffic_lock() -> MutexGuard<'static, ()> {
    TRAFFIC.lock().unwrap_or_else(PoisonError::into_inner)
}

fn hid(c: &Candidate) -> Option<&HidCandidate> {
    #[allow(unreachable_patterns)]
    match c {
        Candidate::Hid(h) => Some(h),
        _ => None,
    }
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
        .with_reason("unsupported")
        .with_hint(hint)
}

#[cfg(windows)]
fn open_transport(iface: &HidInterface, what: &str) -> lightsmith_core::Result<Box<dyn Transport>> {
    let t = super::transport::open_interface(&iface.path, what)?;
    Ok(Box::new(t))
}

#[cfg(test)]
pub(crate) mod test_util {
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use lightsmith_core::{DeviceId, Result};

    use crate::Candidate;
    use crate::hid::{HidCandidate, HidInterface};
    use crate::transport::{RecordingTransport, Transport, TransportOp};

    /// A recording transport the test keeps a handle to after the device took ownership.
    #[derive(Clone, Default)]
    pub struct Shared(pub Arc<Mutex<RecordingTransport>>);

    impl Shared {
        pub fn new(reads: Vec<Vec<u8>>) -> Self {
            Self(Arc::new(Mutex::new(RecordingTransport::with_reads(reads))))
        }

        pub fn push_read(&self, r: Vec<u8>) {
            self.0.lock().expect("lock").push_read(r);
        }

        /// Written reports, in order, and clear the log.
        pub fn take_writes(&self) -> Vec<Vec<u8>> {
            self.0
                .lock()
                .expect("lock")
                .take_ops()
                .into_iter()
                .filter_map(|op| match op {
                    TransportOp::Write(w) => Some(w),
                    _ => None,
                })
                .collect()
        }

        pub fn remaining_reads(&self) -> usize {
            self.0.lock().expect("lock").remaining_reads()
        }
    }

    impl Transport for Shared {
        fn write(&mut self, data: &[u8]) -> Result<usize> {
            self.0.lock().expect("lock").write(data)
        }
        fn send_feature_report(&mut self, data: &[u8]) -> Result<()> {
            self.0.lock().expect("lock").send_feature_report(data)
        }
        fn get_feature_report(&mut self, buf: &mut [u8]) -> Result<usize> {
            self.0.lock().expect("lock").get_feature_report(buf)
        }
        fn read_timeout(&mut self, buf: &mut [u8], timeout: Duration) -> Result<usize> {
            self.0.lock().expect("lock").read_timeout(buf, timeout)
        }
    }

    /// A HID candidate with interfaces `(number, usage page, usage)`.
    pub fn candidate(vid: u16, pid: u16, interfaces: &[(i32, u16, u16)]) -> Candidate {
        Candidate::Hid(HidCandidate {
            id: DeviceId::new("hid", vid, pid, "test").expect("id"),
            vid,
            pid,
            manufacturer: None,
            product: None,
            serial: None,
            instance_id: "TEST".to_owned(),
            location: "test".to_owned(),
            interfaces: interfaces
                .iter()
                .map(|(n, page, usage)| HidInterface {
                    path: format!("path-{n}-{page}-{usage}"),
                    interface_number: *n,
                    usage_page: *page,
                    usage: *usage,
                    input_reports: Vec::new(),
                    output_reports: Vec::new(),
                })
                .collect(),
        })
    }

    pub fn hid(c: &Candidate) -> &HidCandidate {
        super::hid(c).expect("hid candidate")
    }

    /// A zeroed report of `len` bytes with `bytes` copied in at `offset`.
    pub fn report(len: usize, offset: usize, bytes: &[u8]) -> Vec<u8> {
        let mut r = vec![0u8; len];
        r[offset..offset + bytes.len()].copy_from_slice(bytes);
        r
    }
}
