# Design

## D1. The MSI places files, `orlumd` does the rest

`orlumd install` already registers the service, the PATH, the firewall rule, the shortcut and the data
folder with its permissions, moves an install under the old name, and undoes its own steps when one
fails. The MSI copies the files to `%ProgramFiles%\Orlum` and runs `orlumd install --force` there as a
deferred action. Writing the same steps in installer tables would give two versions of them.

- Removal runs `orlumd uninstall --keep-files` first; Windows Installer then deletes the files. It does
  not run while an upgrade replaces the old version.
- The folder is fixed: the `LocalSystem` service must run from a folder only administrators can write.
- The package stops the service through its `ServiceControl` table, so Windows Installer does not
  report it as a program in the way.
- Every build is a full upgrade of the one before, also with the same number (`alpha.1`, `alpha.2`).

## D2. WiX 5

WiX is the usual tool for MSI files. From version 6 its binaries come under a separate
paid-maintenance agreement, which nobody accepted for this project, so it stays on 5.0.2 (MS-RL).

## D3. One implementation of updates, in the CLI

- `orlum update` reads the GitHub release list, picks the highest version, downloads the MSI and
  checks it against the SHA-256 GitHub publishes for the file. It refuses a file without one.
- It starts `msiexec /i <file> /passive` as the user. Windows asks for permission.
- The app runs the installed `orlum.exe`, never one from the PATH.
- Not in the service: a `LocalSystem` program that downloads and runs files is a larger risk than a
  permission prompt is a bother.
- The checksum guards against a broken download. It does not prove who built the file; that needs a
  signed installer.

## D4. The app closes and comes back

Windows Installer asks programs in the way to close with `WM_QUERYENDSESSION` and `WM_ENDSESSION`
(`ENDSESSION_CLOSEAPP`). The app registers itself for a restart at the first and exits at the second.
