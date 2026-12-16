// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Level 1 read-only HID report probe (`support probe --read-reports --yes`, design D2).
//!
//! Safety invariants:
//! - Requires BOTH `--read-reports` and `--yes` (`invalid_params` / `consent_required` otherwise).
//! - Only issues GET_FEATURE and GET_INPUT requests — never SET or output reports.
//! - Queries only report IDs declared in the device's report descriptor, each at most once per run.
//! - Rate limited to at most 10 requests per second (minimum 100 ms interval).

#![forbid(unsafe_code)]

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use orlum_core::hex;
use orlum_core::{Error, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::enumerate::{DeviceEnumerator, RawEnumeratedDevice, find_matching_device};
use crate::model::{DeviceSelection, SUPPORT_SCHEMA, ToolMeta, hex4};
use crate::redact::{HostIdentity, LocalSecrets, Redactor};
use crate::session::{ProbeRecord, SupportStore, now_utc_rfc3339};

/// Minimum interval between report GET requests (<= 10 requests/second).
pub const MIN_PROBE_INTERVAL: Duration = Duration::from_millis(100);

/// Read-only HID report probe backend. Deliberately exposes NO write or SET methods.
pub trait HidProbeBackend {
    fn get_feature_report(&mut self, path: &str, report_id: u8, len: usize) -> Result<Vec<u8>>;
    fn get_input_report(&mut self, path: &str, report_id: u8, len: usize) -> Result<Vec<u8>>;
}

/// Real OS read-only probe backend (Windows `HidD_GetFeature` / `HidD_GetInputReport`;
/// unsupported on non-Windows).
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemProbeBackend;

impl HidProbeBackend for SystemProbeBackend {
    fn get_feature_report(&mut self, path: &str, report_id: u8, len: usize) -> Result<Vec<u8>> {
        #[cfg(windows)]
        {
            crate::probe_win::WindowsProbeBackend.get_feature_report(path, report_id, len)
        }
        #[cfg(not(windows))]
        {
            let _ = (path, report_id, len);
            Err(Error::unsupported(
                "HID report probing is only supported on Windows",
            ))
        }
    }

    fn get_input_report(&mut self, path: &str, report_id: u8, len: usize) -> Result<Vec<u8>> {
        #[cfg(windows)]
        {
            crate::probe_win::WindowsProbeBackend.get_input_report(path, report_id, len)
        }
        #[cfg(not(windows))]
        {
            let _ = (path, report_id, len);
            Err(Error::unsupported(
                "HID report probing is only supported on Windows",
            ))
        }
    }
}

/// One attempted read in `probe.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProbedReport {
    pub interface: i32,
    pub usage_page: String,
    pub usage: String,
    pub kind: String,
    pub report_id: u8,
    pub declared_bytes: usize,
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bytes_hex: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Document saved as `probe.json` and returned by `support probe`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProbeResult {
    pub tool: ToolMeta,
    pub schema: String,
    pub probed_at_utc: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    pub vid: String,
    pub pid: String,
    pub reports_attempted: usize,
    pub reports_succeeded: usize,
    pub reports: Vec<ProbedReport>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saved_path: Option<String>,
}

/// Options for running `support probe`.
#[derive(Debug, Clone)]
pub struct ProbeRequest {
    pub selection: Option<DeviceSelection>,
    pub session_id: Option<String>,
    pub read_reports: bool,
    pub yes: bool,
    /// Pace requests at `MIN_PROBE_INTERVAL` (disable only in synthetic tests).
    pub pace: bool,
}

/// Execute a consented Level 1 read-only report probe.
pub fn run_probe(
    store: &SupportStore,
    enumerator: &dyn DeviceEnumerator,
    backend: &mut dyn HidProbeBackend,
    req: &ProbeRequest,
) -> Result<ProbeResult> {
    if !req.read_reports || !req.yes {
        return Err(Error::invalid_params(
            "refusing to read reports from the device without both `--read-reports` and `--yes`",
        )
        .with_reason(orlum_core::reason::CONSENT_REQUIRED)
        .with_hint(
            "Pass `--read-reports --yes` to allow read-only HID GET_FEATURE / GET_INPUT requests \
             for report IDs declared in the descriptor (at most once per id, <= 10/s; never sends SET or output reports).",
        ));
    }

    // Resolve target selection (explicit or from the target session).
    let (session_ctx, selection) = if let Some(ref sid) = req.session_id {
        let (dir, meta) = store.load_session(sid)?;
        let vid = u16::from_str_radix(&meta.device.vid, 16)
            .map_err(|_| Error::internal("invalid VID in session.json"))?;
        let pid = u16::from_str_radix(&meta.device.pid, 16)
            .map_err(|_| Error::internal("invalid PID in session.json"))?;
        (
            Some((dir, meta)),
            req.selection
                .clone()
                .unwrap_or(DeviceSelection::VidPid { vid, pid }),
        )
    } else if let Some(ref sel) = req.selection {
        (None, sel.clone())
    } else {
        // Default to latest session if one exists.
        let sid = store.latest_session_id()?;
        let (dir, meta) = store.load_session(&sid)?;
        let vid = u16::from_str_radix(&meta.device.vid, 16)
            .map_err(|_| Error::internal("invalid VID in session.json"))?;
        let pid = u16::from_str_radix(&meta.device.pid, 16)
            .map_err(|_| Error::internal("invalid PID in session.json"))?;
        (Some((dir, meta)), DeviceSelection::VidPid { vid, pid })
    };

    let raws = enumerator.scan_raw()?;
    let target = find_matching_device(&raws, &selection)?;

    let mut redactor = match &session_ctx {
        Some((_, meta)) => Redactor::new(
            meta.salt_bytes()?,
            meta.local_secrets.clone(),
            HostIdentity::from_env(),
        ),
        None => Redactor::new(
            {
                let mut s = vec![0u8; 32];
                fastrand::fill(&mut s);
                s
            },
            LocalSecrets::default(),
            HostIdentity::from_env(),
        ),
    };

    let reports = probe_device_reports(target, backend, &mut redactor, req.pace);
    let attempted = reports.len();
    let succeeded = reports.iter().filter(|r| r.ok).count();
    let probed_at_utc = now_utc_rfc3339();

    let mut result = ProbeResult {
        tool: ToolMeta::current(),
        schema: SUPPORT_SCHEMA.to_owned(),
        probed_at_utc: probed_at_utc.clone(),
        session_id: session_ctx.as_ref().map(|(_, m)| m.session_id.clone()),
        vid: hex4(target.vid),
        pid: hex4(target.pid),
        reports_attempted: attempted,
        reports_succeeded: succeeded,
        reports,
        saved_path: None,
    };

    if let Some((dir, mut meta)) = session_ctx {
        let probe_path = dir.join("probe.json");
        let json = serde_json::to_string_pretty(&result)
            .map_err(|e| Error::internal("failed to serialize probe.json").with_source(e))?;
        let redacted_json = redactor.redact_text(&json);
        std::fs::write(&probe_path, format!("{redacted_json}\n")).map_err(|e| {
            Error::internal(format!("failed to write '{}'", probe_path.display())).with_source(e)
        })?;
        result.saved_path = Some(probe_path.display().to_string());

        meta.probe = Some(ProbeRecord {
            probed_at_utc,
            reports_attempted: attempted,
            reports_succeeded: succeeded,
        });
        meta.log_consent(
            "probe_read_reports",
            vec!["--read-reports".to_owned(), "--yes".to_owned()],
            format!(
                "read-only GET probe on {}:{} ({succeeded}/{attempted} succeeded)",
                result.vid, result.pid
            ),
        );
        store.save_session(&dir, &meta)?;
    }

    Ok(result)
}

fn probe_device_reports(
    target: &RawEnumeratedDevice,
    backend: &mut dyn HidProbeBackend,
    redactor: &mut Redactor,
    pace: bool,
) -> Vec<ProbedReport> {
    let mut results = Vec::new();
    let mut seen: BTreeSet<(i32, String, String, &'static str, u8)> = BTreeSet::new();
    let mut last_req: Option<Instant> = None;

    for iface in &target.interfaces {
        for col in &iface.collections {
            let path = target
                .collection_paths
                .iter()
                .find(|cp| {
                    cp.interface_number == iface.number
                        && hex4(cp.usage_page) == col.usage_page
                        && hex4(cp.usage) == col.usage
                })
                .map(|cp| cp.path.as_str());
            let Some(path) = path else {
                continue;
            };

            for (kind, list) in [
                ("feature", &col.reports.feature),
                ("input", &col.reports.input),
            ] {
                for r in list {
                    let key = (
                        iface.number,
                        col.usage_page.clone(),
                        col.usage.clone(),
                        kind,
                        r.id,
                    );
                    if !seen.insert(key) {
                        continue;
                    }
                    if pace && let Some(prev) = last_req {
                        let elapsed = prev.elapsed();
                        if elapsed < MIN_PROBE_INTERVAL {
                            std::thread::sleep(MIN_PROBE_INTERVAL.checked_sub(elapsed).unwrap());
                        }
                    }
                    last_req = Some(Instant::now());

                    let outcome = if kind == "feature" {
                        backend.get_feature_report(path, r.id, r.bytes)
                    } else {
                        backend.get_input_report(path, r.id, r.bytes)
                    };
                    match outcome {
                        Ok(bytes) => results.push(ProbedReport {
                            interface: iface.number,
                            usage_page: col.usage_page.clone(),
                            usage: col.usage.clone(),
                            kind: kind.to_owned(),
                            report_id: r.id,
                            declared_bytes: r.bytes,
                            ok: true,
                            bytes_hex: Some(hex::encode_spaced(&bytes)),
                            error: None,
                        }),
                        Err(e) => results.push(ProbedReport {
                            interface: iface.number,
                            usage_page: col.usage_page.clone(),
                            usage: col.usage.clone(),
                            kind: kind.to_owned(),
                            report_id: r.id,
                            declared_bytes: r.bytes,
                            ok: false,
                            bytes_hex: None,
                            error: Some(redactor.redact_text(e.message())),
                        }),
                    }
                }
            }
        }
    }

    results
}
