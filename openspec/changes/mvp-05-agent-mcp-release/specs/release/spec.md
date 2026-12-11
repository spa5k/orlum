# Spec Delta

## Purpose

Getting Lightsmith from a git tag onto a user's Windows 11 machine. Covers version reporting, the tagged GitHub release with its zip artifact and license files, the documentation of the elevated service install (the install itself is owned by mvp-02), and the manual acceptance checklist that gates the MVP release.

## ADDED Requirements

### Requirement: Embedded version information
Both binaries SHALL embed the workspace version and the git commit at build time. `lightsmith --version` and `lightsmithd --version` SHALL print `<binary> <semver> (<short-commit>)`. The service SHALL report the same semver as `daemon_version` in the `daemon.hello` result. Builds from a dirty tree or without git SHALL still succeed: the commit is marked `-dirty`, or `unknown` when git is unavailable.

#### Scenario: CLI version
- **WHEN** a user runs `lightsmith --version` on a release build of tag `v0.1.0`
- **THEN** it prints `lightsmith 0.1.0 (<7+ hex chars>)` and exits 0

#### Scenario: Service version in hello
- **WHEN** a client completes `daemon.hello` against a release service built from `v0.1.0`
- **THEN** `daemon_version` is `0.1.0`

#### Scenario: Build without git
- **WHEN** the workspace is built from a source tarball with no `.git` directory
- **THEN** the build succeeds, and `--version` shows `(unknown)` as the commit

### Requirement: Tagged release workflow
A GitHub Actions workflow SHALL run on pushed tags matching `v*`. It SHALL:
1. verify that the tag equals `v` + the workspace version
2. run the full test suite
3. build `lightsmith.exe` and `lightsmithd.exe` in release mode for `x86_64-pc-windows-msvc` with `--locked` and a statically linked C runtime
4. generate `THIRD-PARTY-LICENSES` for the release binaries' dependency graph
5. publish a GitHub Release with the artifacts

#### Scenario: Successful release
- **WHEN** a maintainer pushes tag `v0.1.0` and the workspace version is `0.1.0`
- **THEN** the workflow creates GitHub Release `v0.1.0` with the zip and the checksum file attached

#### Scenario: Tag does not match the version
- **WHEN** a maintainer pushes `v0.2.0` while `Cargo.toml` says `0.1.0`
- **THEN** the workflow fails before building, with a message naming both versions, and no release is created

#### Scenario: Tests fail
- **WHEN** any test fails in the release workflow
- **THEN** no release and no assets are published

#### Scenario: License generation fails
- **WHEN** a dependency's license is not on the accepted list, so `THIRD-PARTY-LICENSES` cannot be generated
- **THEN** the workflow fails, names the crate and license, and no release is created

#### Scenario: Pre-release tag
- **WHEN** the tag contains a hyphen, such as `v0.1.0-rc.1`
- **THEN** the GitHub Release is marked as a pre-release

### Requirement: Release artifact contents
The release SHALL attach `lightsmith-<version>-x86_64-pc-windows-msvc.zip` and `SHA256SUMS.txt` (the zip's SHA-256 in `sha256sum` format). The zip SHALL contain exactly, at its root: `lightsmith.exe`, `lightsmithd.exe`, `LICENSE` (GPL-3.0-or-later), `THIRD-PARTY-LICENSES` and `README.md`. `THIRD-PARTY-LICENSES` SHALL be UTF-8 text, generated with `cargo-about` or an equivalent, listing every third-party crate in the two binaries with its version, license expression and license text.

#### Scenario: Zip listing
- **WHEN** a user lists the contents of the release zip
- **THEN** it contains exactly `lightsmith.exe`, `lightsmithd.exe`, `LICENSE`, `THIRD-PARTY-LICENSES` and `README.md`, and no directories

#### Scenario: Third-party notices are complete
- **WHEN** a reviewer compares `THIRD-PARTY-LICENSES` with `cargo tree --target x86_64-pc-windows-msvc -e normal` for the two binaries
- **THEN** every third-party crate in the tree appears with its license text, including `rmcp` under Apache-2.0

#### Scenario: Verify a download
- **WHEN** a user downloads the zip and `SHA256SUMS.txt` and compares `Get-FileHash -Algorithm SHA256` with the listed hash
- **THEN** the hashes match

#### Scenario: Runs on a clean machine
- **WHEN** the unzipped binaries run on a clean Windows 11 install with no Visual C++ redistributable
- **THEN** `lightsmith --version` and `lightsmithd --version` succeed

### Requirement: Service install is documented
The README Install section and the release notes SHALL document mvp-02's install: verify the checksum, unzip anywhere, and run `lightsmithd install` from an elevated prompt, which copies both executables into `%ProgramFiles%\Lightsmith`, adds it to the machine PATH, creates the mDNS firewall rule and starts the service. They SHALL say that `lightsmith` then works from a new normal prompt and that the unzip folder can be deleted.

#### Scenario: Install steps present
- **WHEN** a user reads the Install section of the README
- **THEN** they find "unzip anywhere", the elevated `lightsmithd install` step, what install puts in Program Files and on PATH, normal-prompt use of `lightsmith`, the `install --force` upgrade, and `lightsmithd uninstall [--purge]`

#### Scenario: Install without elevation
- **WHEN** a user follows the README but runs `lightsmithd install` from a non-elevated prompt
- **THEN** the documented outcome matches the actual one: the command fails with `permission_denied` and exit 5, and the README tells them to reopen the terminal as administrator

### Requirement: Upgrade and removal are documented
The README and the release notes SHALL document upgrading with `lightsmithd install --force`, run elevated from the new release's unzip folder, and removal with elevated `lightsmithd uninstall`, with `--purge` to also delete `%ProgramData%\Lightsmith`.

#### Scenario: Upgrade
- **WHEN** a user with 0.1.0 installed follows the README to upgrade to 0.2.0
- **THEN** the documented steps are: unzip 0.2.0 anywhere, run `lightsmithd install --force` from an elevated prompt there, and the documented outcome (service restarted on 0.2.0, profiles and state kept) matches the actual one

#### Scenario: Install twice without force
- **WHEN** a user runs `lightsmithd install` again on a machine where the service is installed
- **THEN** the documented outcome matches the actual one: exit 9 (`already_exists`) with a hint naming `--force`

### Requirement: Install location is explained
The README and the release notes SHALL explain why the unzip location does not matter: the LocalSystem service runs only from `%ProgramFiles%\Lightsmith`, which only administrators can write, because `lightsmithd install` copies the binaries there. They SHALL NOT tell users to pick an admin-only unzip folder or warn about unzipping into Downloads.

#### Scenario: Zip run from Downloads
- **WHEN** a user unzips the release into `%USERPROFILE%\Downloads\lightsmith` and runs `lightsmithd install` there from an elevated prompt
- **THEN** the README already explained that the service will run from `%ProgramFiles%\Lightsmith`, and the installed service's command line points there, not at Downloads

### Requirement: Unsigned binaries are disclosed
The MVP release SHALL ship unsigned binaries, with no MSI. The README and the release notes SHALL warn that Windows SmartScreen or Mark-of-the-Web may block the first run. They SHALL explain how to unblock the binaries after verifying the checksum, either through the file Properties "Unblock" checkbox or `Unblock-File`, and SHALL stress verifying the checksum before installing, because the binary will run as LocalSystem.

#### Scenario: SmartScreen guidance present
- **WHEN** a user reads the Install section of the README or the release notes
- **THEN** they find the unsigned-binary warning, the checksum step and the unblock instructions, in that order before the install step

### Requirement: MVP acceptance checklist
The repository SHALL contain `docs/release-checklist.md`, a manual smoke test for a clean Windows 11 machine, with these steps in order:
1. verify and unzip anywhere
2. elevated `lightsmithd install`; service path under `%ProgramFiles%\Lightsmith`
3. `lightsmith devices`, non-elevated, new prompt
4. a color, `rainbow-wave`, profile save and load
5. reboot: state restored before login
6. `claude mcp add lightsmith -- lightsmith mcp`
7. elevated `lightsmithd uninstall`

#### Scenario: Checklist executed for a release
- **WHEN** a maintainer prepares the MVP release
- **THEN** they run every checklist step on a clean Windows 11 machine and record pass/fail per step in the release notes or a linked issue

#### Scenario: Non-elevated use after install
- **WHEN** the tester opens a new normal prompt after the elevated install and runs `lightsmith devices`
- **THEN** `lightsmith` is found on PATH in `%ProgramFiles%\Lightsmith`, lists the devices and exits 0, with no elevation prompt

#### Scenario: Persistence after reboot
- **WHEN** the tester applies a profile and reboots the machine
- **THEN** the service starts at boot and the devices show the last state at the Windows sign-in screen, before anyone logs on and without any user command

#### Scenario: Agent control step
- **WHEN** the tester runs `claude mcp add lightsmith -- lightsmith mcp` and asks Claude Code to "make all my devices blue"
- **THEN** Claude Code calls `set_color`, the devices turn blue, and `lightsmith --json daemon status` attributes the change to `mcp:<claude client name>` in `last_changes`

#### Scenario: Uninstall step
- **WHEN** the tester runs `lightsmithd uninstall` from an elevated prompt
- **THEN** the service is stopped and removed, `%ProgramFiles%\Lightsmith` and its PATH entry are gone (or scheduled for deletion at reboot), `%ProgramData%\Lightsmith` remains unless `--purge` was given, and `lightsmith devices` run from the unzip folder then fails with `daemon_unavailable` (exit 4)

### Requirement: Checklist gates the MVP release
No release SHALL be marked MVP-final (non-pre-release `v0.1.0`) until every checklist step passes and the per-step record is linked from the release notes.

#### Scenario: Checklist step fails
- **WHEN** any step fails
- **THEN** the release stays a pre-release, and the failure is filed as an issue linked from the checklist record
