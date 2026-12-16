// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! `orlum profile ...`, also reachable as `orlum scene ...`, its name before openspec change
//! more-effects-and-profiles.

use clap::{Args, Subcommand, ValueEnum};
use orlum_client::Client;
use orlum_core::{Error, Result, parse_selectors};
use orlum_engine::Engine;
use orlum_engine::persist::STARTERS;
use orlum_proto::types::{
    ProfileSummary, ProfilesAddParams, ProfilesAddResult, ProfilesDeleteResult, ProfilesListResult,
    ProfilesLoadParams, ProfilesReadyMadeResult, ProfilesSaveParams, ProfilesSaveResult,
    ProfilesSetMetaParams, Request, StateGetParams, capabilities, check_profile_display_name,
    check_profile_icon,
};

use crate::commands::{ExitRule, mutation_exit};
use crate::output::Output;

#[derive(Debug, Args)]
pub(crate) struct ProfileArgs {
    #[command(subcommand)]
    pub command: ProfileCommand,
}

#[derive(Debug, Subcommand)]
pub(crate) enum ProfileCommand {
    /// List your profiles.
    List,

    /// Switch to a profile.
    Load {
        /// Profile name, or its display name in quotes (e.g. "Movie night").
        name: String,
        /// Return without waiting for device writes to finish.
        #[arg(long = "no-wait")]
        no_wait: bool,
    },

    /// Save the current lighting as a profile (daemon only).
    Save {
        /// Profile name: 1-64 characters from a-z, 0-9, '-' and '_'.
        name: String,
        /// Overwrite an existing profile of the same name (its display name, icon and order
        /// are kept unless given again).
        #[arg(long)]
        force: bool,
        /// Save only devices matching this selector.
        #[arg(long, value_name = "SELECTOR")]
        selector: Option<String>,
        #[command(flatten)]
        meta: MetaFlags,
    },

    /// Add ready-made profiles such as "Fireplace" or "Ocean"; without names, list them
    /// (daemon only). Your lights stay as they are.
    Add {
        /// Names from the list.
        names: Vec<String>,
        /// Add every ready-made profile.
        #[arg(long, conflicts_with = "names")]
        all: bool,
        /// Replace profiles of yours that have the same name.
        #[arg(long)]
        force: bool,
    },

    /// Change a profile's display name, icon or order.
    Edit {
        /// Profile name.
        name: String,
        #[command(flatten)]
        meta: MetaFlags,
        /// Remove a stored value (repeatable).
        #[arg(long, value_enum, value_name = "FIELD")]
        clear: Vec<MetaField>,
    },

    /// Delete a profile.
    Delete {
        /// Profile name.
        name: String,
    },

    /// Add the profiles "Lights off", "Work", "Evening" and "Gaming" (same as `add` with their
    /// names).
    #[command(hide = true)]
    Starter {
        /// Replace them when they already exist.
        #[arg(long)]
        force: bool,
    },
}

/// `--display-name`, `--icon` and `--order`.
#[derive(Debug, Args)]
pub(crate) struct MetaFlags {
    /// Human-readable name, 1-48 characters (e.g. "Movie night").
    #[arg(long, value_name = "TEXT")]
    pub display_name: Option<String>,
    /// Icon: scene, power, work, moon, sun, game, film, music, focus, party, sleep, heart,
    /// fire, water, star, leaf, cloud.
    #[arg(long, value_name = "ID")]
    pub icon: Option<String>,
    /// Position in lists (lower first; profiles without an order come last).
    #[arg(long, value_name = "N", allow_hyphen_values = true)]
    pub order: Option<i32>,
}

impl MetaFlags {
    fn is_empty(&self) -> bool {
        self.display_name.is_none() && self.icon.is_none() && self.order.is_none()
    }

    fn check(&self) -> Result<()> {
        if let Some(name) = &self.display_name {
            check_profile_display_name(name)?;
        }
        if let Some(icon) = &self.icon {
            check_profile_icon(icon)?;
        }
        Ok(())
    }
}

/// A metadata field for `profile edit --clear`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub(crate) enum MetaField {
    DisplayName,
    Icon,
    Order,
}

/// Validate arguments before connecting. `standalone` is the global `--standalone` flag.
pub(crate) fn check(args: &ProfileArgs, standalone: bool) -> Result<()> {
    match &args.command {
        ProfileCommand::Save { selector, meta, .. } => {
            if standalone {
                return Err(
                    Error::usage("`profile save` cannot be used with --standalone").with_hint(
                        "Drop `--standalone` to save profiles through the running daemon.",
                    ),
                );
            }
            if let Some(sel) = selector {
                parse_selectors(sel)?;
            }
            meta.check()
        }
        ProfileCommand::Edit { meta, clear, .. } => {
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
        ProfileCommand::Add { .. } | ProfileCommand::Starter { .. } if standalone => Err(
            Error::usage("`profile add` cannot be used with --standalone")
                .with_hint("Drop `--standalone` to add profiles through the running daemon."),
        ),
        _ => Ok(()),
    }
}

/// Run a `profile` subcommand against an open session. `engine` is the in-process engine in
/// `--standalone` mode.
pub(crate) async fn run(
    args: ProfileArgs,
    client: &Client,
    engine: Option<&Engine>,
    out: &Output,
) -> Result<()> {
    match args.command {
        ProfileCommand::List => {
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
        ProfileCommand::Load { name, no_wait } => {
            let result = client
                .profiles_load(ProfilesLoadParams {
                    name,
                    wait: Some(!no_wait),
                })
                .await?;
            mutation_exit(&result, ExitRule::NoFailures, engine, out)
        }
        ProfileCommand::Save {
            name,
            force,
            selector,
            meta,
        } => {
            if !meta.is_empty() {
                require_meta(client)?;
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
        ProfileCommand::Edit { name, meta, clear } => {
            require_meta(client)?;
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
        ProfileCommand::Delete { name } => {
            client.profiles_delete(&name).await?;
            let result = ProfilesDeleteResult {};
            out.emit(&result, &[], || println!("Profile '{name}' deleted."));
            Ok(())
        }
        ProfileCommand::Add { names, all, force } => {
            require_ready_made(client)?;
            if names.is_empty() && !all {
                let ready = client.profiles_ready_made().await?;
                let yours = if out.json {
                    ProfilesListResult::default()
                } else {
                    client.profiles_list().await?
                };
                out.emit(&ready, &[], || render_ready_made(&ready, &yours));
                return Ok(());
            }
            let names = if all {
                let ready = client.profiles_ready_made().await?.profiles;
                ready.into_iter().map(|p| p.name).collect()
            } else {
                names
            };
            add(client, names, force, out).await
        }
        ProfileCommand::Starter { force } => {
            require_ready_made(client)?;
            let names = STARTERS.iter().map(|s| (*s).to_owned()).collect();
            add(client, names, force, out).await
        }
    }
}

async fn add(client: &Client, names: Vec<String>, overwrite: bool, out: &Output) -> Result<()> {
    let result = client
        .profiles_add(ProfilesAddParams { names, overwrite })
        .await?;
    out.emit(&result, &[], || render_added(&result));
    Ok(())
}

/// Three-state `profiles.set_meta` field: cleared (`null`), set, or absent.
fn patch_field<T>(set: Option<T>, clear: bool) -> Option<Option<T>> {
    if clear { Some(None) } else { set.map(Some) }
}

/// `unsupported` (exit 8) when the daemon predates profile metadata.
fn require_meta(client: &Client) -> Result<()> {
    if client.has_capability(capabilities::SCENE_META) {
        Ok(())
    } else {
        Err(
            Error::unsupported("this Orlum daemon does not support display names, icons and order")
                .with_hint("Update Orlum, then try again."),
        )
    }
}

/// `unsupported` (exit 8) when the daemon has no ready-made profiles.
fn require_ready_made(client: &Client) -> Result<()> {
    if client.has_capability(capabilities::READY_MADE_PROFILES) {
        Ok(())
    } else {
        Err(
            Error::unsupported("this Orlum daemon has no ready-made profiles")
                .with_hint("Update Orlum, then try again."),
        )
    }
}

/// `* Evening (evening)  lights on` — `*` marks the current profile.
fn render_list(list: &ProfilesListResult, active: Option<&str>) {
    if list.profiles.is_empty() {
        println!(
            "No profiles yet. Save the current lighting with `orlum profile save <name>`, or see `orlum profile add` for ready-made ones."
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
        let icon = p.icon.as_deref().map_or_default(|i| format!("  [{i}]"));
        println!("{marker} {title}  {lights}{icon}");
        if let Some(err) = &p.error {
            println!("    error: {err}");
        }
    }
    if active.is_none() {
        println!("Current: Custom (changed since the last profile was loaded)");
    }
}

fn render_saved(r: &ProfilesSaveResult) {
    let verb = if r.overwritten {
        "overwritten"
    } else {
        "saved"
    };
    println!("Profile '{}' {verb}.", r.name);
}

fn render_edited(s: &ProfileSummary) {
    let display = s.display_name.as_deref().unwrap_or("-");
    let icon = s.icon.as_deref().unwrap_or("-");
    let order = s.order.map_or_else(|| "-".to_owned(), |o| o.to_string());
    println!(
        "Profile '{}' updated: display name {display}, icon {icon}, order {order}.",
        s.name
    );
}

/// `  Fireplace (fireplace)  Flames that rise from the bottom`; `+` marks those you have.
fn render_ready_made(ready: &ProfilesReadyMadeResult, yours: &ProfilesListResult) {
    println!("Ready-made profiles (+ is already yours):");
    for p in &ready.profiles {
        let marker = if yours.profiles.iter().any(|y| y.name == p.name) {
            "+"
        } else {
            " "
        };
        println!(
            "{marker} {} ({})  {}",
            p.display_name, p.name, p.description
        );
    }
    println!("Add some with `orlum profile add <name>...`, or all with `--all`.");
}

fn render_added(r: &ProfilesAddResult) {
    for name in &r.created {
        println!("Added profile '{name}'.");
    }
    for name in &r.skipped {
        println!("Skipped profile '{name}' (you have it already; use --force to replace it).");
    }
}
