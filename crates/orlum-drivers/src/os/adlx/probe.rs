// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! The read-only ADLX probe report.

use std::sync::Arc;

use orlum_core::Result;

use super::api::*;
use super::*;
use crate::gpu_i2c;
use crate::i2c::{I2cOp, ReadOnly};

/// Read-only report of one GPU for `examples/adlx-probe.rs`.
#[derive(Debug, Clone)]
pub struct AdlxGpuReport {
    pub index: u32,
    pub name: Option<String>,
    /// `(vendor, device, subsystem vendor, subsystem device)`.
    pub pci: Option<(u16, u16, u16, u16)>,
    pub unique_id: Option<i32>,
    pub hardware_id: Option<String>,
    pub vbios_version: Option<String>,
    /// The `model` the GPU device would get.
    pub model: Option<String>,
    /// `IADLXI2C::Version`, or why the I2C interface is unavailable.
    pub i2c: std::result::Result<(i32, i32), String>,
    /// The lighting driver and board the card's PCI ids match, with its documented address
    /// and `IsSupported` for it on the OEM line.
    pub lighting: Option<(String, String, u8, std::result::Result<bool, String>)>,
    /// The optional read: what was sent and what came back.
    pub read: Option<ProbeRead>,
}

/// One explicit read requested with `--read <line> <addr>`.
#[derive(Debug, Clone)]
pub struct ProbeRead {
    pub driver: String,
    /// Every transaction sent, in order (reads only, through `ReadOnly`).
    pub sent: Vec<I2cOp>,
    pub result: std::result::Result<(), String>,
}

/// Library-level report for `examples/adlx-probe.rs`.
#[derive(Debug, Clone)]
pub struct AdlxReport {
    pub version: Option<String>,
    pub full_version: Option<u64>,
    pub gpus: Vec<AdlxGpuReport>,
}

/// Load ADLX and describe every GPU. Calls only queries, except that with
/// `read = Some((line, addr))` it runs the documented read-only identification of the
/// lighting driver whose table lists the card and whose addresses include `addr`, through
/// [`ReadOnly`] (never a write). GPUs whose driver does not document `addr` get no read.
pub fn probe(read: Option<(AdlxI2cLine, u8)>) -> Result<AdlxReport> {
    let api = Arc::new(Adlx::load()?);
    let gpus = api.gpus()?;
    let mut out = Vec::new();
    for gpu in &gpus {
        let info = &gpu.info;
        let claim = info.pci.as_ref().and_then(gpu_i2c::claim);
        let i2c = gpu.i2c(I2C_LINE_OEM);
        let i2c_version = match &i2c {
            Ok(b) => b.version().map_err(|e| e.to_string()),
            Err(e) => Err(e.to_string()),
        };
        let lighting = claim.map(|(d, m)| {
            let supported = match &i2c {
                Ok(b) => b.is_supported(m.address).map_err(|e| e.to_string()),
                Err(e) => Err(e.to_string()),
            };
            (d.name.to_owned(), m.board.to_owned(), m.address, supported)
        });
        drop(i2c);
        let read = match (read, claim) {
            (Some((line, addr)), Some((d, m)))
                if d.addresses.contains(&addr) && m.address == addr =>
            {
                Some(match gpu.i2c(line) {
                    Ok(mut bus) => {
                        let mut rec = gpu_i2c::Recorder::new(&mut bus);
                        let result =
                            (d.identify)(&mut ReadOnly(&mut rec), &m).map_err(|e| e.to_string());
                        ProbeRead {
                            driver: d.name.to_owned(),
                            sent: rec.ops().to_vec(),
                            result,
                        }
                    }
                    Err(e) => ProbeRead {
                        driver: d.name.to_owned(),
                        sent: Vec::new(),
                        result: Err(e.to_string()),
                    },
                })
            }
            _ => None,
        };
        out.push(AdlxGpuReport {
            index: info.index,
            name: info.name.clone(),
            pci: info
                .pci
                .map(|p| (p.vendor, p.device, p.subsystem_vendor, p.subsystem_device)),
            unique_id: info.unique_id,
            hardware_id: info.hardware_id.clone(),
            vbios_version: info.vbios_version.clone(),
            model: info.pci.map(|p| {
                crate::os::nvapi::partner_model(
                    (u32::from(p.subsystem_device) << 16) | u32::from(p.subsystem_vendor),
                )
            }),
            i2c: i2c_version,
            lighting,
            read,
        });
    }
    drop(gpus);
    Ok(AdlxReport {
        version: api.version.clone(),
        full_version: api.full_version,
        gpus: out,
    })
}
