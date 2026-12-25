# Spec Delta

## RENAMED Requirements

- FROM: `### Requirement: UI in the release zip`
- TO: `### Requirement: UI in the release`

## MODIFIED Requirements

### Requirement: UI in the release
The release workflow SHALL publish the UI and place it in the installer under `ui/`, next to
`orlum.exe` and `orlumd.exe`.

#### Scenario: Tagged release
- **WHEN** the release workflow runs for a `v*` tag
- **THEN** the installer contains `ui/Orlum.UI.exe`
