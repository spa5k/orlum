// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Output rendering: `orlum.v1` JSON envelopes, NDJSON watch events, and human text.

use std::io::{self, IsTerminal, Write};

use orlum_core::{DeviceStatus, Error, ParamKind, ParamValue, Source};
use orlum_proto::types::{
    DeviceDetail, DevicesListResult, EffectsListResult, MutationResult, Notification, Outcome,
    ProfilesListResult, ProfilesSaveResult, StateGetResult, StatusResult, Warning,
};
use serde::Serialize;

/// Schema tag emitted in every `--json` envelope and `watch` NDJSON line.
pub(crate) const SCHEMA_VERSION: &str = "orlum.v1";

/// Output renderer shared by every CLI command.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Output {
    pub json: bool,
    stdout_color: bool,
    stderr_color: bool,
}

impl Output {
    /// Colors are used only on a terminal and only when `NO_COLOR` is unset and `--json` is off.
    pub(crate) fn new(json: bool) -> Self {
        let no_color = std::env::var_os("NO_COLOR").is_some();
        let color = !json && !no_color;
        Self {
            json,
            stdout_color: color && io::stdout().is_terminal(),
            stderr_color: color && io::stderr().is_terminal(),
        }
    }

    /// Success: the JSON envelope on `stdout` (with `warnings` only when non-empty), or the
    /// human output followed by `warning:` lines on `stderr`.
    pub(crate) fn emit<T: Serialize>(&self, data: &T, warnings: &[Warning], human: impl FnOnce()) {
        if self.json {
            let env = SuccessEnvelope {
                schema: SCHEMA_VERSION,
                ok: true,
                data,
                warnings,
            };
            match serde_json::to_string(&env) {
                Ok(line) => {
                    let mut out = io::stdout().lock();
                    let _ = writeln!(out, "{line}");
                    let _ = out.flush();
                }
                Err(e) => self.error(&Error::internal(format!(
                    "cannot serialize command output: {e}"
                ))),
            }
        } else {
            human();
            self.print_warnings(warnings);
        }
    }

    /// Failure: the JSON error envelope on `stderr`, or `error:` / `hint:` lines. Nothing on stdout.
    pub(crate) fn error(&self, err: &Error) {
        let mut stderr = io::stderr().lock();
        // Display: the message and its attached cause (`message: cause`).
        let message = err.to_string();
        if self.json {
            let env = ErrorEnvelope {
                schema: SCHEMA_VERSION,
                ok: false,
                error: ErrorBody {
                    code: err.code(),
                    message: &message,
                    hint: err.hint(),
                    reason: err.reason(),
                },
            };
            let line = serde_json::to_string(&env).unwrap_or_else(|e| {
                format!(
                    r#"{{"schema":"{SCHEMA_VERSION}","ok":false,"error":{{"code":"internal","message":"cannot serialize error: {e}","hint":null}}}}"#
                )
            });
            let _ = writeln!(stderr, "{line}");
        } else {
            let _ = writeln!(
                stderr,
                "{} {}",
                self.stderr_style("1;31", "error:"),
                message
            );
            if let Some(hint) = err.hint() {
                let _ = writeln!(stderr, "{} {hint}", self.stderr_style("1;36", "hint:"));
            }
        }
        let _ = stderr.flush();
    }

    /// One plain line on `stderr` in human mode, and nothing with `--json` (stdout holds
    /// only the envelope, stderr only errors). For progress notes such as "press the
    /// button now".
    pub(crate) fn note(&self, line: &str) {
        if self.json {
            return;
        }
        let mut stderr = io::stderr().lock();
        let _ = writeln!(stderr, "{line}");
        let _ = stderr.flush();
    }

    /// `warning:` / `hint:` lines on `stderr` (human mode only; JSON puts them in the envelope).
    pub(crate) fn print_warnings(&self, warnings: &[Warning]) {
        if self.json || warnings.is_empty() {
            return;
        }
        let mut stderr = io::stderr().lock();
        for w in warnings {
            let _ = writeln!(
                stderr,
                "{} {}",
                self.stderr_style("1;33", "warning:"),
                w.message
            );
            if let Some(hint) = &w.hint {
                let _ = writeln!(stderr, "{} {hint}", self.stderr_style("1;36", "hint:"));
            }
        }
        let _ = stderr.flush();
    }

    /// One `watch` NDJSON line `{"schema","event","data"}`, flushed immediately.
    pub(crate) fn watch_event(&self, notification: &Notification) -> io::Result<()> {
        let value = serde_json::to_value(notification).unwrap_or(serde_json::Value::Null);
        let env = WatchEnvelope {
            schema: SCHEMA_VERSION,
            event: notification.method(),
            data: value
                .get("params")
                .cloned()
                .unwrap_or(serde_json::Value::Null),
        };
        let line = serde_json::to_string(&env).unwrap_or_else(|_| {
            format!(
                r#"{{"schema":"{SCHEMA_VERSION}","event":"{}","data":null}}"#,
                notification.method()
            )
        });
        let mut out = io::stdout().lock();
        out.write_all(line.as_bytes())?;
        out.write_all(b"\n")?;
        out.flush()
    }

    fn stdout_style(&self, code: &str, text: &str) -> String {
        if self.stdout_color {
            format!("\x1b[{code}m{text}\x1b[0m")
        } else {
            text.to_owned()
        }
    }

    fn stderr_style(&self, code: &str, text: &str) -> String {
        if self.stderr_color {
            format!("\x1b[{code}m{text}\x1b[0m")
        } else {
            text.to_owned()
        }
    }

    fn status_badge(&self, status: DeviceStatus) -> String {
        let code = match status {
            DeviceStatus::Ok => "32",
            DeviceStatus::Offline | DeviceStatus::Busy => "33",
            DeviceStatus::AccessDenied | DeviceStatus::Unsupported | DeviceStatus::Error => "31",
        };
        self.stdout_style(code, status.as_str())
    }

    fn outcome_badge(&self, outcome: Outcome) -> String {
        let (code, text) = match outcome {
            Outcome::Applied => ("32", "applied"),
            Outcome::Deferred => ("33", "deferred"),
            Outcome::Skipped => ("33", "skipped"),
            Outcome::Absent => ("2", "absent"),
            Outcome::Failed => ("31", "failed"),
        };
        self.stdout_style(code, text)
    }

    pub(crate) fn render_devices(&self, result: &DevicesListResult) {
        let mut out = io::stdout().lock();
        if result.devices.is_empty() {
            let _ = writeln!(out, "No devices found.");
            return;
        }
        let id_w = result
            .devices
            .iter()
            .map(|d| d.id.to_string().len())
            .max()
            .unwrap_or(2)
            .max(2);
        let kind_w = result
            .devices
            .iter()
            .map(|d| d.kind.len())
            .max()
            .unwrap_or(4);
        let status_w = result
            .devices
            .iter()
            .map(|d| d.status.as_str().len())
            .max()
            .unwrap_or(6)
            .max(6);

        let _ = writeln!(
            out,
            "{:<id_w$}  {:<kind_w$}  {:<status_w$}  {:>4}  NAME",
            "ID", "KIND", "STATUS", "LEDS"
        );
        for d in &result.devices {
            let leds: usize = d.zones.iter().map(|z| z.led_count).sum();
            let status = self.status_badge(d.status);
            let pad = " ".repeat(status_w.saturating_sub(d.status.as_str().len()));
            // `DeviceId`'s Display ignores format width, so pad its text explicitly.
            let _ = writeln!(
                out,
                "{:<id_w$}  {:<kind_w$}  {status}{pad}  {leds:>4}  {}{}",
                d.id.to_string(),
                d.kind,
                d.name,
                if d.experimental {
                    "  (experimental)"
                } else {
                    ""
                }
            );
            if let Some(hint) = &d.hint {
                let _ = writeln!(out, "  hint: {hint}");
            }
        }
    }

    pub(crate) fn render_info(&self, devices: &[DeviceDetail]) {
        let mut out = io::stdout().lock();
        for (idx, detail) in devices.iter().enumerate() {
            if idx > 0 {
                let _ = writeln!(out);
            }
            let s = &detail.summary;
            let total_leds: usize = s.zones.iter().map(|z| z.led_count).sum();
            let _ = writeln!(out, "{} ({})", self.stdout_style("1", &s.name), s.id);
            let _ = writeln!(out, "  id:         {}", s.id);
            let _ = writeln!(out, "  kind:       {}", s.kind);
            if !s.vendor.is_empty() {
                let _ = writeln!(out, "  vendor:     {}", s.vendor);
            }
            let _ = writeln!(out, "  status:     {}", self.status_badge(s.status));
            if let Some(hint) = &s.hint {
                let _ = writeln!(out, "  hint:       {hint}");
            }
            let _ = writeln!(out, "  location:   {}", s.location);
            if let Some(serial) = &s.serial {
                let _ = writeln!(out, "  serial:     {serial}");
            }
            let _ = writeln!(out, "  leds:       {total_leds}");
            let _ = writeln!(
                out,
                "  caps:       direct={} per_led={} hardware_modes={} hardware_brightness={} resizable_zones={} format={}",
                s.caps.direct,
                s.caps.per_led,
                s.caps.hardware_modes,
                s.caps.hardware_brightness,
                s.caps.resizable_zones,
                s.caps.output_format
            );
            let keepalive = s
                .keepalive_interval_ms
                .map_or_else(|| "none".to_owned(), |ms| format!("{ms} ms"));
            let _ = writeln!(
                out,
                "  timing:     min_frame_interval={} ms keepalive={keepalive}",
                s.min_frame_interval_ms
            );
            if !s.zones.is_empty() {
                let _ = writeln!(out, "  zones:");
                for z in &s.zones {
                    let resize = z
                        .resizable
                        .map_or_default(|r| format!(" resizable {}..={}", r.min, r.max));
                    let _ = writeln!(
                        out,
                        "    - {} [{}, {} LEDs]{resize}",
                        z.name, z.shape, z.led_count
                    );
                }
            }
            if !detail.mode_params.is_empty() {
                let _ = writeln!(out, "  modes:");
                for m in &detail.mode_params {
                    let _ = writeln!(out, "    - {}{}", m.name, format_mode_params(m));
                }
            }
        }
    }

    pub(crate) fn render_state(&self, result: &StateGetResult) {
        let mut out = io::stdout().lock();
        if let Some(profile) = &result.active_profile {
            let _ = writeln!(out, "Active profile: {profile}");
        }
        if result.devices.is_empty() {
            let _ = writeln!(out, "No devices.");
            return;
        }
        let id_w = result
            .devices
            .iter()
            .map(|d| d.id.to_string().len())
            .max()
            .unwrap_or(2)
            .max(2);
        let status_w = result
            .devices
            .iter()
            .map(|d| d.status.as_str().len())
            .max()
            .unwrap_or(6)
            .max(6);
        let _ = writeln!(
            out,
            "{:<id_w$}  {:<status_w$}  {:>5}  SOURCE",
            "ID", "STATUS", "BRI"
        );
        for d in &result.devices {
            let status = self.status_badge(d.status);
            let pad = " ".repeat(status_w.saturating_sub(d.status.as_str().len()));
            let _ = writeln!(
                out,
                "{:<id_w$}  {status}{pad}  {:>5.2}  {}",
                d.id.to_string(),
                d.brightness,
                format_source(d.source.as_ref())
            );
        }
    }

    pub(crate) fn render_status(&self, s: &StatusResult) {
        let mut out = io::stdout().lock();
        let _ = writeln!(
            out,
            "Orlum daemon {} (protocol {}, pid {}, mode {})",
            s.daemon_version, s.protocol, s.pid, s.mode
        );
        if let Some(inst) = &s.instance {
            let _ = writeln!(out, "  instance:   {inst}");
        }
        let _ = writeln!(
            out,
            "  started:    {} (uptime {}s)",
            s.started_at, s.uptime_s
        );
        let _ = writeln!(out, "  scan:       {}", s.scan);
        let _ = writeln!(out, "  data_dir:   {}", s.data_dir);
        let _ = writeln!(out, "  log_dir:    {}", s.log_dir);
        let by_status: Vec<String> = s
            .devices
            .by_status
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect();
        if by_status.is_empty() {
            let _ = writeln!(out, "  devices:    {}", s.devices.total);
        } else {
            let _ = writeln!(
                out,
                "  devices:    {} ({})",
                s.devices.total,
                by_status.join(", ")
            );
        }
        if !s.clients.is_empty() {
            let _ = writeln!(out, "  clients:");
            for c in &s.clients {
                let _ = writeln!(
                    out,
                    "    - {}:{} (since {})",
                    c.kind, c.name, c.connected_at
                );
            }
        }
        if !s.last_changes.is_empty() {
            let _ = writeln!(out, "  last changes:");
            for lc in &s.last_changes {
                let _ = writeln!(
                    out,
                    "    - {}  {}  by {}  at {}",
                    lc.device_id, lc.method, lc.client, lc.at
                );
            }
        }
        if !s.warnings.is_empty() {
            let _ = writeln!(out, "  warnings:");
            for w in &s.warnings {
                let _ = writeln!(out, "    - [{}] {}", w.code, w.message);
                if let Some(hint) = &w.hint {
                    let _ = writeln!(out, "      hint: {hint}");
                }
            }
        }
    }

    pub(crate) fn render_mutation(&self, result: &MutationResult) {
        let mut out = io::stdout().lock();
        if result.devices.is_empty() {
            let _ = writeln!(out, "No devices affected.");
            return;
        }
        let id_w = result
            .devices
            .iter()
            .map(|d| d.id.to_string().len())
            .max()
            .unwrap_or(2)
            .max(2);
        for d in &result.devices {
            let badge = self.outcome_badge(d.outcome);
            let mut line = format!("{:<id_w$}  {badge}", d.id.to_string());
            if let Some(code) = &d.code {
                line.push_str(&format!("  ({code})"));
            }
            if let Some(msg) = &d.message {
                line.push_str(&format!("  {msg}"));
            }
            let _ = writeln!(out, "{line}");
        }
    }

    pub(crate) fn render_effects_list(&self, result: &EffectsListResult) {
        let mut out = io::stdout().lock();
        if result.effects.is_empty() {
            let _ = writeln!(out, "No effects available.");
            return;
        }
        for (idx, e) in result.effects.iter().enumerate() {
            if idx > 0 {
                let _ = writeln!(out);
            }
            let kind = if e.animated { "animated" } else { "static" };
            let _ = writeln!(out, "{} ({kind})", self.stdout_style("1", &e.id));
            if !e.description.is_empty() {
                let _ = writeln!(out, "  {}", e.description);
            }
            for p in &e.params {
                let _ = writeln!(
                    out,
                    "  --param {}=<{}>  default {}",
                    p.key,
                    format_param_kind(&p.kind),
                    format_param_value(&p.default)
                );
            }
        }
    }

    pub(crate) fn render_profiles_list(&self, result: &ProfilesListResult) {
        let mut out = io::stdout().lock();
        if result.profiles.is_empty() {
            let _ = writeln!(out, "No profiles saved.");
            return;
        }
        let name_w = result
            .profiles
            .iter()
            .map(|p| p.name.len())
            .max()
            .unwrap_or(0)
            .max(4);
        let _ = writeln!(out, "{:<name_w$}  DEVICES  VALID  MODIFIED", "NAME");
        for p in &result.profiles {
            let count = p
                .device_count
                .map_or_else(|| "-".to_owned(), |c| c.to_string());
            let valid = match p.valid {
                Some(true) => "yes",
                Some(false) => "no",
                None => "-",
            };
            let _ = writeln!(
                out,
                "{:<name_w$}  {count:>7}  {valid:<5}  {}",
                p.name, p.modified
            );
            if let Some(err) = &p.error {
                let _ = writeln!(out, "  error: {err}");
            }
        }
    }

    pub(crate) fn render_profile_saved(&self, result: &ProfilesSaveResult) {
        let mut out = io::stdout().lock();
        let verb = if result.overwritten {
            "overwritten"
        } else {
            "saved"
        };
        let _ = writeln!(out, "Profile '{}' {verb}.", result.name);
    }

    pub(crate) fn render_profile_deleted(&self, name: &str) {
        let mut out = io::stdout().lock();
        let _ = writeln!(out, "Profile '{name}' deleted.");
    }
}

#[derive(Serialize)]
struct SuccessEnvelope<'a, T> {
    schema: &'static str,
    ok: bool,
    data: &'a T,
    #[serde(skip_serializing_if = "no_warnings")]
    warnings: &'a [Warning],
}

#[derive(Serialize)]
struct ErrorEnvelope<'a> {
    schema: &'static str,
    ok: bool,
    error: ErrorBody<'a>,
}

#[derive(Serialize)]
struct ErrorBody<'a> {
    code: orlum_core::ErrorCode,
    message: &'a str,
    hint: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reason: Option<&'a str>,
}

#[derive(Serialize)]
struct WatchEnvelope {
    schema: &'static str,
    event: &'static str,
    data: serde_json::Value,
}

fn no_warnings(warnings: &[Warning]) -> bool {
    warnings.is_empty()
}

fn format_source(source: Option<&Source>) -> String {
    match source {
        None => "unmanaged".to_owned(),
        Some(Source::Off) => "off".to_owned(),
        Some(Source::Static { colors }) => match colors.first() {
            None => "static (no colors)".to_owned(),
            Some(first) if colors.iter().all(|c| c == first) => format!("static {first}"),
            Some(first) => format!("static ({} LEDs, first {first})", colors.len()),
        },
        Some(Source::HardwareMode { mode_name, .. }) => format!("hardware mode {mode_name}"),
        Some(Source::Effect { effect_id, params }) => {
            let kv: Vec<String> = params
                .iter()
                .map(|(k, v)| format!("{k}={}", format_param_value(v)))
                .collect();
            if kv.is_empty() {
                format!("effect {effect_id}")
            } else {
                format!("effect {effect_id} ({})", kv.join(", "))
            }
        }
        Some(Source::External) => "external".to_owned(),
    }
}

fn format_mode_params(m: &orlum_core::ModeInfo) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some(r) = &m.params.speed {
        parts.push(format!("speed {}..={}", r.start(), r.end()));
    }
    if let Some(r) = &m.params.brightness {
        parts.push(format!("brightness {}..={}", r.start(), r.end()));
    }
    if *m.params.colors.start() > 0 || *m.params.colors.end() > 0 {
        parts.push(format!(
            "colors {}..={}",
            m.params.colors.start(),
            m.params.colors.end()
        ));
    }
    if !m.params.directions.is_empty() {
        let dirs: Vec<&str> = m.params.directions.iter().map(|d| d.as_str()).collect();
        parts.push(format!("direction [{}]", dirs.join("|")));
    }
    if parts.is_empty() {
        String::new()
    } else {
        format!(" ({})", parts.join(", "))
    }
}

fn format_param_kind(kind: &ParamKind) -> String {
    match kind {
        ParamKind::Color => "color".to_owned(),
        ParamKind::ColorList { min_len, max_len } => {
            format!("color_list {min_len}..={max_len}")
        }
        ParamKind::Number {
            min,
            max,
            step,
            unit,
        } => {
            let unit = unit.as_deref().unwrap_or("");
            format!("number {min}..={max}{unit} step {step}")
        }
        ParamKind::Enum { options } => options.join("|"),
        ParamKind::Bool => "bool".to_owned(),
    }
}

fn format_param_value(val: &ParamValue) -> String {
    match val {
        ParamValue::Bool(b) => b.to_string(),
        ParamValue::Number(n) => n.to_string(),
        ParamValue::Color(c) => c.to_string(),
        ParamValue::ColorList(list) => list
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(","),
        ParamValue::Enum(s) => s.clone(),
        other => format!("{other:?}"),
    }
}
