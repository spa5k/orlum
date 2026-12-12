// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! `lightsmith scene ...` (openspec change add-scenes, design D6 and D8).
//!
//! A scene is a saved profile. `scene list|load|save|delete` send the same requests and print
//! the same `--json` output as `profile ...`; only the help and human output say "scene".

use std::collections::{BTreeMap, BTreeSet};

use clap::{Args, Subcommand, ValueEnum};
use lightsmith_client::Client;
use lightsmith_core::{Error, ErrorCode, Result, parse_selectors};
use lightsmith_engine::Engine;
use lightsmith_proto::types::{
    DevicesListParams, MutationResult, OffParams, ProfileSummary, ProfilesDeleteResult,
    ProfilesListResult, ProfilesLoadParams, ProfilesSaveParams, ProfilesSaveResult,
    ProfilesSetMetaParams, Request, SetColorParams, SetEffectParams, StateGetParams, Warning,
    capabilities, check_scene_display_name, check_scene_icon,
};
use serde::Serialize;
use serde_json::Value;

use crate::commands::{ExitRule, mutation_exit};
use crate::output::Output;

/// Temporary profile used by `scene starter` to put the lighting back afterwards.
const RESTORE_PROFILE: &str = "starter-restore-tmp";

#[derive(Debug, Args)]
pub struct SceneArgs {
    #[command(subcommand)]
    pub command: SceneCommand,
}

#[derive(Debug, Subcommand)]
pub enum SceneCommand {
    /// List saved scenes (a scene is a saved profile).
    List,

    /// Switch to a saved scene.
    Load {
        /// Scene name (the profile name, not the display name).
        name: String,
        /// Return without waiting for device writes to finish.
        #[arg(long = "no-wait")]
        no_wait: bool,
    },

    /// Save the current lighting as a scene (daemon only).
    Save {
        /// Scene name: 1-64 characters from a-z, 0-9, '-' and '_'.
        name: String,
        /// Overwrite an existing scene of the same name (its display name, icon and order are
        /// kept unless given again).
        #[arg(long)]
        force: bool,
        /// Save only devices matching this selector.
        #[arg(long, value_name = "SELECTOR")]
        selector: Option<String>,
        #[command(flatten)]
        meta: MetaFlags,
    },

    /// Change a scene's display name, icon or order.
    Edit {
        /// Scene name.
        name: String,
        #[command(flatten)]
        meta: MetaFlags,
        /// Remove a stored value (repeatable).
        #[arg(long, value_enum, value_name = "FIELD")]
        clear: Vec<MetaField>,
    },

    /// Delete a saved scene.
    Delete {
        /// Scene name.
        name: String,
    },

    /// Create the starter scenes "Lights off", "Work", "Evening" and "Gaming" for the
    /// connected devices, then put the lighting back as it was (daemon only).
    Starter {
        /// Replace starter scenes that already exist.
        #[arg(long)]
        force: bool,
    },
}

/// `--display-name`, `--icon` and `--order`.
#[derive(Debug, Args)]
pub struct MetaFlags {
    /// Human-readable scene name, 1-48 characters (e.g. "Movie night").
    #[arg(long, value_name = "TEXT")]
    pub display_name: Option<String>,
    /// Scene icon: scene, power, work, moon, sun, game, film, music, focus, party, sleep,
    /// heart.
    #[arg(long, value_name = "ID")]
    pub icon: Option<String>,
    /// Position in scene lists (lower first; scenes without an order come last).
    #[arg(long, value_name = "N", allow_hyphen_values = true)]
    pub order: Option<i32>,
}

impl MetaFlags {
    fn is_empty(&self) -> bool {
        self.display_name.is_none() && self.icon.is_none() && self.order.is_none()
    }

    fn check(&self) -> Result<()> {
        if let Some(name) = &self.display_name {
            check_scene_display_name(name)?;
        }
        if let Some(icon) = &self.icon {
            check_scene_icon(icon)?;
        }
        Ok(())
    }
}

/// A metadata field for `scene edit --clear`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum MetaField {
    DisplayName,
    Icon,
    Order,
}

/// JSON payload of `scene starter`.
#[derive(Debug, Serialize)]
struct StarterResult {
    created: Vec<String>,
    skipped: Vec<String>,
    /// Devices Lightsmith did not manage before; they keep the last starter scene applied.
    #[serde(skip)]
    not_restored: Vec<String>,
}

/// One starter scene (design D6).
struct Starter {
    name: &'static str,
    display_name: &'static str,
    icon: &'static str,
    order: i32,
}

const STARTERS: [Starter; 4] = [
    Starter {
        name: "lights-off",
        display_name: "Lights off",
        icon: "power",
        order: 10,
    },
    Starter {
        name: "work",
        display_name: "Work",
        icon: "work",
        order: 20,
    },
    Starter {
        name: "evening",
        display_name: "Evening",
        icon: "moon",
        order: 30,
    },
    Starter {
        name: "gaming",
        display_name: "Gaming",
        icon: "game",
        order: 40,
    },
];

/// Validate arguments before connecting. `standalone` is the global `--standalone` flag.
pub fn check(args: &SceneArgs, standalone: bool) -> Result<()> {
    match &args.command {
        SceneCommand::Save { selector, meta, .. } => {
            if standalone {
                return Err(
                    Error::usage("`scene save` cannot be used with --standalone").with_hint(
                        "Drop `--standalone` to save scenes through the running daemon.",
                    ),
                );
            }
            if let Some(sel) = selector {
                parse_selectors(sel)?;
            }
            meta.check()
        }
        SceneCommand::Edit { meta, clear, .. } => {
            meta.check()?;
            if meta.is_empty() && clear.is_empty() {
                return Err(Error::usage("nothing to change").with_hint(
                    "Give --display-name, --icon, --order or --clear <display-name|icon|order>.",
                ));
            }
            let both = |field: MetaField, set: bool| set && clear.contains(&field);
            if both(MetaField::DisplayName, meta.display_name.is_some())
                || both(MetaField::Icon, meta.icon.is_some())
                || both(MetaField::Order, meta.order.is_some())
            {
                return Err(Error::usage("a field cannot be set and cleared at once"));
            }
            Ok(())
        }
        SceneCommand::Starter { .. } if standalone => Err(Error::usage(
            "`scene starter` cannot be used with --standalone",
        )
        .with_hint("Drop `--standalone` to create starter scenes through the running daemon.")),
        _ => Ok(()),
    }
}

/// Run a `scene` subcommand against an open session. `engine` is the in-process engine in
/// `--standalone` mode.
pub async fn run(
    args: SceneArgs,
    client: &Client,
    engine: Option<&Engine>,
    out: &Output,
) -> Result<()> {
    match args.command {
        SceneCommand::List => {
            let list = client.profiles_list().await?;
            let active = if out.json {
                None
            } else {
                client
                    .state_get(StateGetParams { selector: None })
                    .await
                    .ok()
                    .and_then(|s| s.active_profile)
            };
            out.emit(&list, &[], || render_list(&list, active.as_deref()));
            Ok(())
        }
        SceneCommand::Load { name, no_wait } => {
            let result = client
                .profiles_load(ProfilesLoadParams {
                    name,
                    wait: Some(!no_wait),
                })
                .await?;
            mutation_exit(&result, ExitRule::NoFailures, engine, out)
        }
        SceneCommand::Save {
            name,
            force,
            selector,
            meta,
        } => {
            if !meta.is_empty() {
                require_scene_meta(client)?;
            }
            let saved = client
                .profiles_save(ProfilesSaveParams {
                    name,
                    overwrite: force,
                    selector,
                    display_name: meta.display_name,
                    icon: meta.icon,
                    order: meta.order,
                })
                .await?;
            out.emit(&saved, &[], || render_saved(&saved));
            Ok(())
        }
        SceneCommand::Edit { name, meta, clear } => {
            require_scene_meta(client)?;
            let field = |f: MetaField| clear.contains(&f);
            let summary: ProfileSummary = client
                .call(Request::ProfilesSetMeta(ProfilesSetMetaParams {
                    name,
                    display_name: patch_field(meta.display_name, field(MetaField::DisplayName)),
                    icon: patch_field(meta.icon, field(MetaField::Icon)),
                    order: patch_field(meta.order, field(MetaField::Order)),
                }))
                .await?;
            out.emit(&summary, &[], || render_edited(&summary));
            Ok(())
        }
        SceneCommand::Delete { name } => {
            client.profiles_delete(&name).await?;
            let result = ProfilesDeleteResult {};
            out.emit(&result, &[], || println!("Scene '{name}' deleted."));
            Ok(())
        }
        SceneCommand::Starter { force } => {
            require_scene_meta(client)?;
            let result = starter(client, force).await?;
            let warnings: Vec<Warning> = if result.not_restored.is_empty() {
                Vec::new()
            } else {
                vec![Warning {
                    code: "device_not_restored".to_owned(),
                    message: format!(
                        "Lightsmith was not controlling {} before, so it keeps the last starter scene",
                        result.not_restored.join(", ")
                    ),
                    hint: Some("Load a scene or set a color to change it.".to_owned()),
                }]
            };
            out.emit(&result, &warnings, || render_starter(&result));
            Ok(())
        }
    }
}

/// Three-state `profiles.set_meta` field: cleared (`null`), set, or absent.
fn patch_field<T>(set: Option<T>, clear: bool) -> Option<Option<T>> {
    if clear { Some(None) } else { set.map(Some) }
}

/// `unsupported` (exit 8) when the daemon predates scene metadata.
fn require_scene_meta(client: &Client) -> Result<()> {
    if client.has_capability(capabilities::SCENE_META) {
        Ok(())
    } else {
        Err(
            Error::unsupported("this Lightsmith daemon does not support scene metadata")
                .with_hint("Update Lightsmith, then try again."),
        )
    }
}

/// Create the starter scenes (design D6): remember the lighting, set and save each scene,
/// then put the lighting back.
async fn starter(client: &Client, force: bool) -> Result<StarterResult> {
    let devices = client
        .devices_list(DevicesListParams {
            selector: Some("all".to_owned()),
            wait_scan: Some(true),
        })
        .await?;
    if !devices.devices.iter().any(|d| !d.zones.is_empty()) {
        return Err(
            Error::not_found("no lighting devices are connected").with_hint(
                "Connect a lighting device (or run `lightsmith devices`), then try again.",
            ),
        );
    }

    let existing: BTreeSet<String> = client
        .profiles_list()
        .await?
        .profiles
        .into_iter()
        .map(|p| p.name)
        .collect();
    let todo: Vec<&Starter> = STARTERS
        .iter()
        .filter(|s| force || !existing.contains(s.name))
        .collect();
    let skipped: Vec<String> = STARTERS
        .iter()
        .filter(|s| !force && existing.contains(s.name))
        .map(|s| s.name.to_owned())
        .collect();
    if todo.is_empty() {
        return Ok(StarterResult {
            created: Vec::new(),
            skipped,
            not_restored: Vec::new(),
        });
    }

    // Snapshot the current lighting as a temporary profile so it can be put back exactly
    // (per-LED colours, effect params and hardware modes included).
    let before = client.state_get(StateGetParams { selector: None }).await?;
    client
        .profiles_save(ProfilesSaveParams {
            name: RESTORE_PROFILE.to_owned(),
            overwrite: true,
            ..ProfilesSaveParams::default()
        })
        .await?;

    let mut created = Vec::new();
    let mut outcome = Ok(());
    for s in todo {
        if let Err(e) = create_starter(client, s).await {
            outcome = Err(e);
            break;
        }
        created.push(s.name.to_owned());
    }

    let restored = restore(client, before.active_profile, &created).await;
    outcome?;
    restored?;
    // There is no way to hand a device back to "unmanaged", so say which ones changed.
    let not_restored = if created.is_empty() {
        Vec::new()
    } else {
        before
            .devices
            .iter()
            .filter(|d| d.source.is_none())
            .map(|d| d.id.to_string())
            .collect()
    };
    Ok(StarterResult {
        created,
        skipped,
        not_restored,
    })
}

/// Apply one starter scene to every device and save it.
async fn create_starter(client: &Client, s: &Starter) -> Result<()> {
    let all = "all".to_owned();
    let result: MutationResult = match s.name {
        "lights-off" => {
            client
                .off(OffParams {
                    selector: all,
                    wait: Some(true),
                })
                .await?
        }
        "work" => {
            client
                .set_color(SetColorParams {
                    selector: all,
                    color: "#fff1dc".to_owned(),
                    brightness: Some(0.7),
                    wait: Some(true),
                })
                .await?
        }
        "evening" => {
            let mut params = BTreeMap::new();
            params.insert("color".to_owned(), Value::from("#ffb05c"));
            client
                .set_effect(SetEffectParams {
                    selector: all,
                    effect_id: "breathing".to_owned(),
                    params: Some(params),
                    brightness: Some(0.35),
                    wait: Some(true),
                })
                .await?
        }
        _ => {
            client
                .set_effect(SetEffectParams {
                    selector: all,
                    effect_id: "rainbow-wave".to_owned(),
                    params: None,
                    brightness: Some(1.0),
                    wait: Some(true),
                })
                .await?
        }
    };
    if let Some(err) = result.exit_error() {
        return Err(err);
    }
    client
        .profiles_save(ProfilesSaveParams {
            name: s.name.to_owned(),
            overwrite: true,
            selector: None,
            display_name: Some(s.display_name.to_owned()),
            icon: Some(s.icon.to_owned()),
            order: Some(s.order),
        })
        .await?;
    Ok(())
}

/// Put back the lighting saved in [`RESTORE_PROFILE`], remove it, and re-mark the scene that
/// was active before (unless the starter replaced it).
async fn restore(client: &Client, active: Option<String>, created: &[String]) -> Result<()> {
    let loaded = client
        .profiles_load(ProfilesLoadParams {
            name: RESTORE_PROFILE.to_owned(),
            wait: Some(true),
        })
        .await;
    let deleted = client.profiles_delete(RESTORE_PROFILE).await;
    let result = loaded?;
    deleted?;
    if result
        .devices
        .iter()
        .any(|d| d.outcome == lightsmith_proto::types::Outcome::Failed)
    {
        return Err(Error::device_io(
            "the starter scenes were saved, but the earlier lighting could not be put back on every device",
        ));
    }
    if let Some(name) = active
        && !created.contains(&name)
    {
        // Same lighting again; this only restores the "current scene" marker.
        match client
            .profiles_load(ProfilesLoadParams {
                name,
                wait: Some(true),
            })
            .await
        {
            Ok(_) => {}
            Err(e) if e.code() == ErrorCode::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

/// `* Evening (evening)  lights on` — `*` marks the current scene.
fn render_list(list: &ProfilesListResult, active: Option<&str>) {
    if list.profiles.is_empty() {
        println!(
            "No scenes saved. Create one with `lightsmith scene save <name>`, or run `lightsmith scene starter`."
        );
        return;
    }
    for p in &list.profiles {
        let marker = if active == Some(p.name.as_str()) {
            "*"
        } else {
            " "
        };
        let title = match &p.display_name {
            Some(d) => format!("{d} ({})", p.name),
            None => p.name.clone(),
        };
        let lights = match &p.preview {
            Some(pv) if pv.lights_on => "lights on",
            Some(_) => "lights off",
            None => "invalid",
        };
        let icon = p
            .icon
            .as_deref()
            .map(|i| format!("  [{i}]"))
            .unwrap_or_default();
        println!("{marker} {title}  {lights}{icon}");
        if let Some(err) = &p.error {
            println!("    error: {err}");
        }
    }
    if active.is_none() {
        println!("Current: Custom (changed since the last scene was loaded)");
    }
}

fn render_saved(r: &ProfilesSaveResult) {
    let verb = if r.overwritten {
        "overwritten"
    } else {
        "saved"
    };
    println!("Scene '{}' {verb}.", r.name);
}

fn render_edited(s: &ProfileSummary) {
    let display = s.display_name.as_deref().unwrap_or("-");
    let icon = s.icon.as_deref().unwrap_or("-");
    let order = s
        .order
        .map(|o| o.to_string())
        .unwrap_or_else(|| "-".to_owned());
    println!(
        "Scene '{}' updated: display name {display}, icon {icon}, order {order}.",
        s.name
    );
}

fn render_starter(r: &StarterResult) {
    for name in &r.created {
        println!("Created scene '{name}'.");
    }
    for name in &r.skipped {
        println!("Skipped scene '{name}' (already exists; use --force to replace it).");
    }
    if r.created.is_empty() && r.skipped.is_empty() {
        println!("No scenes created.");
    }
}
