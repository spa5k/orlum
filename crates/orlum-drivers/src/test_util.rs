// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Test helpers shared by the driver tests: a [`RecordingTransport`] the test keeps a handle
//! to after a device took ownership of it, and HID candidate builders.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use orlum_core::{DeviceId, Result};

use crate::Candidate;
use crate::hid::{HidCandidate, HidInterface};
use crate::transport::{RecordingTransport, Transport, TransportOp};

/// A recording transport the test keeps a handle to after the device took ownership.
#[derive(Clone, Default)]
pub(crate) struct Shared(pub(crate) Arc<Mutex<RecordingTransport>>);

impl Shared {
    /// A transport that answers reads with `reads`, in order.
    pub(crate) fn new(reads: impl IntoIterator<Item = Vec<u8>>) -> Self {
        Self(Arc::new(Mutex::new(RecordingTransport::with_reads(reads))))
    }

    pub(crate) fn push_read(&self, r: Vec<u8>) {
        self.0.lock().expect("lock").push_read(r);
    }

    /// Every recorded operation, in order, and clear the log.
    pub(crate) fn take_ops(&self) -> Vec<TransportOp> {
        self.0.lock().expect("lock").take_ops()
    }

    /// Written reports, in order, and clear the log.
    pub(crate) fn take_writes(&self) -> Vec<Vec<u8>> {
        self.take_ops()
            .into_iter()
            .filter_map(|op| match op {
                TransportOp::Write(w) => Some(w),
                _ => None,
            })
            .collect()
    }

    pub(crate) fn remaining_reads(&self) -> usize {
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

/// A zeroed report of `len` bytes with `bytes` copied in at `offset`.
pub(crate) fn report(len: usize, offset: usize, bytes: &[u8]) -> Vec<u8> {
    let mut r = vec![0u8; len];
    r[offset..offset + bytes.len()].copy_from_slice(bytes);
    r
}

/// A HID device with interfaces `(number, usage page, usage)`.
pub(crate) fn hid_candidate(vid: u16, pid: u16, interfaces: &[(i32, u16, u16)]) -> HidCandidate {
    HidCandidate {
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
            .map(|&(n, page, usage)| HidInterface {
                path: format!("path-{n}-{page}-{usage}"),
                interface_number: n,
                usage_page: page,
                usage,
                input_reports: Vec::new(),
                output_reports: Vec::new(),
                feature_reports: Vec::new(),
            })
            .collect(),
    }
}

/// A HID candidate with interfaces `(number, usage page, usage)`.
pub(crate) fn candidate(vid: u16, pid: u16, interfaces: &[(i32, u16, u16)]) -> Candidate {
    Candidate::Hid(hid_candidate(vid, pid, interfaces))
}

/// The HID candidate inside `c`.
pub(crate) fn hid(c: &Candidate) -> &HidCandidate {
    c.as_hid().expect("hid candidate")
}
