// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Windows side of the experimental `gigabyte_gpu` driver: decides whether an NVIDIA GPU
//! device gets Gigabyte RGB Fusion 2 lighting zones, runs detection and the handshake over
//! NVAPI I2C, and the read-only probe behind `examples/gigabyte-gpu-probe.rs`. The protocol
//! itself is portable: [`crate::gpu_i2c::gigabyte`].
//!
//! Nothing here touches I2C unless the `[drivers]` gate allows `gigabyte_gpu`,
//! `[sensors] nvapi` is on and the card's PCI subsystem vendor is Gigabyte (`1458`). Then:
//! detection (one plain 4-byte read at `0x75` through a read-only view), then the handshake
//! (one 64-byte write and a 4-byte read). Any failure leaves the GPU without lighting zones,
//! with a log line and a status hint.

use std::sync::Arc;

use orlum_core::{DeviceId, Result, hex};

use super::nvapi::i2c::NvapiI2c;
use super::nvapi::{GpuHandle, NvApi};
use crate::gpu_i2c::PciIdentity;
use crate::gpu_i2c::gigabyte::{
    self, ADDRESS, CardMatch, Controller, DRIVER, LayoutOverrides, LayoutSource, REPLY_LEN,
};
use crate::i2c::I2cBus;

/// What the bus configuration says about `gigabyte_gpu`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Policy {
    /// The `[drivers]` gate allows the experimental driver.
    pub enabled: bool,
    /// `[sensors] nvapi`.
    pub nvapi: bool,
    /// `[gigabyte_gpu.layout]`.
    pub layouts: LayoutOverrides,
}

impl Policy {
    /// Whether this is a card of the driver, which is switched off.
    pub(super) fn is_off_for(&self, pci: PciIdentity) -> bool {
        !self.enabled && self.nvapi && gigabyte::match_card(pci, &self.layouts).is_some()
    }

    /// Whether NVAPI is needed for this card.
    pub(super) fn wants_nvapi(&self, pci: PciIdentity) -> bool {
        self.enabled && self.nvapi && gigabyte::match_card(pci, &self.layouts).is_some()
    }
}

/// Lighting and status hint for one GPU.
#[derive(Default)]
pub(super) struct Attached {
    pub controller: Option<Controller>,
    pub hint: Option<String>,
}

fn card_text(card: &CardMatch) -> String {
    match card.name {
        Some(name) => format!("Gigabyte {name} ({})", card.pci.subsystem()),
        None => format!("Gigabyte card {}", card.pci.subsystem()),
    }
}

/// The hint of a Gigabyte card whose lighting driver is switched off (worded like
/// [`crate::gated_error`]).
pub(super) fn gated_hint(card: &CardMatch) -> String {
    format!(
        "Lighting on this {} needs the experimental driver '{DRIVER}', which is switched off and has not been tested on real hardware. To try it, run `orlum driver enable {DRIVER}` as administrator. Nothing was sent to the card's lighting controller.",
        card_text(card)
    )
}

fn layout_hint(card: &CardMatch) -> Option<String> {
    (card.source == LayoutSource::UnknownCard).then(|| {
        format!(
            "The lighting layout of this card ({sub}) is not in Orlum's table, so its lighting shows as one zone that sets every hardware zone to the same colour. If you know the layout, set it in config.toml under `[gigabyte_gpu.layout]`, e.g. `\"{sub}\" = \"gaming\"` (values: {names}), and restart Orlum.",
            sub = card.pci.subsystem(),
            names = gigabyte::LayoutChoice::names(),
        )
    })
}

/// Decide and, when allowed, attach `gigabyte_gpu` lighting. `nvapi_gpu` is the loaded NVAPI
/// and this card's NVAPI GPU, when both exist. Returns no controller and no hint for cards the
/// driver does not claim.
pub(super) fn attach(
    policy: &Policy,
    pci: Option<PciIdentity>,
    nvapi_gpu: Option<(&Arc<NvApi>, GpuHandle, usize)>,
    id: &DeviceId,
) -> Attached {
    let Some(card) = pci.and_then(|p| gigabyte::match_card(p, &policy.layouts)) else {
        return Attached::default();
    };
    let no_lighting = |hint: String| Attached {
        controller: None,
        hint: Some(hint),
    };
    if !policy.enabled {
        tracing::info!(device_id = %id, bus = "os", driver = DRIVER, subsystem = %card.pci.subsystem(), "Gigabyte GPU lighting driver is switched off; nothing sent");
        return no_lighting(gated_hint(&card));
    }
    if !policy.nvapi {
        tracing::info!(device_id = %id, bus = "os", driver = DRIVER, "[sensors] nvapi = false; Gigabyte GPU lighting unavailable");
        return no_lighting(format!(
            "Lighting on this {} goes through the NVIDIA driver's nvapi64.dll, which `[sensors] nvapi = false` in config.toml switches off. Set it to true and restart Orlum.",
            card_text(&card)
        ));
    }
    let Some((api, gpu, gpu_index)) = nvapi_gpu else {
        tracing::info!(device_id = %id, bus = "os", driver = DRIVER, "no NVAPI GPU for this card; Gigabyte GPU lighting unavailable");
        return no_lighting(format!(
            "Lighting on this {} needs the NVIDIA driver's nvapi64.dll, which did not load or does not list this GPU.",
            card_text(&card)
        ));
    };
    if !api.has_i2c() {
        tracing::info!(device_id = %id, bus = "os", driver = DRIVER, "NVAPI offers no I2C functions; Gigabyte GPU lighting unavailable");
        return no_lighting(format!(
            "Lighting on this {} needs I2C access through nvapi64.dll, which this NVIDIA driver does not offer.",
            card_text(&card)
        ));
    }
    let mut bus = NvapiI2c::new(Arc::clone(api), gpu, gpu_index);
    let label = bus.label();
    if let Err(e) = gigabyte::detect(&mut bus) {
        tracing::info!(device_id = %id, bus = "os", driver = DRIVER, i2c = %label, address = ADDRESS, error = %e, "nothing answered the detection read; no Gigabyte GPU lighting, nothing written");
        return no_lighting(format!(
            "No lighting controller answered at I2C address 0x{ADDRESS:02x} on {label}, so this {} has no lighting zones. Nothing was written.",
            card_text(&card)
        ));
    }
    match Controller::open(Box::new(bus), card) {
        Ok(c) => {
            tracing::info!(
                device_id = %id,
                bus = "os",
                driver = DRIVER,
                i2c = %label,
                layout = card.layout.name(),
                layout_source = ?card.source,
                reply = %hex::encode_spaced(&c.handshake_reply()),
                "Gigabyte GPU lighting controller opened"
            );
            Attached {
                hint: layout_hint(&card),
                controller: Some(c),
            }
        }
        Err(e) => {
            tracing::warn!(device_id = %id, bus = "os", driver = DRIVER, i2c = %label, error = %e, "Gigabyte GPU handshake failed; no lighting zones");
            no_lighting(format!(
                "The lighting controller of this {} did not complete the handshake ({}), so Orlum shows no lighting zones. Run `cargo run -p orlum-drivers --example gigabyte-gpu-probe -- --handshake` and report the output.",
                card_text(&card),
                e.message()
            ))
        }
    }
}

/// Read-only report of one GPU for `examples/gigabyte-gpu-probe.rs`.
#[derive(Debug)]
pub struct GigabyteProbeReport {
    /// NVAPI enumeration index.
    pub gpu: usize,
    pub name: Option<String>,
    pub pci: Option<PciIdentity>,
    /// What `gigabyte_gpu` would claim (with no config overrides).
    pub card: Option<CardMatch>,
    /// Why no I2C transfer was made on this GPU, if none was.
    pub skipped: Option<String>,
    /// The plain 4-byte read at 0x75, or the error.
    pub read: Option<Result<[u8; REPLY_LEN]>>,
    /// The handshake reply (only with `--handshake`), or the error.
    pub handshake: Option<Result<[u8; REPLY_LEN]>>,
    /// Every I2C transfer made, in order, with its outcome.
    pub sent: Vec<String>,
}

/// Records every transfer it passes on.
struct Recording<'a> {
    inner: &'a mut dyn I2cBus,
    log: Vec<String>,
}

impl I2cBus for Recording<'_> {
    fn label(&self) -> String {
        self.inner.label()
    }

    fn i2c_write(&mut self, addr: u8, data: &[u8]) -> Result<()> {
        let r = self.inner.i2c_write(addr, data);
        self.log.push(format!(
            "write to 0x{addr:02x}, {} bytes: {} -> {}",
            data.len(),
            hex::encode_spaced(data),
            r.as_ref()
                .map_or_else(|e| e.message().to_owned(), |()| "ok".to_owned())
        ));
        r
    }

    fn i2c_read(&mut self, addr: u8, buf: &mut [u8]) -> Result<()> {
        let r = self.inner.i2c_read(addr, buf);
        self.log.push(format!(
            "read from 0x{addr:02x}, {} bytes -> {}",
            buf.len(),
            r.as_ref()
                .map_or_else(|e| e.message().to_owned(), |()| hex::encode_spaced(buf))
        ));
        r
    }
}

/// Probe every NVIDIA GPU with a Gigabyte subsystem vendor: by default exactly one plain
/// 4-byte read at 0x75 on port 1 (no write, through the read-only detection path). With
/// `handshake`, afterwards one 64-byte handshake write `10 01 00…` and one 4-byte read. No
/// lighting packet is ever sent. Other GPUs get no I2C transfer.
pub fn probe(handshake: bool) -> Result<Vec<GigabyteProbeReport>> {
    let api = Arc::new(NvApi::load()?);
    let mut out = Vec::new();
    for (index, gpu) in api.gpus()?.into_iter().enumerate() {
        let pci = api
            .pci_identifiers(gpu)
            .ok()
            .map(|p| PciIdentity::from_words(p.device_id, p.subsystem_id));
        let mut report = GigabyteProbeReport {
            gpu: index,
            name: api.full_name(gpu),
            pci,
            card: pci.and_then(|p| gigabyte::match_card(p, &LayoutOverrides::new())),
            skipped: None,
            read: None,
            handshake: None,
            sent: Vec::new(),
        };
        if pci.is_none_or(|p| p.subsystem_vendor != gigabyte::GIGABYTE_VENDOR) {
            report.skipped = Some("not a Gigabyte board (subsystem vendor is not 1458)".into());
            out.push(report);
            continue;
        }
        if !api.has_i2c() {
            report.skipped = Some("nvapi64.dll offers no NvAPI_I2CWriteEx/ReadEx".into());
            out.push(report);
            continue;
        }
        let mut bus = NvapiI2c::new(Arc::clone(&api), gpu, index);
        let mut rec = Recording {
            inner: &mut bus,
            log: Vec::new(),
        };
        report.read = Some(gigabyte::detect(&mut rec));
        if handshake {
            let mut reply = [0u8; REPLY_LEN];
            let r = rec
                .i2c_write(ADDRESS, &gigabyte::handshake_packet())
                .and_then(|()| rec.i2c_read(ADDRESS, &mut reply));
            report.handshake = Some(r.map(|()| reply));
        }
        report.sent = rec.log;
        out.push(report);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpu_i2c::gigabyte::Layout;

    const OWNER: PciIdentity = PciIdentity::from_words(0x2c05_10de, 0x41fe_1458);

    fn id() -> DeviceId {
        DeviceId::new("os", 0x10de, 0x2c05, "gpu0").unwrap()
    }

    #[test]
    fn gated_off_sends_nothing_and_hints() {
        // No NVAPI is passed at all: with the driver off, I2C cannot even be reached.
        let a = attach(&Policy::default(), Some(OWNER), None, &id());
        assert!(a.controller.is_none());
        let hint = a.hint.expect("hint");
        assert!(
            hint.contains("orlum driver enable gigabyte_gpu") && hint.contains("1458:41fe"),
            "{hint}"
        );
        // Not Gigabyte: no hint, nothing.
        let asus = PciIdentity::from_words(0x2c05_10de, 0x4183_1043);
        let a = attach(&Policy::default(), Some(asus), None, &id());
        assert!(a.controller.is_none() && a.hint.is_none());
    }

    #[test]
    fn policy_needs_gate_setting_and_card() {
        let on = Policy {
            enabled: true,
            nvapi: true,
            layouts: LayoutOverrides::new(),
        };
        assert!(on.wants_nvapi(OWNER));
        assert!(
            !Policy {
                enabled: false,
                ..on.clone()
            }
            .wants_nvapi(OWNER)
        );
        assert!(
            !Policy {
                nvapi: false,
                ..on.clone()
            }
            .wants_nvapi(OWNER)
        );
        let other = PciIdentity::from_words(0x2782_10de, 0x40df_1458); // RTX 4070 Ti, legacy
        assert!(!on.wants_nvapi(other));
        // nvapi off with the driver on: a hint naming the setting, no transfer.
        let a = attach(
            &Policy {
                nvapi: false,
                ..on.clone()
            },
            Some(OWNER),
            None,
            &id(),
        );
        assert!(a.hint.unwrap().contains("[sensors] nvapi = false"));
        // Driver on but no NVAPI GPU.
        let a = attach(&on, Some(OWNER), None, &id());
        assert!(a.controller.is_none() && a.hint.is_some());
    }

    #[test]
    fn unknown_layout_hint_names_the_config_key() {
        let card = gigabyte::match_card(OWNER, &LayoutOverrides::new()).unwrap();
        let h = layout_hint(&card).unwrap();
        assert!(
            h.contains("[gigabyte_gpu.layout]") && h.contains("\"1458:41fe\" = \"gaming\""),
            "{h}"
        );
        let known = CardMatch {
            source: LayoutSource::Table,
            layout: Layout::Gaming,
            ..card
        };
        assert!(layout_hint(&known).is_none());
    }
}
