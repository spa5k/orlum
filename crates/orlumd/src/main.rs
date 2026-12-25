// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! The `orlumd` binary.

use clap::{Parser, Subcommand};
use orlum_core::Result;
use orlumd::runtime::{self, RunArgs};

#[derive(Debug, Parser)]
#[command(
    name = "orlumd",
    version = orlum_core::version::VERSION_STRING.as_str(),
    about = "The Orlum daemon and Windows service"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Run the daemon in the foreground as the current user (development).
    Run {
        /// Enable virtual devices.
        #[arg(long = "virtual")]
        virtual_devices: bool,
        /// Log filter level (overrides ORLUM_LOG).
        #[arg(long, value_name = "LEVEL")]
        log_level: Option<String>,
        /// Test instance name.
        #[arg(long, hide = true)]
        instance: Option<String>,
    },
    /// Service entry point used by the Service Control Manager.
    #[command(hide = true)]
    Service,
    /// Install and start the Orlum service (and Windows app if present) (elevated).
    Install {
        /// Upgrade an existing installation in place.
        #[arg(long)]
        force: bool,
    },
    /// Stop and remove the Orlum service, app, and Start Menu shortcut (elevated).
    Uninstall {
        /// Also delete the service data directory.
        #[arg(long)]
        purge: bool,
        /// Leave the program files in place (for the MSI, which removes them itself).
        #[arg(long, hide = true)]
        keep_files: bool,
    },
    /// Start the installed service (elevated).
    Start,
    /// Stop the installed service (elevated).
    Stop,
}

fn dispatch(command: Command) -> Result<()> {
    match command {
        Command::Run {
            virtual_devices,
            log_level,
            instance,
        } => runtime::run(RunArgs {
            virtual_devices,
            log_level,
            instance,
        }),
        Command::Service => runtime::service_main(),
        #[cfg(windows)]
        Command::Install { force } => orlumd::install::install(force),
        #[cfg(windows)]
        Command::Uninstall { purge, keep_files } => orlumd::install::uninstall(purge, keep_files),
        #[cfg(windows)]
        Command::Start => orlumd::install::start(),
        #[cfg(windows)]
        Command::Stop => orlumd::install::stop(),
        #[cfg(not(windows))]
        Command::Install { .. } | Command::Uninstall { .. } | Command::Start | Command::Stop => {
            Err(orlum_core::Error::unsupported(
                "service management is only available on Windows",
            ))
        }
    }
}

fn main() {
    let cli = Cli::parse();
    if let Err(e) = dispatch(cli.command) {
        eprintln!("error: {e}");
        if let Some(hint) = e.hint() {
            eprintln!("hint: {hint}");
        }
        std::process::exit(e.exit_code());
    }
}
