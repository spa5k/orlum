// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! Hidden developer CLI subcommands (`lightsmith dev pcap2golden`, `lightsmith dev new-driver`,
//! `lightsmith dev pack check`).

#![forbid(unsafe_code)]

use std::io::{self, Write};
use std::path::PathBuf;

use clap::{Args, Subcommand};
use lightsmith_core::Result;
use lightsmith_proto::types::Warning;
use lightsmith_support::golden::export_pcap2golden;
use lightsmith_support::scaffold::scaffold_new_driver;
use lightsmith_support::session::SupportStore;

use crate::output::Output;

#[derive(Debug, Args)]
pub struct DevArgs {
    #[command(subcommand)]
    pub command: DevCommand,
}

#[derive(Debug, Subcommand)]
pub enum DevCommand {
    /// Check, index and resolve the device catalog (`assets/devices`) or an asset pack.
    Catalog(crate::dev_catalog::CatalogArgs),

    /// Check protocol pack files (`assets/protocols`) and their example vectors.
    Pack(crate::dev_pack::PackArgs),

    /// Export one golden-packet trace per `normal` mark from an analyzed support session.
    Pcap2golden {
        /// Support session id.
        session: String,
        /// Destination directory for generated `.golden` files.
        #[arg(long, value_name = "DIR")]
        out: PathBuf,
        /// Overwrite existing `.golden` files in `--out`.
        #[arg(long)]
        force: bool,
    },

    /// Scaffold a draft HID driver module, golden tests, and protocol notes in a repository checkout.
    NewDriver {
        /// Rust `snake_case` module name for the new driver (e.g. `sc900_pro`).
        name: String,
        /// Source support session id.
        #[arg(long, value_name = "SESSION")]
        from: String,
        /// Path to the root of a Lightsmith git checkout.
        #[arg(long, value_name = "CHECKOUT")]
        repo: PathBuf,
        /// Overwrite an existing driver module or protocol notes file.
        #[arg(long)]
        force: bool,
    },
}

pub async fn run(args: DevArgs, out: &Output) -> Result<()> {
    if let DevCommand::Catalog(args) = args.command {
        return crate::dev_catalog::run(args, out);
    }
    if let DevCommand::Pack(args) = args.command {
        return crate::dev_pack::run(args, out);
    }
    let store = SupportStore::default_user()?;
    match args.command {
        DevCommand::Catalog(_) | DevCommand::Pack(_) => unreachable!("handled above"),
        DevCommand::Pcap2golden {
            session,
            out: out_dir,
            force,
        } => {
            let result = export_pcap2golden(&store, &session, &out_dir, force)?;
            let warnings: Vec<Warning> = result
                .skipped
                .iter()
                .map(|s| Warning {
                    code: "mark_skipped".to_owned(),
                    message: format!("mark '{}': {}", s.label, s.reason),
                    hint: None,
                })
                .collect();
            out.emit(&result, &warnings, || {
                let mut stdout = io::stdout().lock();
                let _ = writeln!(
                    stdout,
                    "Exported {} golden file(s) to {}",
                    result.written_files.len(),
                    result.out_dir
                );
                for f in &result.written_files {
                    let _ = writeln!(stdout, "  - {f}");
                }
            });
            Ok(())
        }
        DevCommand::NewDriver {
            name,
            from,
            repo,
            force,
        } => {
            let result = scaffold_new_driver(&store, &name, &from, &repo, force)?;
            out.emit(&result, &[], || {
                let mut stdout = io::stdout().lock();
                let _ = writeln!(stdout, "Scaffolded draft driver '{}'", result.driver_name);
                let _ = writeln!(stdout, "  driver dir:     {}", result.driver_dir);
                let _ = writeln!(stdout, "  protocol notes: {}", result.protocol_notes_path);
                let _ = writeln!(stdout, "  golden files:   {}", result.golden_files.len());
                let _ = writeln!(stdout, "  HID_DETECTORS:  unchanged");
                let _ = writeln!(stdout, "\nNext steps:");
                for step in &result.next_steps {
                    let _ = writeln!(stdout, "  - {step}");
                }
            });
            Ok(())
        }
    }
}
