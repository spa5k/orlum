# Spec Delta

## ADDED Requirements

### Requirement: Update command
`orlum update` SHALL look for a newer version in the project's GitHub releases, download its installer, compare it with the SHA-256 GitHub publishes for the file, start Windows Installer with it and return. `--check` SHALL only report. A pre-release SHALL be offered only when the running version is one. It SHALL need no daemon and send nothing about the user or the PC.

#### Scenario: Nothing newer
- **WHEN** the running version is the highest one released
- **THEN** `orlum update` says so, exits 0 and downloads nothing

#### Scenario: Only look
- **WHEN** a newer version exists and the user runs `orlum update --check`
- **THEN** it prints both versions and the release page, exits 0 and downloads nothing

#### Scenario: JSON output
- **WHEN** the user adds `--json`
- **THEN** `data` is `{current, latest, url, installer_started}`, with `latest` and `url` `null` when there is nothing newer

#### Scenario: No checksum
- **WHEN** GitHub gives no SHA-256 for the installer
- **THEN** nothing is downloaded or started, and the command exits 1

#### Scenario: Broken download
- **WHEN** the downloaded file does not match its checksum
- **THEN** the file is deleted, the installer is not started, and the command exits 1

#### Scenario: Test versions
- **WHEN** `0.1.0` is running and the newest release is `0.2.0-alpha.1`
- **THEN** it is not offered

#### Scenario: Too many requests
- **WHEN** GitHub answers 403 or 429
- **THEN** the command fails with `rate_limited` (exit 10)
