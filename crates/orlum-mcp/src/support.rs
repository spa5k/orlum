// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! MCP device-support tools and the `device_support` prompt (design D10, D11).
//!
//! Safety invariant: ONLY the seven local/passive/read-only support tools are exposed here:
//! `support_enumerate`, `support_start_session`, `support_status`, `support_mark`,
//! `support_analyze`, `support_bundle`, `support_report_draft`.
//!
//! Deliberately NOT exposed over MCP:
//! - `support probe --read-reports`
//! - `support replay`
//! - `support review --approve`
//! - `support report --open | --gh`
//! - `support capture start`
//! - `support session clean`

#![forbid(unsafe_code)]

use orlum_core::Error;
use orlum_support::DeviceSelection;
use orlum_support::analyze::{AnalyzeResult, analyze_session};
use orlum_support::bundle::{BundleOptions, BundleResult, build_bundle};
use orlum_support::capture::{CaptureCheckResult, SystemCaptureEnvironment, check_capture};
use orlum_support::enumerate::{SystemEnumerator, enumerate_device, enumerate_summary};
use orlum_support::marks::{MarkEntry, MarkKind, MarkResult, append_mark, read_marks};
use orlum_support::report::{ReportResult, ReportTemplate, render_report_draft};
use orlum_support::session::{
    SessionDeviceKey, SessionListResult, StartSessionResult, SupportStore, list_sessions,
    start_session,
};
use rmcp::ErrorData;
use rmcp::handler::server::tool::schema_for_input;
use rmcp::model::{
    GetPromptRequestParams, GetPromptResponse, GetPromptResult, Prompt, PromptArgument,
    PromptMessage, Role, Tool, ToolAnnotations,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::errors::{Topic, error_json};
use crate::tools::ToolOutput;

/// Embedded copy of `docs/agents/device-support.md`, version-matched to the binary.
pub(crate) const DEVICE_SUPPORT_PLAYBOOK: &str =
    include_str!("../../../docs/agents/device-support.md");

/// Prompt name exposed via MCP `prompts/list` and `prompts/get`.
pub(crate) const DEVICE_SUPPORT_PROMPT_NAME: &str = "device_support";

// -----------------------------------------------------------------------------------------------
// Tool argument & result schemas

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct SupportEnumerateArgs {
    /// Optional Orlum device id (or `<vid4>:<pid4>`). Omit to list all connected USB HID devices.
    #[serde(default)]
    pub device: Option<String>,
    /// Optional 4-digit hex USB Vendor ID (must be paired with `pid`).
    #[serde(default)]
    pub vid: Option<String>,
    /// Optional 4-digit hex USB Product ID (must be paired with `vid`).
    #[serde(default)]
    pub pid: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub(crate) enum SupportEnumerateOut {
    Device(Box<orlum_support::DeviceEnumerateDoc>),
    Summary(orlum_support::EnumerateSummary),
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct SupportStartSessionArgs {
    /// Optional Orlum device id (or `<vid4>:<pid4>`). Specify either `device` or `vid`+`pid`.
    #[serde(default)]
    pub device: Option<String>,
    /// 4-digit hex USB Vendor ID (paired with `pid`).
    #[serde(default)]
    pub vid: Option<String>,
    /// 4-digit hex USB Product ID (paired with `vid`).
    #[serde(default)]
    pub pid: Option<String>,
    /// Optional short slug (1-32 chars from a-z, 0-9, `-`, `_`) appended to the session folder name.
    #[serde(default)]
    pub name: Option<String>,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct SupportStatusArgs {
    /// Optional session id to inspect in detail (defaults to the most recently started session if any).
    #[serde(default)]
    pub session: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub(crate) struct ActiveSessionStatus {
    pub session_id: String,
    pub created_utc: String,
    pub device: SessionDeviceKey,
    pub has_capture: bool,
    pub has_analysis: bool,
    pub has_probe: bool,
    pub has_bundle: bool,
    pub approved: bool,
    pub marks: Vec<MarkEntry>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub(crate) struct SupportStatusOut {
    pub sessions: SessionListResult,
    pub capture_check: CaptureCheckResult,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_session: Option<ActiveSessionStatus>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct SupportMarkArgs {
    /// Short human label describing the single change just confirmed by the user (e.g. `"DPI 1600"`).
    pub label: String,
    /// Optional session id (defaults to the most recently started session).
    #[serde(default)]
    pub session: Option<String>,
    /// Mark kind: `normal` (default), `save` (onboard memory save), or `firmware`.
    #[serde(default)]
    pub kind: Option<MarkKind>,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct SupportAnalyzeArgs {
    /// Optional session id (defaults to the most recently started session).
    #[serde(default)]
    pub session: Option<String>,
    /// Optional clock offset in milliseconds when aligning marks with capture timestamps.
    #[serde(default)]
    pub offset_ms: Option<i64>,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct SupportBundleArgs {
    /// Optional session id (defaults to the most recently started session).
    #[serde(default)]
    pub session: Option<String>,
    /// Include a filtered target-device-only capture (`capture.filtered.pcapng`), default false.
    #[serde(default)]
    pub include_pcap: Option<bool>,
    /// Keep standard HID keyboard/mouse/consumer input reports in the filtered capture (default false; requires `include_pcap: true`).
    #[serde(default)]
    pub include_standard_input: Option<bool>,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct SupportReportDraftArgs {
    /// Optional session id (defaults to the most recently started session).
    #[serde(default)]
    pub session: Option<String>,
    /// Issue template: `device-request` or `capture-submission` (auto-selected when omitted).
    #[serde(default)]
    pub template: Option<ReportTemplate>,
    /// Optional GitHub repository slug `owner/repo` (default `spa5k/orlum`).
    #[serde(default)]
    pub repo: Option<String>,
}

// -----------------------------------------------------------------------------------------------
// Tool & prompt definitions

#[expect(
    clippy::panic,
    reason = "the schemas are derived from Rust types: a bad one is a bug caught by the first start"
)]
fn def<I: JsonSchema + 'static, O: JsonSchema + 'static>(
    name: &'static str,
    title: &str,
    description: &'static str,
    annotations: ToolAnnotations,
) -> Tool {
    let input = schema_for_input::<I>()
        .unwrap_or_else(|e| panic!("invalid input schema for support tool '{name}': {e}"));
    Tool::new(name, description, input)
        .with_title(title)
        .with_output_schema::<O>()
        .with_annotations(annotations)
}

fn read_only(title: &str) -> ToolAnnotations {
    ToolAnnotations::with_title(title)
        .read_only(true)
        .open_world(false)
}

fn local_write(title: &str, idempotent: bool) -> ToolAnnotations {
    ToolAnnotations::with_title(title)
        .read_only(false)
        .destructive(false)
        .idempotent(idempotent)
        .open_world(false)
}

/// Build definitions for the seven allowed device-support MCP tools.
pub(crate) fn tool_defs() -> Vec<Tool> {
    vec![
        def::<SupportEnumerateArgs, SupportEnumerateOut>(
            "support_enumerate",
            "Enumerate USB HID devices passively",
            "Passively enumerate connected USB HID devices using OS-cached descriptors only (sends nothing to any device). Pass `vid` and `pid` (4-hex each) or `device` for full redacted descriptor/interface/report details of one device, or omit all arguments for a summary table of all connected USB HID devices.",
            read_only("Enumerate USB HID devices passively"),
        ),
        def::<SupportStartSessionArgs, StartSessionResult>(
            "support_start_session",
            "Start a device support session",
            "Create a new local device support session folder under the user's profile with `session.json` and a redacted `enumerate.json` for the selected USB HID device (pass `vid`+`pid` or `device`, plus optional `name` slug).",
            local_write("Start a device support session", false),
        ),
        def::<SupportStatusArgs, SupportStatusOut>(
            "support_status",
            "Get device support status",
            "Read-only status of local support sessions, capture tool prerequisites (USBPcap, Wireshark, elevation, device root hub, next step), and marks/capture/analysis/bundle/approval state for a session.",
            read_only("Get device support status"),
        ),
        def::<SupportMarkArgs, MarkResult>(
            "support_mark",
            "Record a timestamped capture mark",
            "Append a timestamped label (`normal`, `save`, or `firmware`) to a support session (defaults to the latest session). Call only after the user confirms they performed the single setting change in the vendor app.",
            local_write("Record a timestamped capture mark", false),
        ),
        def::<SupportAnalyzeArgs, AnalyzeResult>(
            "support_analyze",
            "Analyze a captured support session",
            "Parse the session's raw USB capture and marks into deterministic `analysis.json` and `notes.md` for the target device only (all other devices are discarded and firmware payloads are omitted).",
            local_write("Analyze a captured support session", true),
        ),
        def::<SupportBundleArgs, BundleResult>(
            "support_bundle",
            "Build a redacted support bundle",
            "Stage a redacted, reviewable support bundle and deterministic zip archive, running the fail-closed leftover privacy scan. Raw captures are never included; set `include_pcap: true` only when a filtered target-only capture is needed. Rebuilding clears any prior approval.",
            local_write("Build a redacted support bundle", true),
        ),
        def::<SupportReportDraftArgs, ReportResult>(
            "support_report_draft",
            "Render a draft GitHub issue report",
            "Render a GitHub issue title and markdown body from a session's bundle (`device-request` or `capture-submission`). Strictly read-only: never opens a browser, never invokes `gh`, and never sends data off the machine.",
            read_only("Render a draft GitHub issue report"),
        ),
    ]
}

/// Prompt list served by `prompts/list`.
pub(crate) fn prompt_defs() -> Vec<Prompt> {
    vec![
        Prompt::new(
            DEVICE_SUPPORT_PROMPT_NAME,
            Some("Self-contained playbook guiding an AI agent through Orlum's safe, privacy-preserving device support workflow."),
            Some(vec![
                PromptArgument::new("device")
                    .with_title("Target device")
                    .with_description(
                        "Optional device name, VID:PID, or Orlum device id the user wants to collect support data for.",
                    )
                    .with_required(false),
            ]),
        )
        .with_title("Device support playbook"),
    ]
}

/// Serve `prompts/get` for `device_support`.
pub(crate) fn get_prompt(request: GetPromptRequestParams) -> Result<GetPromptResponse, ErrorData> {
    if request.name != DEVICE_SUPPORT_PROMPT_NAME {
        return Err(ErrorData::invalid_params(
            format!("unknown prompt '{}'", request.name),
            None,
        ));
    }
    let device_arg = request
        .arguments
        .as_ref()
        .and_then(|map| map.get("device"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let text = match device_arg {
        Some(dev) => {
            format!("Target device requested by the user: {dev}\n\n{DEVICE_SUPPORT_PLAYBOOK}")
        }
        None => DEVICE_SUPPORT_PLAYBOOK.to_owned(),
    };

    let result = GetPromptResult::new(vec![PromptMessage::new_text(Role::User, text)])
        .with_description(format!(
            "Orlum v{} device support playbook",
            env!("CARGO_PKG_VERSION")
        ));
    Ok(result.into())
}

// -----------------------------------------------------------------------------------------------
// Tool dispatch

/// Returns `true` if `name` is one of the seven support tools.
pub(crate) fn is_support_tool(name: &str) -> bool {
    matches!(
        name,
        "support_enumerate"
            | "support_start_session"
            | "support_status"
            | "support_mark"
            | "support_analyze"
            | "support_bundle"
            | "support_report_draft"
    )
}

fn parse_args<T: serde::de::DeserializeOwned>(
    tool: &str,
    args: Option<serde_json::Map<String, Value>>,
) -> Result<T, ErrorData> {
    serde_json::from_value(Value::Object(args.unwrap_or_default())).map_err(|e| {
        ErrorData::invalid_params(format!("invalid arguments for tool {tool}: {e}"), None)
    })
}

fn ok<T: Serialize>(v: &T) -> ToolOutput {
    match serde_json::to_value(v) {
        Ok(val) => ToolOutput::Ok(val, Vec::new()),
        Err(e) => fail(&Error::internal(format!("cannot encode tool result: {e}"))),
    }
}

fn fail(err: &Error) -> ToolOutput {
    ToolOutput::Err(error_json(err, Topic::General, None))
}

/// Dispatch one support MCP tool call locally (no daemon connection required).
pub(crate) fn call_support_tool(
    name: &str,
    args: Option<serde_json::Map<String, Value>>,
) -> Result<ToolOutput, ErrorData> {
    let out = match name {
        "support_enumerate" => handle_enumerate(parse_args(name, args)?),
        "support_start_session" => handle_start_session(parse_args(name, args)?),
        "support_status" => handle_status(parse_args(name, args)?),
        "support_mark" => handle_mark(parse_args(name, args)?),
        "support_analyze" => handle_analyze(parse_args(name, args)?),
        "support_bundle" => handle_bundle(parse_args(name, args)?),
        "support_report_draft" => handle_report_draft(parse_args(name, args)?),
        _ => {
            return Err(ErrorData::invalid_params(
                format!("unknown tool '{name}'"),
                None,
            ));
        }
    };
    Ok(out)
}

fn handle_enumerate(args: SupportEnumerateArgs) -> ToolOutput {
    let sel = match DeviceSelection::from_args(
        args.device.as_deref(),
        args.vid.as_deref(),
        args.pid.as_deref(),
    ) {
        Ok(s) => s,
        Err(e) => return fail(&e),
    };
    let enumerator = SystemEnumerator;
    match sel {
        None => match enumerate_summary(&enumerator) {
            Ok(summary) => ok(&SupportEnumerateOut::Summary(summary)),
            Err(e) => fail(&e),
        },
        Some(s) => match enumerate_device(&enumerator, &s) {
            Ok(doc) => ok(&SupportEnumerateOut::Device(Box::new(doc))),
            Err(e) => fail(&e),
        },
    }
}

fn handle_start_session(args: SupportStartSessionArgs) -> ToolOutput {
    let store = match SupportStore::default_user() {
        Ok(s) => s,
        Err(e) => return fail(&e),
    };
    let sel = match DeviceSelection::from_args(
        args.device.as_deref(),
        args.vid.as_deref(),
        args.pid.as_deref(),
    ) {
        Ok(Some(s)) => s,
        Ok(None) => {
            return fail(
                &Error::invalid_params("a target device is required to start a session")
                    .with_hint("Pass `vid` and `pid` (e.g. `093a` / `522c`) or `device`."),
            );
        }
        Err(e) => return fail(&e),
    };
    let enumerator = SystemEnumerator;
    match start_session(&store, &enumerator, &sel, args.name.as_deref()) {
        Ok(res) => ok(&res),
        Err(e) => fail(&e),
    }
}

fn handle_status(args: SupportStatusArgs) -> ToolOutput {
    let store = match SupportStore::default_user() {
        Ok(s) => s,
        Err(e) => return fail(&e),
    };
    let sessions = match list_sessions(&store) {
        Ok(l) => l,
        Err(e) => return fail(&e),
    };
    let env = SystemCaptureEnvironment;
    let capture_check = match check_capture(&store, args.session.as_deref(), &env) {
        Ok(c) => c,
        Err(e) => return fail(&e),
    };

    let target_sid = match args.session.as_deref() {
        Some(id) => Some(id.to_owned()),
        None => sessions.sessions.first().map(|s| s.session_id.clone()),
    };

    let active_session = match target_sid {
        Some(sid) => match store.load_session(&sid) {
            Ok((dir, meta)) => {
                let marks = read_marks(&dir).unwrap_or_default();
                let has_capture = meta
                    .capture
                    .as_ref()
                    .is_some_and(|c| dir.join(&c.filename).is_file())
                    || dir.join("capture.pcapng").is_file()
                    || dir.join("capture.pcap").is_file();
                let has_analysis = dir.join("analysis.json").is_file();
                let has_probe = dir.join("probe.json").is_file();
                let has_bundle = dir.join("bundle").join("manifest.json").is_file();
                let approved = has_bundle && meta.is_approved();
                Some(ActiveSessionStatus {
                    session_id: meta.session_id,
                    created_utc: meta.created_utc,
                    device: meta.device,
                    has_capture,
                    has_analysis,
                    has_probe,
                    has_bundle,
                    approved,
                    marks,
                })
            }
            Err(e) => return fail(&e),
        },
        None => None,
    };

    ok(&SupportStatusOut {
        sessions,
        capture_check,
        active_session,
    })
}

fn handle_mark(args: SupportMarkArgs) -> ToolOutput {
    let store = match SupportStore::default_user() {
        Ok(s) => s,
        Err(e) => return fail(&e),
    };
    match append_mark(
        &store,
        args.session.as_deref(),
        &args.label,
        args.kind.unwrap_or(MarkKind::Normal),
    ) {
        Ok(res) => ok(&res),
        Err(e) => fail(&e),
    }
}

fn handle_analyze(args: SupportAnalyzeArgs) -> ToolOutput {
    let store = match SupportStore::default_user() {
        Ok(s) => s,
        Err(e) => return fail(&e),
    };
    let sid = match store.resolve_session_id(args.session.as_deref()) {
        Ok(id) => id,
        Err(e) => return fail(&e),
    };
    match analyze_session(&store, &sid, args.offset_ms) {
        Ok(res) => ok(&res),
        Err(e) => fail(&e),
    }
}

fn handle_bundle(args: SupportBundleArgs) -> ToolOutput {
    let store = match SupportStore::default_user() {
        Ok(s) => s,
        Err(e) => return fail(&e),
    };
    let sid = match store.resolve_session_id(args.session.as_deref()) {
        Ok(id) => id,
        Err(e) => return fail(&e),
    };
    match build_bundle(
        &store,
        &sid,
        BundleOptions {
            include_pcap: args.include_pcap.unwrap_or(false),
            include_standard_input: args.include_standard_input.unwrap_or(false),
        },
    ) {
        Ok(res) => ok(&res),
        Err(e) => fail(&e),
    }
}

fn handle_report_draft(args: SupportReportDraftArgs) -> ToolOutput {
    let store = match SupportStore::default_user() {
        Ok(s) => s,
        Err(e) => return fail(&e),
    };
    let sid = match store.resolve_session_id(args.session.as_deref()) {
        Ok(id) => id,
        Err(e) => return fail(&e),
    };
    match render_report_draft(&store, &sid, args.template, args.repo.as_deref()) {
        Ok(res) => ok(&res),
        Err(e) => fail(&e),
    }
}
