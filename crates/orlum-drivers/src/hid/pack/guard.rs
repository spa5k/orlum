// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! What a user pack may send (runtime-device-packs design D4): only reports that the matched
//! interface declares, with the same report id and length. Repository packs were reviewed and
//! are not checked here.

use std::collections::BTreeSet;

use orlum_core::{Error, Result};

use super::expr::Token;
use super::schema::WriteKind;
use super::{Pack, PackDevice, Template};
use crate::hid::descriptor::{ReportDescriptor, ReportKind};
use crate::hid::{HidCandidate, HidInterface};

/// The reports an interface declares, as `(report id, length including the id byte)`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Declared {
    output: BTreeSet<(u8, usize)>,
    feature: BTreeSet<(u8, usize)>,
}

impl Declared {
    /// What enumeration read from Windows, without opening the device.
    pub fn of_interface(i: &HidInterface) -> Self {
        Self {
            output: i.output_reports.iter().copied().collect(),
            feature: i.feature_reports.iter().copied().collect(),
        }
    }

    /// Add the reports of a parsed report descriptor. It counts padding that the enumeration
    /// cannot see, so a length may be in one and not in the other.
    #[must_use]
    pub fn with_descriptor(mut self, d: &ReportDescriptor) -> Self {
        let of = |kind| d.reports_of(kind).map(|r| (r.id, 1 + r.byte_len()));
        self.output.extend(of(ReportKind::Output));
        self.feature.extend(of(ReportKind::Feature));
        self
    }

    fn of(&self, kind: WriteKind) -> &BTreeSet<(u8, usize)> {
        match kind {
            WriteKind::Output => &self.output,
            WriteKind::Feature => &self.feature,
        }
    }

    /// Whether the interface declares this report.
    pub fn allows(&self, kind: WriteKind, id: u8, len: usize) -> bool {
        self.of(kind).contains(&(id, len))
    }

    /// The declared reports of `kind`, for an error message.
    fn describe(&self, kind: WriteKind) -> String {
        let list: Vec<String> = self
            .of(kind)
            .iter()
            .map(|(id, len)| format!("id 0x{id:02x} with {len} bytes"))
            .collect();
        if list.is_empty() {
            "none".to_owned()
        } else {
            list.join(", ")
        }
    }
}

const fn kind_name(kind: WriteKind) -> &'static str {
    match kind {
        WriteKind::Output => "output",
        WriteKind::Feature => "feature",
    }
}

/// Every template the pack can send, with the field it comes from.
fn templates(pack: &Pack) -> Vec<(String, &Template)> {
    fn push<'a>(out: &mut Vec<(String, &'a Template)>, field: &str, list: &'a [Template]) {
        out.extend(
            list.iter()
                .enumerate()
                .map(|(i, t)| (format!("{field}[{i}]"), t)),
        );
    }
    let mut out = Vec::new();
    if let Some(d) = &pack.direct {
        push(&mut out, "direct.init", &d.init);
        push(&mut out, "direct.first_packet", &d.first_packet);
        push(&mut out, "direct.packet", &d.packet);
        push(&mut out, "direct.commit", &d.commit);
        push(&mut out, "direct.release", &d.release);
    }
    for (i, m) in pack.modes.iter().enumerate() {
        push(&mut out, &format!("mode[{i}].packet"), &m.packets);
    }
    for (i, p) in pack.properties.iter().enumerate() {
        if let Some(t) = &p.request {
            out.push((format!("property[{i}].request"), t));
        }
    }
    out
}

/// The report id of a template for `dev`: its first byte, when it does not depend on colours
/// or on the zone.
fn report_id(t: &Template, dev: &PackDevice) -> Option<u8> {
    match t.tokens.first() {
        None => Some(t.pad),
        Some(Token::Byte(b)) => Some(*b),
        Some(Token::Expr(e)) => e
            .eval(&|name| dev.params.get(name).copied())
            .ok()
            .map(|v| v.to_le_bytes()[0]),
        Some(_) => None,
    }
}

/// Check that `pack` sends only reports in `declared` when it drives `pack.devices[index]`.
/// Nothing is sent.
pub fn check_declared(pack: &Pack, index: usize, declared: &Declared) -> Result<()> {
    let dev = pack
        .devices
        .get(index)
        .ok_or_else(|| Error::internal(format!("pack '{}' has no device[{index}]", pack.id)))?;
    for (field, t) in templates(pack) {
        let Some(id) = report_id(t, dev) else {
            return Err(Error::invalid_params(format!(
                "pack '{}': {field}: the first byte is the report id and must be a fixed number",
                pack.id
            )));
        };
        if !declared.allows(t.write, id, t.len) {
            return Err(undeclared(pack, &field, t.write, id, t.len, declared));
        }
    }
    Ok(())
}

fn undeclared(
    pack: &Pack,
    field: &str,
    kind: WriteKind,
    id: u8,
    len: usize,
    declared: &Declared,
) -> Error {
    let name = kind_name(kind);
    Error::invalid_params(format!(
        "pack '{}': {field}: the device declares no {name} report with id 0x{id:02x} and {len} bytes",
        pack.id
    ))
    .with_hint(format!(
        "Declared {name} reports: {}. Lengths include the report id byte. Nothing was sent to the device.",
        declared.describe(kind)
    ))
}

/// The same rule for one rendered report, checked right before it is written.
pub(super) fn check_packet(
    pack: &Pack,
    kind: WriteKind,
    bytes: &[u8],
    declared: &Declared,
) -> Result<()> {
    let id = bytes.first().copied().unwrap_or(0);
    if declared.allows(kind, id, bytes.len()) {
        return Ok(());
    }
    Err(undeclared(pack, "packet", kind, id, bytes.len(), declared))
}

/// Check that `pack` may drive the connected device `h`: it matches, and it declares every
/// report the pack can send. Opens the interface to read its report descriptor, and sends
/// nothing.
pub fn check_candidate(pack: &Pack, h: &HidCandidate) -> Result<()> {
    let (index, iface) = pack.find(h).ok_or_else(|| {
        Error::not_found(format!(
            "{} has no interface matching pack '{}'",
            h.id, pack.id
        ))
    })?;
    let mut declared = Declared::of_interface(iface);
    if let Err(first) = check_declared(pack, index, &declared) {
        // The enumeration cannot see padding; the descriptor decides.
        let Some(d) = read_descriptor(h, iface) else {
            return Err(first);
        };
        declared = declared.with_descriptor(&d);
        return check_declared(pack, index, &declared);
    }
    Ok(())
}

fn read_descriptor(h: &HidCandidate, iface: &HidInterface) -> Option<ReportDescriptor> {
    let transport = crate::hid::open_device(h, iface, "pack check").ok()?;
    let bytes = transport.report_descriptor().ok()?;
    Some(ReportDescriptor::parse(&bytes))
}
