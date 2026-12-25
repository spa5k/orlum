# Orlum MVP Release Checklist

Manual smoke test for a clean Windows 11 machine (physical or VM).

> **Release gate:** No release may be published as MVP-final (non-pre-release `v0.1.0`) until every step below passes on a clean Windows 11 machine and the completed record is linked from the release notes (or a linked GitHub issue). If any step fails, the release remains a pre-release and each failure is filed as an issue linked from the record.

## Prerequisites

- Clean Windows 11 `x86_64` machine or VM with no Visual C++ Redistributable installed and no prior Orlum installation.
- Release assets downloaded from the pre-release tag (e.g. `v0.1.0-alpha.1`): `orlum-<tag>-windows-x64.zip` and `SHA256SUMS.txt`.
- Claude Code installed (for Step 6).
- Supported RGB hardware attached, **or** virtual devices enabled in `%ProgramData%\Orlum\config.toml` (`[virtual]` / `enabled = true`, followed by elevated `orlumd stop` and `orlumd start`) if testing on a VM without physical hardware.

## Steps

### 1. Download, verify, unblock, and unzip anywhere

1. Download `orlum-<tag>-windows-x64.zip` and `SHA256SUMS.txt` into a user-writable folder such as `%USERPROFILE%\Downloads\orlum`.
2. Verify the SHA-256 hash matches `SHA256SUMS.txt`:
   ```pwsh
   Get-FileHash .\orlum-<tag>-windows-x64.zip -Algorithm SHA256
   Get-Content .\SHA256SUMS.txt
   ```
3. Unblock the archive (`Unblock-File .\orlum-<tag>-windows-x64.zip` or Properties → **Unblock**) and unzip it.
4. **Check:**
   - The archive root contains **exactly** `orlum.exe`, `orlumd.exe`, `orlum-bridge.exe`, `LICENSE`, `THIRD-PARTY-LICENSES`, and `README.md`, plus one `ui\` folder holding the Windows app (`ui\Orlum.UI.exe`) and the device catalog (`ui\assets\devices\`).
   - `.\ui\Orlum.UI.exe` starts and shows the Home page (with the service not installed yet it shows the "service not running" state rather than crashing).
   - `.\orlum.exe --version` and `.\orlumd.exe --version` both succeed with no Visual C++ runtime error and print `<binary> <semver> (<short-commit>)`.

### 2. Elevated `orlumd install` and service path verification

1. From a **non-elevated** prompt in the unzip folder, run `.\orlumd.exe install`.
   - **Check:** Fails with `permission_denied` (exit code `5`) and hints to rerun from an elevated terminal.
2. Open a terminal **as Administrator** in the unzip folder and run:
   ```pwsh
   .\orlumd.exe install
   ```
3. **Check:**
   - Exits `0` and prints that the service is installed and running from `C:\Program Files\Orlum`.
   - `orlum.exe`, `orlumd.exe` and `orlum-bridge.exe` exist in `%ProgramFiles%\Orlum`, and the app is at `%ProgramFiles%\Orlum\ui\Orlum.UI.exe` with a Start menu shortcut.
   - The registered service command line points at `%ProgramFiles%\Orlum\orlumd.exe` (not `Downloads`), with start type Automatic and account `LocalSystem`:
     ```pwsh
     sc.exe qc Orlum
     ```
   - The inbound Windows Firewall rule `"Orlum (mDNS)"` exists (UDP 5353, LocalSubnet, Private/Domain profiles).
   - Running `.\orlumd.exe install` a second time without `--force` exits `9` (`already_exists`) with a hint naming `--force`.

### 3. `orlum devices` from a new non-elevated prompt

1. Open a **new** standard (non-elevated) terminal.
2. Run:
   ```pwsh
   (Get-Command orlum).Source
   orlum devices
   ```
3. **Check:**
   - `orlum` resolves on `PATH` to `C:\Program Files\Orlum\orlum.exe`.
   - `orlum devices` lists the devices and exits `0` without any elevation prompt.
   - Deleting the original unzip folder under `Downloads` does not affect the running service or `orlum`.

### 4. Color, `rainbow-wave`, profile save and load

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

### 5. Reboot: state restored before login

1. Reboot Windows 11 (`Restart-Computer`).
2. Wait at the Windows sign-in screen **without logging in** and without running any command.
3. **Check:**
   - The `Orlum` service starts automatically at boot and devices display the saved `smoke` state from Step 4 at the sign-in screen before any user signs in.
   - After signing in, `orlum daemon status` shows the service running with `mode: service` and `orlum state` shows the restored state.

### 6. Agent control via MCP (`claude mcp add orlum -- orlum mcp`)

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

### 7. Elevated `orlumd uninstall`

1. Open an elevated terminal and run:
   ```pwsh
   orlumd uninstall
   ```
2. **Check:**
   - The `Orlum` service is stopped and removed (`sc.exe query Orlum` reports it does not exist).
   - The `"Orlum (mDNS)"` firewall rule is removed.
   - `%ProgramFiles%\Orlum` is deleted (or scheduled for deletion at reboot) and removed from the machine `PATH`.
   - `%ProgramData%\Orlum` is **preserved** (re-install briefly or inspect to verify `--purge` deletes `%ProgramData%\Orlum` when passed).
   - Running `orlum.exe devices` from the unzip copy fails with `daemon_unavailable` (exit `4`).

## Pass/fail record template

Copy this block into the release tracking issue or release notes:

```markdown
### MVP Acceptance Checklist Record

- **Release tag:** `v0.1.0-alpha.1`
- **Date:** YYYY-MM-DD
- **Tester:** @handle
- **Machine / OS:** Windows 11 <version/build> (clean VM / physical)
- **Devices tested:** <hardware list or virtual>
- **Zip SHA-256:** `<64-hex>`

| Step | Description | Result | Notes / Issue |
| --- | --- | --- | --- |
| 1 | Verify checksum, unblock, unzip anywhere, `--version` | PASS / FAIL | |
| 2 | Elevated `orlumd install`; service path under `%ProgramFiles%\Orlum` | PASS / FAIL | |
| 3 | `orlum devices` from new non-elevated prompt | PASS / FAIL | |
| 4 | Static color, `rainbow-wave`, profile save and load | PASS / FAIL | |
| 5 | Reboot: state restored before login | PASS / FAIL | |
| 6 | `claude mcp add orlum -- orlum mcp` + blue + attribution | PASS / FAIL | |
| 7 | Elevated `orlumd uninstall` (and `--purge` check) | PASS / FAIL | |

**Gate decision:** Ready for `v0.1.0` / Held as pre-release (see linked issues).
```
