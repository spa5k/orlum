# windows-ui-distribution Specification

## Purpose

Gets the Windows UI built without Visual Studio, into the installer, and onto the
user's machine through the existing `orlumd install`.

## Requirements

### Requirement: CLI-only build
The UI SHALL build and publish with the .NET 11 SDK and the Visual Studio Build Tools
alone: `dotnet build ui/windows/Orlum.sln` and
`dotnet publish ui/windows/Orlum.App -c Release -r win-x64` SHALL produce an
unpackaged, self-contained app (`Orlum.UI.exe`) that runs without a separately
installed .NET or Windows App SDK runtime.

#### Scenario: Publish
- **WHEN** a developer runs the publish command on a machine without the Visual Studio IDE
- **THEN** a folder containing `Orlum.UI.exe` and its runtime files is produced and the exe starts

### Requirement: UI in the release
The release workflow SHALL publish the UI and place it in the installer under `ui/`, next to
`orlum.exe` and `orlumd.exe`.

#### Scenario: Tagged release
- **WHEN** the release workflow runs for a `v*` tag
- **THEN** the installer contains `ui/Orlum.UI.exe`

### Requirement: Install and uninstall of the UI
`orlumd install` SHALL, when a `ui` folder exists next to the running
`orlumd.exe`, copy it to `%ProgramFiles%\Orlum\ui\` (replacing a previous copy
under `--force`) and create the all-users Start Menu shortcut
`%ProgramData%\Microsoft\Windows\Start Menu\Programs\Orlum.lnk` pointing at
`ui\Orlum.UI.exe`. Without a `ui` folder, install SHALL proceed unchanged.
`orlumd uninstall` SHALL remove the shortcut and the `ui` folder.

#### Scenario: Zip with UI
- **WHEN** `orlumd install` runs elevated from an unzipped release containing `ui\`
- **THEN** `%ProgramFiles%\Orlum\ui\Orlum.UI.exe` exists and "Orlum" appears in the Start Menu

#### Scenario: No UI folder
- **WHEN** `orlumd install` runs from a folder without `ui\`
- **THEN** it installs the service as before and creates no shortcut

#### Scenario: Upgrade while the UI is running
- **WHEN** `orlumd install --force` runs while `Orlum.UI.exe` is open and its files are locked
- **THEN** the service upgrade still completes and the command reports a warning that the UI was not replaced

#### Scenario: Uninstall
- **WHEN** `orlumd uninstall` runs elevated
- **THEN** the Start Menu shortcut and `%ProgramFiles%\Orlum\ui\` are removed
