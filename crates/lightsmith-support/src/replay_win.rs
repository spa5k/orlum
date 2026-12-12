// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! Windows HID write backend for `support replay` (design D8).

use std::collections::BTreeMap;

use lightsmith_core::{Error, Result};
use lightsmith_drivers::hid::transport::{HidTransport, open_interface};
use lightsmith_drivers::transport::Transport;

use crate::enumerate::RawEnumeratedDevice;
use crate::model::is_vendor_usage_page;
use crate::replay::{ReplayOp, ReplayTransport};

/// Windows HID transport cache keyed by USB interface number for one replayed device.
pub struct WindowsReplayTransport {
    target: RawEnumeratedDevice,
    handles: BTreeMap<i32, HidTransport>,
}

impl WindowsReplayTransport {
    pub fn new(target: RawEnumeratedDevice) -> Self {
        Self {
            target,
            handles: BTreeMap::new(),
        }
    }

    fn transport_for(&mut self, iface_num: i32) -> Result<&mut HidTransport> {
        if !self.handles.contains_key(&iface_num) {
            // Prefer a vendor-defined collection on the target interface; fall back to any
            // collection on that interface.
            let col = self
                .target
                .collection_paths
                .iter()
                .find(|c| c.interface_number == iface_num && is_vendor_usage_page(c.usage_page))
                .or_else(|| {
                    self.target
                        .collection_paths
                        .iter()
                        .find(|c| c.interface_number == iface_num)
                })
                .ok_or_else(|| {
                    Error::not_found(format!(
                        "connected device {:04x}:{:04x} has no HID collection on interface {iface_num}",
                        self.target.vid, self.target.pid
                    ))
                })?;
            let what = format!(
                "replay interface {iface_num} of {:04x}:{:04x}",
                self.target.vid, self.target.pid
            );
            let t = open_interface(&col.path, &what)?;
            self.handles.insert(iface_num, t);
        }
        Ok(self.handles.get_mut(&iface_num).expect("inserted above"))
    }
}

impl ReplayTransport for WindowsReplayTransport {
    fn send_op(&mut self, op: &ReplayOp) -> Result<()> {
        let transport = self.transport_for(op.interface)?;
        if op.transfer.is_feature() {
            transport.send_feature_report(&op.bytes)
        } else {
            let _ = transport.write(&op.bytes)?;
            Ok(())
        }
    }
}
