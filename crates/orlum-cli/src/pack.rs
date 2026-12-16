// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! `orlum pack ...`: check protocol packs, try one on a device while Orlum runs, and keep it,
//! remove it or share it (openspec change add-runtime-device-packs, design D3, D5).

use std::path::{Path, PathBuf};

use clap::{Args, Subcommand};
use orlum_client::Client;
use orlum_core::{Error, Result};
use orlum_drivers::hid::pack::{self, Pack};
use orlum_proto::types::{
    PackEntry, PackIdParams, PackResult, PackState, PacksListParams, PacksListResult,
    PacksRemoveResult, PacksTryParams, Request,
};
use serde::Serialize;

use crate::dev_pack::{self, PackCommand as FileCommand};
use crate::driver::print_devices;
use crate::output::Output;

#[derive(Debug, Args)]
pub(crate) struct PackArgs {
    #[command(subcommand)]
    pub command: PackCommand,
}

#[derive(Debug, Subcommand)]
pub(crate) enum PackCommand {
    /// Validate protocol pack files and compare their example vectors. Sends nothing.
    Check {
        /// A pack file, or a folder searched for `*.toml` (default: `assets/protocols` in
        /// this checkout).
        path: Option<PathBuf>,
    },

    /// List your own packs: the one on trial and the ones you kept.
    List {
        /// List the packs built into this version of Orlum instead. Needs no daemon.
        #[arg(long)]
        built_in: bool,
    },

    /// Print a built-in pack, as a starting point for one that speaks the same protocol.
    Show {
        /// Pack id (the driver name).
        id: String,
    },

    /// Run a pack on the connected device for ten minutes. It goes away by itself unless you
    /// keep it. Needs an elevated terminal when Orlum runs as a service.
    Try {
        /// The pack file.
        file: PathBuf,
    },

    /// Keep the pack on trial: Orlum loads it at every start. Needs an elevated terminal when
    /// Orlum runs as a service.
    Keep {
        /// Pack id.
        id: String,
    },

    /// End a trial, or delete a pack you kept. Needs an elevated terminal when Orlum runs as a
    /// service.
    Remove {
        /// Pack id.
        id: String,
    },

    /// Write the text of an issue or pull request that offers your pack to Orlum. Sends
    /// nothing.
    Share {
        /// The pack file, or the id of a pack you kept.
        pack: String,
    },
}

#[derive(Debug, Serialize)]
struct ShareResult {
    id: String,
    title: String,
    /// Where the file belongs in the repository.
    path: String,
    body: String,
}

/// What is left to do after the work that needs no daemon.
pub(crate) enum Step {
    Done,
    /// Run this command against the daemon.
    Daemon(PackCommand),
}

/// Validate the arguments, and run the commands that need no daemon.
pub(crate) fn prepare(args: PackArgs, standalone: bool, out: Output) -> Result<Step> {
    let files = |command| {
        dev_pack::run(dev_pack::PackArgs { command }, &out)?;
        Ok(Step::Done)
    };
    match args.command {
        PackCommand::Check { path } => files(FileCommand::Check { path }),
        PackCommand::List { built_in: true } => files(FileCommand::List),
        PackCommand::Show { id } => files(FileCommand::Show { id }),
        PackCommand::Share { pack } if Path::new(&pack).is_file() => {
            share(Path::new(&pack), out)?;
            Ok(Step::Done)
        }
        PackCommand::Try { file } => {
            if standalone {
                return Err(Error::usage("`pack try` cannot be used with --standalone")
                    .with_hint("A trial needs Orlum to keep running. Drop `--standalone`."));
            }
            // Problems in the file are reported before anything is connected.
            load(&file)?;
            Ok(Step::Daemon(PackCommand::Try { file }))
        }
        other => Ok(Step::Daemon(other)),
    }
}

/// Run a command that needs the daemon.
pub(crate) async fn run(command: PackCommand, client: &Client, out: &Output) -> Result<()> {
    match command {
        PackCommand::List { .. } => {
            let result = list(client).await?;
            out.emit(&result, &[], || {
                if result.packs.is_empty() {
                    println!(
                        "You have no packs of your own. `--built-in` lists the ones in Orlum."
                    );
                }
                for p in &result.packs {
                    println!("{}", line(p));
                    print_devices(&p.devices);
                }
            });
            Ok(())
        }
        PackCommand::Try { file } => {
            let (content, _) = load(&file)?;
            let result: PackResult = client
                .call(Request::PacksTry(PacksTryParams { content }))
                .await?;
            let warnings = result.warnings.clone();
            out.emit(&result, &warnings, || render_trial(&result.pack));
            Ok(())
        }
        PackCommand::Keep { id } => {
            let result: PackResult = client.call(Request::PacksKeep(PackIdParams { id })).await?;
            let warnings = result.warnings.clone();
            out.emit(&result, &warnings, || {
                println!("{} is kept and loads at every start", result.pack.id);
                print_devices(&result.pack.devices);
                println!(
                    "To offer it to everyone with this device: orlum pack share {}",
                    result.pack.id
                );
            });
            Ok(())
        }
        PackCommand::Remove { id } => {
            let result: PacksRemoveResult = client
                .call(Request::PacksRemove(PackIdParams { id }))
                .await?;
            out.emit(&result, &[], || match result.state {
                PackState::Trial => println!("The trial of {} has ended", result.id),
                PackState::Kept => println!("{} was deleted", result.id),
            });
            Ok(())
        }
        PackCommand::Share { pack } => {
            let list = list(client).await?;
            let entry = list.packs.iter().find(|p| p.id == pack).ok_or_else(|| {
                Error::not_found(format!("no pack file or kept pack '{pack}'"))
                    .with_hint("Pass the pack file, or an id from `orlum pack list`.")
            })?;
            let file = entry.file.as_deref().ok_or_else(|| {
                Error::invalid_params(format!("'{pack}' is on trial, not kept")).with_hint(format!(
                    "Pass the pack file, or run `orlum pack keep {pack}` first."
                ))
            })?;
            share(Path::new(file), *out)
        }
        PackCommand::Check { .. } | PackCommand::Show { .. } => Ok(()),
    }
}

async fn list(client: &Client) -> Result<PacksListResult> {
    client.call(Request::PacksList(PacksListParams {})).await
}

/// Read a pack file and check it as the daemon will.
fn load(file: &Path) -> Result<(String, Pack)> {
    let text = std::fs::read_to_string(file).map_err(|e| {
        let err = Error::not_found(format!("cannot read {}: {e}", file.display()));
        err.with_hint("Pass the path of a protocol pack file.")
    })?;
    let pack = pack::parse_user(&file.display().to_string(), &text)?;
    Ok((text, pack))
}

/// `my_keyboard  on trial, 9 min left  Acme K1`.
fn line(p: &PackEntry) -> String {
    let state = match (p.state, p.seconds_left) {
        (PackState::Trial, Some(s)) => format!("on trial, {}", time_left(s)),
        (PackState::Trial, None) => "on trial".to_owned(),
        (PackState::Kept, _) if p.enabled => "kept".to_owned(),
        (PackState::Kept, _) => "kept, switched off".to_owned(),
    };
    format!("{}  {state}  {}", p.id, p.name)
}

fn time_left(seconds: u64) -> String {
    if seconds < 60 {
        format!("{seconds} s left")
    } else {
        format!("{} min left", seconds.div_ceil(60))
    }
}

fn render_trial(p: &PackEntry) {
    println!("{}", line(p));
    print_devices(&p.devices);
    println!("This pack has not been tested on your device. Its author says about the source:");
    for l in p.notes.trim().lines() {
        println!("  {l}");
    }
    println!("Set a color and look at the device. Then:");
    println!("  orlum pack keep {}     to keep it", p.id);
    println!("  orlum pack remove {}   to end it now", p.id);
}

fn share(file: &Path, out: Output) -> Result<()> {
    let (text, pack) = load(file)?;
    let result = share_text(&text, &pack);
    out.emit(&result, &[], || {
        println!("Title: {}", result.title);
        println!();
        print!("{}", result.body);
    });
    Ok(())
}

fn share_text(text: &str, pack: &Pack) -> ShareResult {
    use std::fmt::Write as _;

    let folder: String = pack
        .vendor
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    let path = format!("assets/protocols/{folder}/{}.toml", pack.id);
    let mut body = String::new();
    body.push_str("## Devices\n\n");
    for d in &pack.devices {
        writeln!(body, "- {} (`{:04x}:{:04x}`)", d.name, d.vid, d.pid).ok();
    }
    writeln!(
        body,
        "\n## Where the bytes come from\n\n{}\n\n## What I saw on the device\n\n- [ ] One plain color: \n- [ ] A second color: \n- [ ] An effect: \n- [ ] Single keys or zones: \n\nOrlum version: {}\n\n## The pack\n\nFile: `{path}`\n\n```toml\n{}\n```",
        pack.notes.trim(),
        *orlum_core::VERSION_STRING,
        text.trim_end()
    )
    .ok();
    ShareResult {
        id: pack.id.clone(),
        title: format!("Protocol pack: {}", pack.name),
        path,
        body,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shared_text_has_the_source_the_devices_and_the_file() {
        let (_, text) = pack::embedded_sources()
            .iter()
            .find(|(path, _)| path.ends_with("corsair_mm800.toml"))
            .expect("embedded pack");
        let pack = pack::parse_user("mm800.toml", text)
            .map_err(|p| p.to_string())
            .expect("valid");
        let s = share_text(text, &pack);
        assert_eq!(s.path, "assets/protocols/corsair/corsair_mm800.toml");
        assert!(s.body.contains(pack.notes.trim()));
        assert!(s.body.contains("id = \"corsair_mm800\""));
        assert!(s.body.contains("1b1c:"));
    }

    #[test]
    fn time_left_is_rounded_up_to_minutes() {
        assert_eq!(time_left(600), "10 min left");
        assert_eq!(time_left(541), "10 min left");
        assert_eq!(time_left(59), "59 s left");
    }
}
