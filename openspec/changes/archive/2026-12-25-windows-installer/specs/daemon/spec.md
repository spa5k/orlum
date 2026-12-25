# Spec Delta

## ADDED Requirements

### Requirement: Uninstall for the installer
`orlumd uninstall --keep-files` SHALL do everything `orlumd uninstall` does except delete `%ProgramFiles%\Orlum\`, which the installer deletes itself. A missing service SHALL NOT stop it. The flag is hidden from the help text.

#### Scenario: Removal under Settings > Apps
- **WHEN** Windows Installer removes Orlum
- **THEN** the service, the PATH entry, the shortcut and the firewall rule are gone before the files are deleted
