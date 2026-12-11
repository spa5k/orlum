# Lightsmith MVP Release Checklist

Manual smoke test for a clean Windows 11 machine (physical or VM).

> **Release gate:** No release may be published as MVP-final (non-pre-release `v0.1.0`) until every step below passes on a clean Windows 11 machine and the completed record is linked from the release notes (or a linked GitHub issue). If any step fails, the release remains a pre-release and each failure is filed as an issue linked from the record.

## Prerequisites

- Clean Windows 11 `x86_64` machine or VM with no Visual C++ Redistributable installed and no prior Lightsmith installation.
- Release assets downloaded from the pre-release tag (e.g. `v0.1.0-rc.1`): `lightsmith-<tag>-windows-x64.zip` and `SHA256SUMS.txt`.
- Claude Code installed (for Step 6).
- Supported RGB hardware attached, **or** virtual devices enabled in `%ProgramData%\Lightsmith\config.toml` (`[virtual]` / `enabled = true`, followed by elevated `lightsmithd stop` and `lightsmithd start`) if testing on a VM without physical hardware.

## Steps

### 1. Download, verify, unblock, and unzip anywhere

1. Download `lightsmith-<tag>-windows-x64.zip` and `SHA256SUMS.txt` into a user-writable folder such as `%USERPROFILE%\Downloads\lightsmith`.
2. Verify the SHA-256 hash matches `SHA256SUMS.txt`:
   ```pwsh
   Get-FileHash .\lightsmith-<tag>-windows-x64.zip -Algorithm SHA256
   Get-Content .\SHA256SUMS.txt
   ```
3. Unblock the archive (`Unblock-File .\lightsmith-<tag>-windows-x64.zip` or Properties → **Unblock**) and unzip it.
4. **Check:**
   - The archive contains **exact** root entries `lightsmith.exe`, `lightsmithd.exe`, `LICENSE`, `THIRD-PARTY-LICENSES`, and `README.md`, with no subdirectories.
   - `.\lightsmith.exe --version` and `.\lightsmithd.exe --version` both succeed with no Visual C++ runtime error and print `<binary> <semver> (<short-commit>)`.

### 2. Elevated `lightsmithd install` and service path verification

1. From a **non-elevated** prompt in the unzip folder, run `.\lightsmithd.exe install`.
   - **Check:** Fails with `permission_denied` (exit code `5`) and hints to rerun from an elevated terminal.
2. Open a terminal **as Administrator** in the unzip folder and run:
   ```pwsh
   .\lightsmithd.exe install
   ```
3. **Check:**
   - Exits `0` and prints that the service is installed and running from `C:\Program Files\Lightsmith`.
   - Both `lightsmith.exe` and `lightsmithd.exe` exist in `%ProgramFiles%\Lightsmith`.
   - The registered service command line points at `%ProgramFiles%\Lightsmith\lightsmithd.exe` (not `Downloads`), with start type Automatic and account `LocalSystem`:
     ```pwsh
     sc.exe qc Lightsmith
     ```
   - The inbound Windows Firewall rule `"Lightsmith (mDNS)"` exists (UDP 5353, LocalSubnet, Private/Domain profiles).
   - Running `.\lightsmithd.exe install` a second time without `--force` exits `9` (`already_exists`) with a hint naming `--force`.

### 3. `lightsmith devices` from a new non-elevated prompt

1. Open a **new** standard (non-elevated) terminal.
2. Run:
   ```pwsh
   (Get-Command lightsmith).Source
   lightsmith devices
   ```
3. **Check:**
   - `lightsmith` resolves on `PATH` to `C:\Program Files\Lightsmith\lightsmith.exe`.
   - `lightsmith devices` lists the devices and exits `0` without any elevation prompt.
   - Deleting the original unzip folder under `Downloads` does not affect the running service or `lightsmith`.

### 4. Color, `rainbow-wave`, profile save and load

From the normal prompt:

```pwsh
lightsmith color all blue
lightsmith effect apply rainbow-wave all
lightsmith profile save smoke
lightsmith profile save smoke
lightsmith color all red
lightsmith profile load smoke
lightsmith state
```

**Check:**
- `color all blue` and `effect apply rainbow-wave all` succeed (exit `0`) and visibly update the devices (or state if using virtual devices).
- First `profile save smoke` exits `0`; second `profile save smoke` without `--force` exits `9` (`already_exists`).
- `color all red` updates the devices, and `profile load smoke` restores `rainbow-wave` and sets `active_profile` to `smoke` in `lightsmith state`.

### 5. Reboot: state restored before login

1. Reboot Windows 11 (`Restart-Computer`).
2. Wait at the Windows sign-in screen **without logging in** and without running any command.
3. **Check:**
   - The `Lightsmith` service starts automatically at boot and devices display the saved `smoke` state from Step 4 at the sign-in screen before any user signs in.
   - After signing in, `lightsmith daemon status` shows the service running with `mode: service` and `lightsmith state` shows the restored state.

### 6. Agent control via MCP (`claude mcp add lightsmith -- lightsmith mcp`)

1. Register Lightsmith in Claude Code and restart Claude Code:
   ```pwsh
   claude mcp add lightsmith -- lightsmith mcp
   ```
2. Verify Claude Code lists the `lightsmith` MCP server with **six tools** (`list_devices`, `get_state`, `set_color`, `apply_effect`, `load_profile`, `save_profile`).
3. Ask Claude Code: *"make all my devices blue"*.
4. Run:
   ```pwsh
   lightsmith --json daemon status
   ```
5. **Check:**
   - Claude Code invokes `set_color` and all devices turn blue.
   - `daemon status` records the change in `last_changes` with `client` set to `mcp:<claude client name>`.

### 7. Elevated `lightsmithd uninstall`

1. Open an elevated terminal and run:
   ```pwsh
   lightsmithd uninstall
   ```
2. **Check:**
   - The `Lightsmith` service is stopped and removed (`sc.exe query Lightsmith` reports it does not exist).
   - The `"Lightsmith (mDNS)"` firewall rule is removed.
   - `%ProgramFiles%\Lightsmith` is deleted (or scheduled for deletion at reboot) and removed from the machine `PATH`.
   - `%ProgramData%\Lightsmith` is **preserved** (re-install briefly or inspect to verify `--purge` deletes `%ProgramData%\Lightsmith` when passed).
   - Running `lightsmith.exe devices` from the unzip copy fails with `daemon_unavailable` (exit `4`).

## Pass/fail record template

Copy this block into the release tracking issue or release notes:

```markdown
### MVP Acceptance Checklist Record

- **Release tag:** `v0.1.0-rc.1`
- **Date:** YYYY-MM-DD
- **Tester:** @handle
- **Machine / OS:** Windows 11 <version/build> (clean VM / physical)
- **Devices tested:** <hardware list or virtual>
- **Zip SHA-256:** `<64-hex>`

| Step | Description | Result | Notes / Issue |
| --- | --- | --- | --- |
| 1 | Verify checksum, unblock, unzip anywhere, `--version` | PASS / FAIL | |
| 2 | Elevated `lightsmithd install`; service path under `%ProgramFiles%\Lightsmith` | PASS / FAIL | |
| 3 | `lightsmith devices` from new non-elevated prompt | PASS / FAIL | |
| 4 | Static color, `rainbow-wave`, profile save and load | PASS / FAIL | |
| 5 | Reboot: state restored before login | PASS / FAIL | |
| 6 | `claude mcp add lightsmith -- lightsmith mcp` + blue + attribution | PASS / FAIL | |
| 7 | Elevated `lightsmithd uninstall` (and `--purge` check) | PASS / FAIL | |

**Gate decision:** Ready for `v0.1.0` / Held as pre-release (see linked issues).
```
