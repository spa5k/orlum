# Spec Delta

## ADDED Requirements

### Requirement: Updates in Settings
Settings SHALL have an Updates section with the installed version, a button that looks for a newer one or installs it, a link to what is new, and a switch "Check automatically" (on by default). While it is on, the app SHALL look once a day. It SHALL NOT install a version without being asked, and SHALL use `orlum update` of its own installation, never an `orlum.exe` from the PATH.

#### Scenario: A newer version is found
- **WHEN** the daily check finds a newer version
- **THEN** Home shows that it is available, Settings offers "Update now", and nothing is downloaded

#### Scenario: Found while the window is hidden
- **WHEN** the daily check finds a newer version and the app is only in the tray
- **THEN** one notification says so, and no other one for the same version

#### Scenario: Test instance
- **WHEN** the app runs with `ORLUM_INSTANCE` set
- **THEN** it does not look for updates by itself

#### Scenario: Update now
- **WHEN** the person chooses "Update now" and agrees to the Windows prompt
- **THEN** the installer closes the app, installs the new version and opens the app again

#### Scenario: No connection
- **WHEN** GitHub cannot be reached
- **THEN** Settings says so and offers to try again, and no message appears elsewhere

### Requirement: Close for the installer
The app SHALL exit when Windows Installer asks it to close, also when "Keep running in the tray" is on, and SHALL register to be opened again the way it was: with its window, or only in the tray.

#### Scenario: Upgrade while the app is in the tray
- **WHEN** an upgrade replaces the app while it runs in the tray
- **THEN** the app exits, its files are replaced without a restart of the PC, and it runs in the tray again
