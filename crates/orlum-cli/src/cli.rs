// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Command-line argument definitions (`clap` derive).

use clap::{Args, Parser, Subcommand};

/// Orlum command-line client.
#[derive(Debug, Parser)]
#[command(
    name = "orlum",
    version = orlum_core::version::VERSION_STRING.as_str(),
    about = "Control RGB lighting devices via the Orlum daemon or in standalone mode.",
    after_long_help = "Standalone mode (--standalone):\n  Runs an in-process engine as the current user using %LOCALAPPDATA%\\Orlum\\\n  (or ORLUM_HOME). It never reads or writes state.toml and skips on-exit\n  behavior. Static colors and hardware modes remain on devices after exit, though\n  a daemon started later will not know about them. Software effects run only while\n  `orlum --standalone effect run` stays running."
)]
pub(crate) struct Cli {
    /// Emit machine-readable orlum.v1 JSON output.
    #[arg(long, global = true)]
    pub json: bool,

    /// Run an in-process engine without a daemon (never reads or writes state.toml).
    #[arg(long, global = true)]
    pub standalone: bool,

    /// Enable virtual devices (applies in --standalone mode).
    #[arg(long = "virtual", global = true)]
    pub virtual_devices: bool,

    /// IPC request timeout in milliseconds.
    #[arg(
        long,
        global = true,
        default_value_t = 5000,
        value_name = "MS",
        value_parser = clap::value_parser!(u64).range(1..)
    )]
    pub timeout: u64,

    /// Test instance suffix for the named pipe and ownership mutex.
    #[arg(long, global = true, hide = true, value_name = "NAME")]
    pub instance: Option<String>,

    #[command(subcommand)]
    pub command: Command,
}

/// Top-level CLI subcommands.
#[derive(Debug, Subcommand)]
pub(crate) enum Command {
    /// List lighting devices (waits for the initial scan).
    Devices {
        /// Optional target selector (e.g. `all`, `kind:keyboard`, `name:*kbd*`).
        selector: Option<String>,
    },

    /// Show full details of matched device(s).
    Info {
        /// Device id or target selector.
        selector: String,
    },

    /// Show desired lighting state and status for devices.
    State {
        /// Optional target selector.
        selector: Option<String>,
    },

    /// Inspect the Orlum daemon.
    Daemon(DaemonArgs),

    /// Set a static color on matched devices or zones.
    Color {
        /// Target selector (e.g. `all`, `kind:keyboard`, `zone:<id>/<zone>`).
        selector: String,
        /// Color value (`#rgb`, `#rrggbb`, `rrggbb`, `rgb()`, `hsl()`, CSS name, `2700k`, `off`).
        color: String,
        /// Desired-state brightness (0.0 to 1.0).
        #[arg(long, value_name = "LEVEL", allow_hyphen_values = true)]
        brightness: Option<f32>,
        /// Return without waiting for device writes to finish.
        #[arg(long = "no-wait")]
        no_wait: bool,
    },

    /// Switch matched devices to a hardware mode.
    Mode {
        /// Target selector (whole devices only).
        selector: String,
        /// Hardware mode name (case-insensitive).
        mode: String,
        /// Hardware mode speed parameter.
        #[arg(long, value_name = "N")]
        speed: Option<u32>,
        /// Hardware mode's own brightness parameter (`params.brightness`).
        #[arg(long = "mode-brightness", value_name = "N")]
        mode_brightness: Option<u32>,
        /// Color slot value(s) for the hardware mode (repeatable).
        #[arg(long = "color", value_name = "COLOR")]
        colors: Vec<String>,
        /// Hardware mode direction (`left`, `right`, `up`, `down`, ...).
        #[arg(long, value_name = "DIR")]
        direction: Option<String>,
        /// Desired-state brightness (0.0 to 1.0; stored, does not scale hardware modes).
        #[arg(long, value_name = "LEVEL", allow_hyphen_values = true)]
        brightness: Option<f32>,
        /// Return without waiting for device writes to finish.
        #[arg(long = "no-wait")]
        no_wait: bool,
    },

    /// Turn matched devices off.
    Off {
        /// Target selector (whole devices only).
        selector: String,
        /// Return without waiting for device writes to finish.
        #[arg(long = "no-wait")]
        no_wait: bool,
    },

    /// Stream live daemon events until interrupted (daemon only).
    Watch {
        /// Comma-separated list of event names to subscribe to (default: all).
        #[arg(long, value_delimiter = ',', value_name = "EVENTS")]
        events: Option<Vec<String>>,
    },

    /// List, apply, or run software lighting effects.
    Effect(EffectArgs),

    /// List, load, save, or delete lighting profiles.
    Profile(ProfileArgs),

    /// List, switch, save, edit or delete scenes (a scene is a saved profile).
    Scene(crate::scene::SceneArgs),

    /// Fix known lighting environment conflicts.
    Fix(FixArgs),

    /// Change addressable (ARGB) zones, such as how many lights they have.
    Zone(crate::zone::ZoneArgs),

    /// List, read or change device properties (battery, DPI, sensors, ...).
    Prop(crate::prop::PropArgs),

    /// List drivers and switch them on or off while Orlum runs.
    Driver(crate::driver::DriverArgs),

    /// Add a device with a protocol pack: check it, try it, keep it or remove it.
    Pack(crate::pack::PackArgs),

    /// Find, pair with, list and forget Philips Hue bridges.
    Hue(crate::hue::HueArgs),

    /// Serve the Model Context Protocol over stdio for AI agents (add --standalone to run
    /// without a daemon).
    Mcp,

    /// Install the Orlum skills for your AI agent (Claude Code, Codex, ...).
    Skill(crate::skill::SkillArgs),

    /// Collect descriptors, labelled captures, and redacted support bundles for unsupported devices.
    Support(crate::support::SupportArgs),

    /// Hidden developer tools (`dev pack`, `dev catalog`, `dev pcap2golden`, `dev new-driver`).
    #[command(hide = true)]
    Dev(crate::dev::DevArgs),

    /// Run and inspect the SDK bridge host (vendor SDKs such as iCUE, Chroma, G HUB).
    Bridge(crate::bridge::BridgeArgs),
}

#[derive(Debug, Args)]
pub(crate) struct DaemonArgs {
    #[command(subcommand)]
    pub command: DaemonCommand,
}

#[derive(Debug, Subcommand)]
pub(crate) enum DaemonCommand {
    /// Show daemon status, connected clients, recent changes, and warnings.
    Status,
}

#[derive(Debug, Args)]
pub(crate) struct EffectArgs {
    #[command(subcommand)]
    pub command: EffectCommand,
}

#[derive(Debug, Subcommand)]
pub(crate) enum EffectCommand {
    /// List available software effects and their parameters.
    List,

    /// Apply a software effect through the daemon.
    Apply {
        /// Effect id (e.g. `rainbow-wave`, `breathing`, `gradient`).
        effect: String,
        /// Target selector (whole devices only).
        selector: String,
        /// Effect parameter override in `key=value` form (repeatable).
        #[arg(long = "param", value_name = "KEY=VALUE", allow_hyphen_values = true)]
        params: Vec<String>,
        /// Desired-state brightness (0.0 to 1.0).
        #[arg(long, value_name = "LEVEL", allow_hyphen_values = true)]
        brightness: Option<f32>,
        /// Return without waiting for device writes to finish.
        #[arg(long = "no-wait")]
        no_wait: bool,
    },

    /// Run a software effect in-process until Ctrl+C (requires --standalone).
    Run {
        /// Effect id (e.g. `rainbow-wave`, `breathing`, `gradient`).
        effect: String,
        /// Target selector (whole devices only).
        selector: String,
        /// Effect parameter override in `key=value` form (repeatable).
        #[arg(long = "param", value_name = "KEY=VALUE", allow_hyphen_values = true)]
        params: Vec<String>,
        /// Desired-state brightness (0.0 to 1.0).
        #[arg(long, value_name = "LEVEL", allow_hyphen_values = true)]
        brightness: Option<f32>,
    },
}

#[derive(Debug, Args)]
pub(crate) struct ProfileArgs {
    #[command(subcommand)]
    pub command: ProfileCommand,
}

#[derive(Debug, Subcommand)]
pub(crate) enum ProfileCommand {
    /// List saved profiles.
    List,

    /// Load and apply a saved profile.
    Load {
        /// Profile name.
        name: String,
        /// Return without waiting for device writes to finish.
        #[arg(long = "no-wait")]
        no_wait: bool,
    },

    /// Save current desired state as a named profile (daemon only).
    Save {
        /// Profile name.
        name: String,
        /// Overwrite an existing profile of the same name.
        #[arg(long)]
        force: bool,
        /// Save only devices matching this selector.
        #[arg(long, value_name = "SELECTOR")]
        selector: Option<String>,
    },

    /// Delete a saved profile.
    Delete {
        /// Profile name.
        name: String,
    },
}

#[derive(Debug, Args)]
pub(crate) struct FixArgs {
    #[command(subcommand)]
    pub command: FixCommand,
}

#[derive(Debug, Subcommand)]
pub(crate) enum FixCommand {
    /// Turn off Windows Dynamic Lighting for the current user account.
    DynamicLighting {
        /// Confirm modifying Windows Dynamic Lighting settings for your account.
        #[arg(long)]
        yes: bool,
    },
}
