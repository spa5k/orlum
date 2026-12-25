# release Specification

## Purpose

Getting Orlum from a git tag onto a user's Windows 11 machine. Covers version reporting, the tagged GitHub release with its installer and license files, the documentation of installing, updating and removing Orlum, and the manual acceptance checklist that gates the MVP release.

## Requirements

### Requirement: Embedded version information
Both binaries SHALL embed the workspace version and the git commit at build time. `orlum --version` and `orlumd --version` SHALL print `<binary> <semver> (<short-commit>)`. The service SHALL report the same semver as `daemon_version` in the `daemon.hello` result. Builds from a dirty tree or without git SHALL still succeed: the commit is marked `-dirty`, or `unknown` when git is unavailable.

#### Scenario: CLI version
- **WHEN** a user runs `orlum --version` on a release build of tag `v0.1.0`
- **THEN** it prints `orlum 0.1.0 (<7+ hex chars>)` and exits 0

#### Scenario: Service version in hello
- **WHEN** a client completes `daemon.hello` against a release service built from `v0.1.0`
- **THEN** `daemon_version` is `0.1.0`

#### Scenario: Build without git
- **WHEN** the workspace is built from a source tarball with no `.git` directory
- **THEN** the build succeeds, and `--version` shows `(unknown)` as the commit

### Requirement: Tagged release workflow
A GitHub Actions workflow SHALL run on pushed tags matching `v*`:
1. check that the tag, the workspace and the Windows app have the same version
2. run every check of the CI workflow
3. build the binaries with `--locked` and a static C runtime, and the Windows app
4. generate `THIRD-PARTY-LICENSES`
5. build the installer, and install and remove it once
6. publish a GitHub Release with the installer and its checksum

Started by hand, it SHALL do the same without publishing.

#### Scenario: Successful release
- **WHEN** a maintainer pushes tag `v0.1.0` and the workspace version is `0.1.0`
- **THEN** the workflow creates GitHub Release `v0.1.0` with the installer and the checksum file attached

#### Scenario: Tag does not match the version
- **WHEN** a maintainer pushes `v0.2.0` while `Cargo.toml` says `0.1.0`
- **THEN** the workflow fails before building, with a message naming both versions, and no release is created

#### Scenario: Run by hand
- **WHEN** a maintainer starts the workflow by hand on a branch
- **THEN** the installer and its checksum are built and shown in the log, and no release is created

#### Scenario: Tests fail
- **WHEN** any test fails in the release workflow
- **THEN** no release and no assets are published

#### Scenario: License generation fails
- **WHEN** a dependency's license is not on the accepted list, so `THIRD-PARTY-LICENSES` cannot be generated
- **THEN** the workflow fails, names the crate and license, and no release is created

#### Scenario: Pre-release tag
- **WHEN** the tag contains a hyphen, such as `v0.1.0-rc.1`
- **THEN** the GitHub Release is marked as a pre-release

### Requirement: Unsigned binaries are disclosed
While the installer is unsigned, the README and the release notes SHALL say that Windows may show "Windows protected your PC", and tell users to compare the file with `SHA256SUMS.txt` before choosing "Run anyway", because it installs a service that runs as LocalSystem.

#### Scenario: SmartScreen guidance present
- **WHEN** a user reads the Install section of the README or the release notes
- **THEN** they find the warning and the checksum step before the words "Run anyway"

### Requirement: MVP acceptance checklist
The repository SHALL contain `docs/release-checklist.md`, a manual smoke test for a clean Windows 11 machine, with these steps in order:
1. verify the checksum and install; service path under `%ProgramFiles%\Orlum`
2. `orlum devices`, non-elevated, new prompt
3. a color, `rainbow-wave`, profile save and load
4. reboot: state restored before login
5. `claude mcp add orlum -- orlum mcp`
6. update from the release before, from the app
7. removal under Settings > Apps

#### Scenario: Checklist executed for a release
- **WHEN** a maintainer prepares the MVP release
- **THEN** they run every checklist step on a clean Windows 11 machine and record pass/fail per step in the release notes or a linked issue

#### Scenario: Non-elevated use after install
- **WHEN** the tester opens a new normal prompt after the install and runs `orlum devices`
- **THEN** `orlum` is found on PATH in `%ProgramFiles%\Orlum`, lists the devices and exits 0, with no elevation prompt

#### Scenario: Persistence after reboot
- **WHEN** the tester applies a profile and reboots the machine
- **THEN** the service starts at boot and the devices show the last state at the Windows sign-in screen, before anyone logs on and without any user command

#### Scenario: Agent control step
- **WHEN** the tester runs `claude mcp add orlum -- orlum mcp` and asks Claude Code to "make all my devices blue"
- **THEN** Claude Code calls `set_color`, the devices turn blue, and `orlum --json daemon status` attributes the change to `mcp:<claude client name>` in `last_changes`

#### Scenario: Uninstall step
- **WHEN** the tester removes Orlum under Settings > Apps
- **THEN** the service, `%ProgramFiles%\Orlum`, its PATH entry, the shortcut and the firewall rule are gone, and `%ProgramData%\Orlum` remains

### Requirement: Checklist gates the MVP release
No release SHALL be marked MVP-final (non-pre-release `v0.1.0`) until every checklist step passes and the per-step record is linked from the release notes.

#### Scenario: Checklist step fails
- **WHEN** any step fails
- **THEN** the release stays a pre-release, and the failure is filed as an issue linked from the checklist record

### Requirement: Release files
The release SHALL attach `Orlum-<version>-x64.msi` and `SHA256SUMS.txt` (`sha256sum` format). The installer SHALL hold `orlum.exe`, `orlumd.exe`, `orlum-bridge.exe`, `LICENSE`, `THIRD-PARTY-LICENSES` and the Windows app in `ui/`. `THIRD-PARTY-LICENSES` SHALL list every third-party crate of the binaries with its version, license expression and license text.

#### Scenario: Installed files
- **WHEN** a user installs the release
- **THEN** `%ProgramFiles%\Orlum` holds `orlum.exe`, `orlumd.exe`, `orlum-bridge.exe`, `LICENSE`, `THIRD-PARTY-LICENSES` and the folder `ui`

#### Scenario: Third-party notices are complete
- **WHEN** a reviewer compares `THIRD-PARTY-LICENSES` with `cargo tree --target x86_64-pc-windows-msvc -e normal` for the binaries
- **THEN** every third-party crate in the tree appears with its license text, including `rmcp` under Apache-2.0

#### Scenario: Verify a download
- **WHEN** a user downloads the installer and `SHA256SUMS.txt` and compares `Get-FileHash -Algorithm SHA256` with the listed hash
- **THEN** the hashes match

#### Scenario: Runs on a clean machine
- **WHEN** the release is installed on a clean Windows 11 with no Visual C++ redistributable
- **THEN** the service runs, and `orlum --version` and `orlumd --version` succeed

### Requirement: Install is documented
The README Install section, which the release notes link to, SHALL document the install in three steps (download the installer, open it, open Orlum), say that it sets up the app, the `orlum` command and the service, and ask to close other lighting software first.

#### Scenario: Install steps present
- **WHEN** a user reads the Install section of the README
- **THEN** they can install Orlum without a terminal

### Requirement: Updating and removal are documented
The README SHALL document updating (Settings > Updates, `orlum update`, or a newer installer) and removal under Windows Settings > Apps, and say that profiles and settings stay in `%ProgramData%\Orlum` until that folder is deleted.

#### Scenario: Upgrade
- **WHEN** a user with 0.1.0 installed follows the README to upgrade to 0.2.0
- **THEN** the service runs 0.2.0 and the profiles and state are kept

### Requirement: Install folder is explained
The README SHALL name `%ProgramFiles%\Orlum` as the install folder and say that only administrators can change it.

#### Scenario: Installer run from Downloads
- **WHEN** a user opens the installer in `%USERPROFILE%\Downloads`
- **THEN** the service's command line points at `%ProgramFiles%\Orlum`, not at Downloads

### Requirement: Windows installer
The installer SHALL be a per-machine MSI that installs to `%ProgramFiles%\Orlum` with one choice to make (Install), offers to open the app at the end, and takes over an older version, including one made with `orlumd install`. The folder SHALL NOT be changeable. A failed install SHALL leave the PC as it was. Removal SHALL keep `%ProgramData%\Orlum`.

#### Scenario: Over an install made with orlumd
- **WHEN** a user opens the installer on a PC where `orlumd install` was used before
- **THEN** the service runs the new version, Orlum is listed once under Settings > Apps, and the profiles are kept

#### Scenario: Upgrade between test versions
- **WHEN** a user with 0.1.0-alpha.1 opens the installer of 0.1.0-alpha.2
- **THEN** it replaces the old version and one entry is left under Settings > Apps

#### Scenario: Silent install
- **WHEN** an administrator runs `msiexec /i Orlum-<version>-x64.msi /qn`
- **THEN** Orlum is installed and its service runs, with no window shown
