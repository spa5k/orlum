# Proposal: Windows installer, updates and a small release

## Why

Installing Orlum meant checking, unblocking and unpacking a zip, then running a command as
administrator. The owner asked for an easy installation instead, for updates from the GitHub
releases in the app and the command line, and for the smallest release setup that does the job.
The workflow had grown to 246 lines, and the app folder carried about 60 MB of AI, search and widget
libraries that Orlum never uses.

## What Changes

- **Installer:** one `Orlum-<version>-x64.msi` replaces the zip. It has one Install button, upgrades
  an older version (also one from `orlumd install`), and is removed under Settings > Apps.
- **Updates:** `orlum update [--check]`, and Settings > Updates in the app, which runs that command.
- **Closing for the installer:** the app closes when Windows Installer asks, also with "Keep running
  in the tray" on, and opens again afterwards.
- **Workflow:** checks the version, runs CI, builds the installer, installs and removes it once, and
  publishes on a tag. A run by hand does the same without publishing.
- **Size:** link-time optimisation and no symbols in the Rust programs, and only the WinUI part of the
  Windows App SDK in the app.
- **README:** what Orlum is, how to install it, and which brands and how many devices it knows.

## Impact

- `installer/`, `.github/`, `crates/orlumd` (`uninstall --keep-files`), `crates/orlum-cli` (`update`),
  the Windows app, `README.md`, `docs/`.
- Specs: `release`, `cli`, `daemon`, `windows-ui`, `windows-ui-distribution`. No change to IPC.
