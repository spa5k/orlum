// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Implementation of every `orlum` subcommand.

use std::collections::BTreeMap;
use std::ops::Deref;
use std::time::Duration;

use orlum_client::{Client, ConnectOptions};
use orlum_core::{Direction, Error, ModeSettings, Result, Selector, parse_color, parse_selectors};
use orlum_engine::Engine;
use orlum_proto::types::{
    ClientKind, ConflictEntry, ConflictsResult, DeviceDetail, DevicesListParams, EVENT_NAMES,
    MutationResult, OffParams, Outcome, ProfilesDeleteResult, ProfilesLoadParams,
    ProfilesSaveParams, SetColorParams, SetEffectParams, SetModeParams, StateGetParams, Warning,
    capabilities,
};
use serde::Serialize;
use serde_json::Value;

use crate::cli::{Cli, Command, DaemonCommand, EffectCommand, FixCommand, ProfileCommand};
use crate::output::Output;
use crate::standalone::{self, StandaloneEngine, StandaloneOptions};

/// Dynamic Lighting fix strategy (mvp-03 design D14), decided by the registry spike.
///
/// The registry values are not verified yet, so the command changes nothing, prints the manual
/// steps and exits `unsupported` (8). A later change adds a `Registry` variant here.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FixMode {
    /// Nothing is written: print the exact manual Settings steps and exit 8.
    ManualOnly,
}

const FIX_MODE: FixMode = FixMode::ManualOnly;

/// Exact manual steps to turn off Windows Dynamic Lighting for the current user.
const DYNAMIC_LIGHTING_MANUAL_STEPS: &str =
    "Settings > Personalization > Dynamic Lighting > turn off 'Use Dynamic Lighting on my devices'";

/// Which per-device outcomes make a mutation succeed for the CLI exit code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExitRule {
    /// `state.*`: exit 0 only if some device is `applied` or `deferred`.
    AnyAppliedOrDeferred,
    /// `profiles.load`: exit 0 unless some device `failed` (`absent`/`skipped` alone is still 0).
    NoFailures,
}

/// JSON payload of `orlum info`.
#[derive(Debug, Serialize)]
struct InfoResult {
    devices: Vec<DeviceDetail>,
}

/// An open session: a daemon pipe client, or an in-process standalone engine.
enum Connection {
    Daemon(Client),
    Standalone(StandaloneEngine),
}

impl Connection {
    fn client(&self) -> &Client {
        match self {
            Self::Daemon(client) => client,
            Self::Standalone(s) => &s.client,
        }
    }

    /// The in-process engine (standalone only).
    fn engine(&self) -> Option<&Engine> {
        match self {
            Self::Daemon(_) => None,
            Self::Standalone(s) => Some(&s.engine),
        }
    }
}

/// Global flags that decide how a command talks to Orlum.
#[derive(Debug, Clone)]
struct Globals {
    standalone: bool,
    virtual_devices: bool,
    timeout: u64,
    instance: Option<String>,
}

/// A [`Connection`] that closes itself on drop, so every early return still shuts a standalone
/// engine down (closing its devices and releasing hardware ownership).
struct Session(Option<Connection>);

impl Session {
    async fn open(globals: &Globals) -> Result<Self> {
        let connection = if globals.standalone {
            Connection::Standalone(
                standalone::start(StandaloneOptions::cli(
                    globals.instance.clone(),
                    globals.virtual_devices,
                ))
                .await?,
            )
        } else {
            Connection::Daemon(connect_daemon(globals).await?)
        };
        Ok(Self(Some(connection)))
    }
}

impl Deref for Session {
    type Target = Connection;

    fn deref(&self) -> &Connection {
        self.0.as_ref().expect("a session is open until dropped")
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if let Some(Connection::Standalone(standalone)) = self.0.take() {
            standalone.shutdown();
        }
    }
}

/// Run one parsed command. `Ok(())` maps to exit 0; an error's `exit_code()` is the exit code.
pub(crate) async fn run(cli: Cli, out: &Output) -> Result<()> {
    let globals = Globals {
        standalone: cli.standalone,
        virtual_devices: cli.virtual_devices,
        timeout: cli.timeout,
        instance: cli.instance,
    };
    match cli.command {
        Command::Devices { selector } => {
            if let Some(sel) = &selector {
                parse_selectors(sel)?;
            }
            let conn = Session::open(&globals).await?;
            devices(conn.client(), selector, out).await
        }
        Command::Info { selector } => {
            let parsed = parse_selectors(&selector)?;
            let conn = Session::open(&globals).await?;
            info(conn.client(), selector, &parsed, out).await
        }
        Command::State { selector } => {
            if let Some(sel) = &selector {
                parse_selectors(sel)?;
            }
            let conn = Session::open(&globals).await?;
            let state = conn.client().state_get(StateGetParams { selector }).await?;
            out.emit(&state, &[], || out.render_state(&state));
            Ok(())
        }
        Command::Daemon(args) => match args.command {
            DaemonCommand::Status => {
                if globals.standalone {
                    return Err(
                        Error::usage("`daemon status` cannot be used with --standalone")
                            .with_hint("Drop `--standalone` to query the running daemon."),
                    );
                }
                let conn = Session::open(&globals).await?;
                let status = conn.client().status().await?;
                out.emit(&status, &[], || out.render_status(&status));
                Ok(())
            }
        },
        Command::Color {
            selector,
            color,
            brightness,
            no_wait,
        } => {
            parse_selectors(&selector)?;
            parse_color(&color)?;
            check_brightness(brightness)?;
            let conn = Session::open(&globals).await?;
            let result = conn
                .client()
                .set_color(SetColorParams {
                    selector,
                    color,
                    brightness,
                    wait: Some(!no_wait),
                })
                .await?;
            mutation_exit(&result, ExitRule::AnyAppliedOrDeferred, conn.engine(), out)
        }
        Command::Mode {
            selector,
            mode,
            speed,
            mode_brightness,
            colors,
            direction,
            brightness,
            no_wait,
        } => {
            parse_selectors(&selector)?;
            check_brightness(brightness)?;
            let settings = ModeSettings {
                speed,
                brightness: mode_brightness,
                colors: colors
                    .iter()
                    .map(|c| parse_color(c))
                    .collect::<Result<Vec<_>>>()?,
                direction: direction
                    .as_deref()
                    .map(str::parse::<Direction>)
                    .transpose()?,
            };
            let params = (settings != ModeSettings::default()).then_some(settings);
            let conn = Session::open(&globals).await?;
            let result = conn
                .client()
                .set_mode(SetModeParams {
                    selector,
                    mode_name: mode,
                    params,
                    brightness,
                    wait: Some(!no_wait),
                })
                .await?;
            mutation_exit(&result, ExitRule::AnyAppliedOrDeferred, conn.engine(), out)
        }
        Command::Off { selector, no_wait } => {
            parse_selectors(&selector)?;
            let conn = Session::open(&globals).await?;
            let result = conn
                .client()
                .off(OffParams {
                    selector,
                    wait: Some(!no_wait),
                })
                .await?;
            mutation_exit(&result, ExitRule::AnyAppliedOrDeferred, conn.engine(), out)
        }
        Command::Watch { events } => {
            if globals.standalone {
                return Err(Error::usage(
                    "`watch` needs the daemon and cannot be used with --standalone",
                )
                .with_hint("Drop `--standalone` to stream events from the running daemon."));
            }
            let events = event_names(events)?;
            let client = connect_daemon(&globals).await?;
            watch(&client, events, out).await
        }
        Command::Effect(args) => match args.command {
            EffectCommand::List => {
                let conn = Session::open(&globals).await?;
                let list = conn.client().effects_list().await?;
                out.emit(&list, &[], || out.render_effects_list(&list));
                Ok(())
            }
            EffectCommand::Apply {
                effect,
                selector,
                params,
                brightness,
                no_wait,
            } => {
                if globals.standalone {
                    return Err(Error::usage("`effect apply` cannot be used with --standalone").with_hint(
                        "Use `orlum --standalone effect run <effect> <selector>` to run an effect in-process, or drop `--standalone` to apply it through the daemon.",
                    ));
                }
                parse_selectors(&selector)?;
                check_brightness(brightness)?;
                let params = effect_params(&params)?;
                let conn = Session::open(&globals).await?;
                let result = conn
                    .client()
                    .set_effect(SetEffectParams {
                        selector,
                        effect_id: effect,
                        params,
                        brightness,
                        wait: Some(!no_wait),
                    })
                    .await?;
                mutation_exit(&result, ExitRule::AnyAppliedOrDeferred, None, out)
            }
            EffectCommand::Run {
                effect,
                selector,
                params,
                brightness,
            } => {
                if !globals.standalone {
                    return Err(Error::usage("`effect run` requires --standalone").with_hint(
                        "Re-run as `orlum --standalone effect run <effect> <selector>`, or use `orlum effect apply <effect> <selector>` through the daemon.",
                    ));
                }
                parse_selectors(&selector)?;
                check_brightness(brightness)?;
                let params = effect_params(&params)?;
                let standalone = standalone::start(StandaloneOptions::cli(
                    globals.instance.clone(),
                    globals.virtual_devices,
                ))
                .await?;
                let result =
                    effect_run(&standalone, effect, selector, params, brightness, out).await;
                standalone.shutdown();
                result
            }
        },
        Command::Profile(args) => match args.command {
            ProfileCommand::List => {
                let conn = Session::open(&globals).await?;
                let list = conn.client().profiles_list().await?;
                out.emit(&list, &[], || out.render_profiles_list(&list));
                Ok(())
            }
            ProfileCommand::Load { name, no_wait } => {
                let conn = Session::open(&globals).await?;
                let result = conn
                    .client()
                    .profiles_load(ProfilesLoadParams {
                        name,
                        wait: Some(!no_wait),
                    })
                    .await?;
                mutation_exit(&result, ExitRule::NoFailures, conn.engine(), out)
            }
            ProfileCommand::Save {
                name,
                force,
                selector,
            } => {
                if globals.standalone {
                    return Err(
                        Error::usage("`profile save` cannot be used with --standalone").with_hint(
                            "Drop `--standalone` to save profiles through the running daemon.",
                        ),
                    );
                }
                if let Some(sel) = &selector {
                    parse_selectors(sel)?;
                }
                let conn = Session::open(&globals).await?;
                let saved = conn
                    .client()
                    .profiles_save(ProfilesSaveParams {
                        name,
                        overwrite: force,
                        selector,
                        ..ProfilesSaveParams::default()
                    })
                    .await?;
                out.emit(&saved, &[], || out.render_profile_saved(&saved));
                Ok(())
            }
            ProfileCommand::Delete { name } => {
                let conn = Session::open(&globals).await?;
                conn.client().profiles_delete(&name).await?;
                let result = ProfilesDeleteResult {};
                out.emit(&result, &[], || out.render_profile_deleted(&name));
                Ok(())
            }
        },
        Command::Scene(args) => {
            crate::scene::check(&args, globals.standalone)?;
            let conn = Session::open(&globals).await?;
            crate::scene::run(args, conn.client(), conn.engine(), out).await
        }
        Command::Mcp => mcp(&globals).await,
        Command::Zone(args) => {
            crate::zone::check(&args)?;
            let conn = Session::open(&globals).await?;
            crate::zone::run(args, conn.client(), out).await
        }
        Command::Prop(args) => {
            crate::prop::check(&args)?;
            let conn = Session::open(&globals).await?;
            crate::prop::run(args, conn.client(), conn.engine(), out).await
        }
        Command::Driver(args) => {
            crate::driver::check(&args)?;
            let conn = open_patient_session(&globals).await?;
            crate::driver::run(args, conn.client(), out).await
        }
        Command::Pack(args) => match crate::pack::prepare(args, globals.standalone, *out)? {
            crate::pack::Step::Done => Ok(()),
            crate::pack::Step::Daemon(command) => {
                let conn = open_patient_session(&globals).await?;
                crate::pack::run(command, conn.client(), out).await
            }
        },
        Command::Hue(args) => {
            crate::hue::check(&args)?;
            let conn = open_patient_session(&globals).await?;
            crate::hue::run(args, conn.client(), out).await
        }
        Command::Fix(args) => match args.command {
            FixCommand::DynamicLighting { yes } => fix_dynamic_lighting(yes),
        },
        Command::Skill(args) => crate::skill::run(args, *out),
        Command::Support(args) => crate::support::run(args, out).await,
        Command::Dev(args) => crate::dev::run(args, out),
        Command::Bridge(args) => {
            let g = crate::bridge::Globals {
                standalone: globals.standalone,
                instance: globals.instance.clone(),
                timeout: Duration::from_millis(globals.timeout),
            };
            crate::bridge::run(args, g, out).await
        }
    }
}

/// Connect to the daemon pipe as `cli:orlum-cli` and run `daemon.hello`.
async fn connect_daemon(globals: &Globals) -> Result<Client> {
    Client::connect(ConnectOptions {
        instance: globals.instance.clone(),
        client_name: "orlum-cli".to_owned(),
        client_kind: ClientKind::Cli,
        request_timeout: Duration::from_millis(globals.timeout),
        ..ConnectOptions::default()
    })
    .await
    .map_err(daemon_unavailable_hint)
}

/// Requests that take longer than most: a Hue discovery alone can take 10 s, and a pairing
/// adds one attempt and a rescan; switching a driver waits for devices to close and open.
/// They wait at least this long, even with a lower `--timeout` (a higher one is kept).
const PATIENT_MIN_TIMEOUT_MS: u64 = 20_000;

/// A session for a command that may take its time (see [`PATIENT_MIN_TIMEOUT_MS`]).
async fn open_patient_session(globals: &Globals) -> Result<Session> {
    let mut globals = globals.clone();
    globals.timeout = globals.timeout.max(PATIENT_MIN_TIMEOUT_MS);
    Session::open(&globals).await
}

/// A daemon that cannot be reached: keep the client's message and hint, and make sure the
/// hint also names `--standalone` (the one way to run without a daemon).
fn daemon_unavailable_hint(err: Error) -> Error {
    use orlum_core::ErrorCode;

    if err.code() != ErrorCode::DaemonUnavailable {
        return err;
    }
    let reason = err.reason().map(str::to_owned);
    let hint = match err.hint() {
        Some(hint) if hint.contains("--standalone") => hint.to_owned(),
        Some(hint) => format!("{hint}, or add `--standalone` to run without the daemon"),
        None => "add `--standalone` to run without the daemon".to_owned(),
    };
    let err = Error::new(ErrorCode::DaemonUnavailable, err.to_string()).with_hint(hint);
    match reason {
        Some(reason) => err.with_reason(reason),
        None => err,
    }
}

/// `devices [<selector>]`: wait for the scan, list devices, then add conflict warnings.
async fn devices(client: &Client, selector: Option<String>, out: &Output) -> Result<()> {
    let list = client
        .devices_list(DevicesListParams {
            selector,
            wait_scan: Some(true),
        })
        .await?;

    // Warnings never change the exit code, and need a daemon that advertises the capability.
    let mut warnings = Vec::new();
    if client.has_capability(capabilities::DIAGNOSTICS_CONFLICTS) {
        match client.conflicts().await {
            Ok(report) => conflict_warnings(&report, &mut warnings),
            Err(err) => warnings.push(Warning {
                code: "conflict_check_failed".to_owned(),
                message: format!("could not check for conflicting lighting software: {err}"),
                hint: err.hint().map(str::to_owned),
            }),
        }
    }

    out.emit(&list, &warnings, || out.render_devices(&list));
    Ok(())
}

fn conflict_warnings(report: &ConflictsResult, warnings: &mut Vec<Warning>) {
    let software = report.software.as_deref().unwrap_or(&[]);
    for sw in software {
        warnings.push(Warning {
            code: "vendor_software_running".to_owned(),
            message: format!("{} is running and may control the same devices", sw.name),
            hint: sw.hint.clone(),
        });
    }

    if let Some(dl) = report.dynamic_lighting.as_ref() {
        if dl.state == "enabled" {
            warnings.push(dynamic_lighting_warning());
        }
        return;
    }

    // An older daemon that only fills the base conflict list.
    let base: &[ConflictEntry] = &report.conflicts;
    for c in base {
        match c.kind.as_str() {
            "vendor_software" if software.is_empty() => warnings.push(Warning {
                code: "vendor_software_running".to_owned(),
                message: format!("{} is running and may control the same devices", c.name),
                hint: Some(c.detail.clone()),
            }),
            "dynamic_lighting" => warnings.push(dynamic_lighting_warning()),
            _ => {}
        }
    }
}

/// `fix dynamic-lighting` cannot change the setting in this build, so the hint names the
/// setting itself.
fn dynamic_lighting_warning() -> Warning {
    Warning {
        code: "dynamic_lighting_enabled".to_owned(),
        message: "Windows Dynamic Lighting is enabled and may control the same devices".to_owned(),
        hint: Some(format!("{DYNAMIC_LIGHTING_MANUAL_STEPS}.")),
    }
}

/// `info <selector-or-id>`: full details of every matched device.
async fn info(client: &Client, selector: String, parsed: &[Selector], out: &Output) -> Result<()> {
    let devices = match parsed {
        [Selector::Device(id)] => vec![client.devices_get(id).await?.device],
        _ => {
            let list = client
                .devices_list(DevicesListParams {
                    selector: Some(selector),
                    wait_scan: Some(true),
                })
                .await?;
            let mut details = Vec::with_capacity(list.devices.len());
            for summary in &list.devices {
                details.push(client.devices_get(&summary.id).await?.device);
            }
            details
        }
    };
    let result = InfoResult { devices };
    out.emit(&result, &[], || out.render_info(&result.devices));
    Ok(())
}

/// Resolve when the user presses Ctrl+C (or Ctrl+Break on Windows).
#[cfg(windows)]
async fn interrupt() -> std::io::Result<()> {
    let mut ctrl_break = tokio::signal::windows::ctrl_break()?;
    tokio::select! {
        result = tokio::signal::ctrl_c() => result,
        _ = ctrl_break.recv() => Ok(()),
    }
}

#[cfg(not(windows))]
async fn interrupt() -> std::io::Result<()> {
    tokio::signal::ctrl_c().await
}

fn interrupt_error(e: std::io::Error) -> Error {
    Error::internal(format!("cannot listen for Ctrl+C: {e}"))
}

/// `watch`: print every notification as one flushed NDJSON line until Ctrl+C (exit 0) or until
/// the connection is lost (`daemon_unavailable`, exit 4).
async fn watch(client: &Client, events: Option<Vec<String>>, out: &Output) -> Result<()> {
    let mut stream = client.subscribe(events).await?;
    loop {
        tokio::select! {
            signal = interrupt() => {
                return signal.map_err(interrupt_error);
            }
            next = stream.next() => match next {
                Ok(notification) => {
                    if let Err(e) = out.watch_event(&notification) {
                        return Err(Error::internal(format!("cannot write event output: {e}")));
                    }
                }
                Err(err) => return Err(err),
            },
        }
    }
}

/// `effect run` (standalone): apply the effect, report it, then render until Ctrl+C.
async fn effect_run(
    standalone: &StandaloneEngine,
    effect: String,
    selector: String,
    params: Option<BTreeMap<String, Value>>,
    brightness: Option<f32>,
    out: &Output,
) -> Result<()> {
    let result = standalone
        .client
        .set_effect(SetEffectParams {
            selector,
            effect_id: effect,
            params,
            brightness,
            wait: Some(true),
        })
        .await?;
    mutation_exit(
        &result,
        ExitRule::AnyAppliedOrDeferred,
        Some(&standalone.engine),
        out,
    )?;

    // Block here; the caller then shuts the engine down and exits 0.
    interrupt().await.map_err(interrupt_error)
}

/// Print a mutation result and apply the contract exit rule.
pub(crate) fn mutation_exit(
    result: &MutationResult,
    rule: ExitRule,
    standalone_engine: Option<&Engine>,
    out: &Output,
) -> Result<()> {
    let exit_error = match rule {
        ExitRule::AnyAppliedOrDeferred => result.exit_error(),
        ExitRule::NoFailures => first_failure(result),
    };
    if let Some(err) = exit_error {
        if !out.json {
            out.render_mutation(result);
        }
        return Err(name_device(err, result));
    }

    let mut warnings = Vec::new();
    for d in &result.devices {
        match d.outcome {
            Outcome::Skipped => warnings.push(Warning {
                code: "device_skipped".to_owned(),
                message: format!(
                    "device '{}' was skipped ({}): {}",
                    d.id,
                    d.code.map_or("skipped", orlum_core::ErrorCode::as_str),
                    d.message
                        .as_deref()
                        .unwrap_or("unsupported under this selector")
                ),
                hint: None,
            }),
            Outcome::Applied | Outcome::Deferred => {
                // Standalone keepalive devices revert once this process exits.
                if let Some(engine) = standalone_engine
                    && let Some((info, _)) = engine.device(&d.id)
                    && let Some(interval) = info.keepalive_interval
                {
                    warnings.push(Warning {
                        code: "keepalive_required".to_owned(),
                        message: format!(
                            "device '{}' needs keepalive writes every {} ms and may revert when this command exits",
                            d.id,
                            interval.as_millis()
                        ),
                        hint: Some(
                            "Run the Orlum daemon (`orlumd install` from an elevated prompt, or `orlumd run`) to keep it lit."
                                .to_owned(),
                        ),
                    });
                }
            }
            Outcome::Absent | Outcome::Failed => {}
        }
    }

    out.emit(result, &warnings, || out.render_mutation(result));
    Ok(())
}

/// `profiles.load`: only a `failed` device fails the command.
fn first_failure(result: &MutationResult) -> Option<Error> {
    let first = result
        .devices
        .iter()
        .find(|d| d.outcome == Outcome::Failed)?;
    let message = first
        .message
        .clone()
        .unwrap_or_else(|| format!("loading the profile failed for device '{}'", first.id));
    Some(Error::new(
        first.code.unwrap_or(orlum_core::ErrorCode::Internal),
        message,
    ))
}

/// Name the first failed or skipped device in the error when the engine's message does not.
fn name_device(err: Error, result: &MutationResult) -> Error {
    let id = result
        .devices
        .iter()
        .find(|d| matches!(d.outcome, Outcome::Failed | Outcome::Skipped))
        .map(|d| d.id.to_string());
    let Some(id) = id else {
        return err;
    };
    let message = err.to_string();
    if message.contains(&id) {
        return err;
    }
    let named = Error::new(err.code(), format!("device '{id}': {message}"));
    match err.hint() {
        Some(hint) => named.with_hint(hint),
        None => named,
    }
}

/// Validate a brightness locally (0.0-1.0), before any daemon connection.
fn check_brightness(brightness: Option<f32>) -> Result<()> {
    if let Some(b) = brightness
        && (!b.is_finite() || !(0.0..=1.0).contains(&b))
    {
        return Err(Error::invalid_params(format!(
            "brightness must be between 0.0 and 1.0, got {b}"
        ))
        .with_hint("Pass a brightness between 0.0 and 1.0, for example `--brightness 0.5`."));
    }
    Ok(())
}

/// Parse repeated `--param key=value` into a JSON map. A value is sent as a JSON number or
/// bool when it parses as one, and as a string otherwise; the engine coerces by parameter type.
fn effect_params(raw: &[String]) -> Result<Option<BTreeMap<String, Value>>> {
    if raw.is_empty() {
        return Ok(None);
    }
    let mut map = BTreeMap::new();
    for entry in raw {
        let Some((key, value)) = entry.split_once('=') else {
            return Err(
                Error::usage(format!("invalid --param '{entry}': expected KEY=VALUE")).with_hint(
                    "Pass effect parameters as `--param key=value`, for example `--param period_s=3`.",
                ),
            );
        };
        let key = key.trim();
        if key.is_empty() {
            return Err(Error::usage(format!(
                "invalid --param '{entry}': the parameter name is empty"
            ))
            .with_hint("Pass effect parameters as `--param key=value`."));
        }
        map.insert(key.to_owned(), param_value(value));
    }
    Ok(Some(map))
}

fn param_value(raw: &str) -> Value {
    let trimmed = raw.trim();
    match trimmed {
        "true" => Value::Bool(true),
        "false" => Value::Bool(false),
        _ => match serde_json::from_str::<Value>(trimmed) {
            Ok(value @ Value::Number(_)) => value,
            _ => Value::String(raw.to_owned()),
        },
    }
}

/// Validate `--events a,b`: every name must be a known notification.
fn event_names(events: Option<Vec<String>>) -> Result<Option<Vec<String>>> {
    let Some(list) = events else {
        return Ok(None);
    };
    let mut names: Vec<String> = list
        .into_iter()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .collect();
    names.sort();
    names.dedup();
    if names.is_empty() {
        return Err(Error::usage("--events needs at least one event name")
            .with_hint(format!("Valid events: {}.", EVENT_NAMES.join(", "))));
    }
    if let Some(bad) = names.iter().find(|n| !EVENT_NAMES.contains(&n.as_str())) {
        return Err(Error::usage(format!("unknown event '{bad}'"))
            .with_hint(format!("Valid events: {}.", EVENT_NAMES.join(", "))));
    }
    Ok(Some(names))
}

/// `fix dynamic-lighting`: runs in the user's own context, needs no daemon, never prompts.
fn fix_dynamic_lighting(yes: bool) -> Result<()> {
    if !yes {
        return Err(
            Error::usage("refusing to change Windows Dynamic Lighting without --yes").with_hint(
                "re-run with --yes to turn off Windows Dynamic Lighting for your account",
            ),
        );
    }
    match FIX_MODE {
        FixMode::ManualOnly => Err(Error::unsupported(
            "Windows Dynamic Lighting cannot be turned off automatically in this build",
        )
        .with_hint(DYNAMIC_LIGHTING_MANUAL_STEPS)),
    }
}

/// `orlum mcp [--standalone]`: serve MCP on stdio until stdin closes. Stdout carries only
/// MCP frames; logs go to stderr.
async fn mcp(globals: &Globals) -> Result<()> {
    use orlum_mcp::{McpBackend, McpOptions, serve_stdio};
    let version = env!("CARGO_PKG_VERSION").to_owned();
    if globals.standalone {
        // Ownership conflicts surface here as exit 7, before any MCP traffic.
        let engine = standalone::start(StandaloneOptions::cli(
            globals.instance.clone(),
            globals.virtual_devices,
        ))
        .await?;
        let result = serve_stdio(McpOptions {
            backend: McpBackend::Embedded(std::sync::Arc::clone(&engine.handler)),
            version,
        })
        .await;
        engine.shutdown();
        result
    } else {
        let instance = standalone::resolve_instance(globals.instance.clone())?;
        serve_stdio(McpOptions {
            backend: McpBackend::Daemon { instance },
            version,
        })
        .await
    }
}
