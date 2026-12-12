# windows-ui-distribution Specification

## Purpose

Gets the Windows UI built without Visual Studio, into the release zip, and onto the
user's machine through the existing `lightsmithd install`.

## Requirements

### Requirement: CLI-only build
The UI SHALL build and publish with the .NET 10 SDK and the Visual Studio Build Tools
alone: `dotnet build ui/windows/Lightsmith.sln` and
`dotnet publish ui/windows/Lightsmith.App -c Release -r win-x64` SHALL produce an
unpackaged, self-contained app (`Lightsmith.UI.exe`) that runs without a separately
installed .NET or Windows App SDK runtime.

#### Scenario: Publish
- **WHEN** a developer runs the publish command on a machine without the Visual Studio IDE
- **THEN** a folder containing `Lightsmith.UI.exe` and its runtime files is produced and the exe starts

### Requirement: UI in the release zip
The release workflow SHALL publish the UI and place it in the zip under `ui/`, next to
`lightsmith.exe` and `lightsmithd.exe`.

#### Scenario: Tagged release
- **WHEN** the release workflow runs for a `v*` tag
- **THEN** the zip contains `ui/Lightsmith.UI.exe`

### Requirement: Install and uninstall of the UI
`lightsmithd install` SHALL, when a `ui` folder exists next to the running
`lightsmithd.exe`, copy it to `%ProgramFiles%\Lightsmith\ui\` (replacing a previous copy
under `--force`) and create the all-users Start Menu shortcut
`%ProgramData%\Microsoft\Windows\Start Menu\Programs\Lightsmith.lnk` pointing at
`ui\Lightsmith.UI.exe`. Without a `ui` folder, install SHALL proceed unchanged.
`lightsmithd uninstall` SHALL remove the shortcut and the `ui` folder.

#### Scenario: Zip with UI
- **WHEN** `lightsmithd install` runs elevated from an unzipped release containing `ui\`
- **THEN** `%ProgramFiles%\Lightsmith\ui\Lightsmith.UI.exe` exists and "Lightsmith" appears in the Start Menu

#### Scenario: No UI folder
- **WHEN** `lightsmithd install` runs from a folder without `ui\`
- **THEN** it installs the service as before and creates no shortcut

#### Scenario: Upgrade while the UI is running
- **WHEN** `lightsmithd install --force` runs while `Lightsmith.UI.exe` is open and its files are locked
- **THEN** the service upgrade still completes and the command reports a warning that the UI was not replaced

#### Scenario: Uninstall
- **WHEN** `lightsmithd uninstall` runs elevated
- **THEN** the Start Menu shortcut and `%ProgramFiles%\Lightsmith\ui\` are removed
