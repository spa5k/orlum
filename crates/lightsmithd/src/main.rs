// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! The `lightsmithd` binary.

use clap::{Parser, Subcommand};
use lightsmith_core::Result;
use lightsmithd::runtime::{self, RunArgs};

#[derive(Debug, Parser)]
#[command(
    name = "lightsmithd",
    version = lightsmith_core::version::VERSION_STRING.as_str(),
    about = "The Lightsmith daemon and Windows service"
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
        /// Log filter level (overrides LIGHTSMITH_LOG).
        #[arg(long, value_name = "LEVEL")]
        log_level: Option<String>,
        /// Test instance name.
        #[arg(long, hide = true)]
        instance: Option<String>,
    },
    /// Service entry point used by the Service Control Manager.
    #[command(hide = true)]
    Service,
    /// Install and start the Lightsmith service (and Windows app if present) (elevated).
    Install {
        /// Upgrade an existing installation in place.
        #[arg(long)]
        force: bool,
    },
    /// Stop and remove the Lightsmith service, app, and Start Menu shortcut (elevated).
    Uninstall {
        /// Also delete the service data directory.
        #[arg(long)]
        purge: bool,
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
        Command::Install { force } => lightsmithd::install::install(force),
        #[cfg(windows)]
        Command::Uninstall { purge } => lightsmithd::install::uninstall(purge),
        #[cfg(windows)]
        Command::Start => lightsmithd::install::start(),
        #[cfg(windows)]
        Command::Stop => lightsmithd::install::stop(),
        #[cfg(not(windows))]
        Command::Install { .. } | Command::Uninstall { .. } | Command::Start | Command::Stop => {
            Err(lightsmith_core::Error::unsupported(
                "service management is only available on Windows",
            ))
        }
    }
}

fn main() {
    let cli = Cli::parse();
    if let Err(e) = dispatch(cli.command) {
        eprintln!("error: {}", e.message());
        if let Some(hint) = e.hint() {
            eprintln!("hint: {hint}");
        }
        std::process::exit(e.exit_code());
    }
}
