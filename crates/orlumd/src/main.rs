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
    about = "The Orlum daemon (a Windows service, or a launchd agent on macOS)"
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
    /// Service entry point used by the Windows Service Control Manager.
    #[command(hide = true)]
    Service,
    /// Install and start Orlum: the Windows service and app (elevated), or the launchd agent on
    /// macOS (no elevation).
    Install {
        /// Upgrade or rewrite an existing installation in place.
        #[arg(long)]
        force: bool,
    },
    /// Stop and remove Orlum: the Windows service, app and Start Menu shortcut (elevated), or the
    /// launchd agent on macOS.
    Uninstall {
        /// Also delete the data directory.
        #[arg(long)]
        purge: bool,
    },
    /// Start the installed service (elevated) or launchd agent (macOS).
    Start,
    /// Stop the installed service (elevated) or launchd agent (macOS).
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
        Command::Uninstall { purge } => orlumd::install::uninstall(purge),
        #[cfg(windows)]
        Command::Start => orlumd::install::start(),
        #[cfg(windows)]
        Command::Stop => orlumd::install::stop(),
        #[cfg(target_os = "macos")]
        Command::Install { force } => orlumd::launchd::install(force),
        #[cfg(target_os = "macos")]
        Command::Uninstall { purge } => orlumd::launchd::uninstall(purge),
        #[cfg(target_os = "macos")]
        Command::Start => orlumd::launchd::start(),
        #[cfg(target_os = "macos")]
        Command::Stop => orlumd::launchd::stop(),
        #[cfg(not(any(windows, target_os = "macos")))]
        Command::Install { .. } | Command::Uninstall { .. } | Command::Start | Command::Stop => {
            Err(orlum_core::Error::unsupported(
                "service management is only available on Windows and macOS",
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
