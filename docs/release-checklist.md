# Orlum MVP Release Checklist

Manual smoke test for a clean Windows 11 machine (physical or VM).

> **Release gate:** No release may be published as MVP-final (non-pre-release `v0.1.0`) until every step below passes on a clean Windows 11 machine and the completed record is linked from the release notes (or a linked GitHub issue). If any step fails, the release remains a pre-release and each failure is filed as an issue linked from the record.

## Prerequisites

- Clean Windows 11 `x86_64` machine or VM with no Visual C++ Redistributable installed and no prior Orlum installation.
- Release assets downloaded from the pre-release tag (e.g. `v0.1.0-alpha.1`): `Orlum-<version>-x64.msi` and `SHA256SUMS.txt`.
- The installer of the release before, for step 6 (skip that step for the first release).
- Claude Code installed (for step 5).
- Supported RGB hardware attached, **or** virtual devices enabled in `%ProgramData%\Orlum\config.toml` (`[virtual]` / `enabled = true`, followed by elevated `orlumd stop` and `orlumd start`) if testing on a VM without physical hardware.

## Steps

### 1. Verify and install

1. Compare the checksum:
   ```pwsh
   Get-FileHash .\Orlum-<version>-x64.msi -Algorithm SHA256
   Get-Content .\SHA256SUMS.txt
   ```
2. Open the installer from a normal (not administrator) account session, choose **Install** and agree to the Windows prompt.
3. **Check:**
   - The last page offers **Open Orlum now**, and the app opens and shows your devices.
   - `C:\Program Files\Orlum` holds `orlum.exe`, `orlumd.exe`, `orlum-bridge.exe`, `LICENSE`, `THIRD-PARTY-LICENSES` and `ui\`.
   - Orlum is in the Start menu, and listed once under Settings > Apps > Installed apps.
   - `sc.exe qc Orlum` shows `C:\Program Files\Orlum\orlumd.exe`, automatic start, account `LocalSystem`.
   - The inbound firewall rule "Orlum (mDNS)" exists (UDP 5353, LocalSubnet, Private/Domain profiles).
   - `orlumd stop` from a normal prompt fails with `permission_denied` (exit `5`).

### 2. `orlum devices` from a new non-elevated prompt

1. Open a **new** standard (non-elevated) terminal.
2. Run:
   ```pwsh
   (Get-Command orlum).Source
   orlum devices
   ```
3. **Check:**
   - `orlum` resolves on `PATH` to `C:\Program Files\Orlum\orlum.exe`.
   - `orlum devices` lists the devices and exits `0` without any elevation prompt.

### 3. Color, `rainbow-wave`, profile save and load

From the normal prompt:

```pwsh
orlum color all blue
orlum effect apply rainbow-wave all
orlum profile save smoke
orlum profile save smoke
orlum color all red
orlum profile load smoke
orlum state
```

**Check:**
- `color all blue` and `effect apply rainbow-wave all` succeed (exit `0`) and visibly update the devices (or state if using virtual devices).
- First `profile save smoke` exits `0`; second `profile save smoke` without `--force` exits `9` (`already_exists`).
- `color all red` updates the devices, and `profile load smoke` restores `rainbow-wave` and sets `active_profile` to `smoke` in `orlum state`.

### 4. Reboot: state restored before login

1. Reboot Windows 11 (`Restart-Computer`).
2. Wait at the Windows sign-in screen **without logging in** and without running any command.
3. **Check:**
   - The `Orlum` service starts automatically at boot and devices display the saved `smoke` state from step 3 at the sign-in screen before any user signs in.
   - After signing in, `orlum daemon status` shows the service running with `mode: service` and `orlum state` shows the restored state.

### 5. Agent control via MCP (`claude mcp add orlum -- orlum mcp`)

1. Register Orlum in Claude Code and restart Claude Code:
   ```pwsh
   claude mcp add orlum -- orlum mcp
   ```
2. Verify Claude Code lists the `orlum` MCP server with **15 tools**: the six lighting tools (`list_devices`, `get_state`, `set_color`, `apply_effect`, `load_profile`, `save_profile`), the two property tools (`get_properties`, `set_property`) and the seven `support_*` tools.
3. Ask Claude Code: *"make all my devices blue"*.
4. Run:
   ```pwsh
   orlum --json daemon status
   ```
5. **Check:**
   - Claude Code invokes `set_color` and all devices turn blue.
   - `daemon status` records the change in `last_changes` with `client` set to `mcp:<claude client name>`.

### 6. Update from the app

1. Remove Orlum, install the release before this one, and save a profile.
2. In the app, open **Settings > Updates** and choose **Check for updates**, then **Update now**.
3. **Check:** Windows asks for permission, the app closes and opens again, **Settings** shows the new version, and the profile is still there. `orlum update` in a terminal then says it is the latest version.

### 7. Remove

1. Settings > Apps > Installed apps > Orlum > **Uninstall**.
2. **Check:**
   - `sc.exe query Orlum` reports that the service does not exist, and the "Orlum (mDNS)" firewall rule is gone.
   - `C:\Program Files\Orlum`, the Start menu entry and the `PATH` entry are gone.
   - `C:\ProgramData\Orlum` is still there.

## Pass/fail record template

Copy this block into the release tracking issue or release notes:

```markdown
### MVP Acceptance Checklist Record

- **Release tag:** `v0.1.0-alpha.1`
- **Date:** YYYY-MM-DD
- **Tester:** @handle
- **Machine / OS:** Windows 11 <version/build> (clean VM / physical)
- **Devices tested:** <hardware list or virtual>
- **Installer SHA-256:** `<64-hex>`

| Step | Description | Result | Notes / Issue |
| --- | --- | --- | --- |
| 1 | Verify the checksum, install; service path under `C:\Program Files\Orlum` | PASS / FAIL | |
| 2 | `orlum devices` from a new non-elevated prompt | PASS / FAIL | |
| 3 | Static color, `rainbow-wave`, profile save and load | PASS / FAIL | |
| 4 | Reboot: state restored before login | PASS / FAIL | |
| 5 | `claude mcp add orlum -- orlum mcp` + blue + attribution | PASS / FAIL | |
| 6 | Update from the release before, from the app | PASS / FAIL | |
| 7 | Remove under Settings > Apps | PASS / FAIL | |

**Gate decision:** Ready for `v0.1.0` / Held as pre-release (see linked issues).
```
