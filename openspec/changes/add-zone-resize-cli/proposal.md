# Proposal

## Why

Addressable (ARGB) headers do not know how many lights are plugged into them. Today the count for the MSI Mystic Light headers comes only from `[hid.msi_mysticlight]` in `config.toml`, edited by hand as Administrator and picked up on a service restart; without it the owner's board reports 0 lights per header and nothing lights up (`add-msi-mysticlight-driver` design D6). The approved UI design showed an editable number box per strip. The owner decided against that (docs/PLAN.md §18d #3): light counts are read-only in the UI, drivers ship sensible defaults, and changing a count is a deliberate CLI action.

## What Changes

- **Per-driver default LED counts.** A resizable zone gets a hard-coded default from its driver when nothing is configured. For `msi_mysticlight` the default is **60** for each of `JAF`, `JARGB 1`, `JARGB 2`, `JARGB 3` (the count used in the live smoke test), so a fresh install lights the board's headers without any configuration.
- **New IPC method `devices.resize_zone {id, zone, led_count | default: true}`**, applied immediately (no restart) and persisted to `config.toml` under a new generic section `[zones."<device-id>"]`.
- **First privileged IPC method.** In service scope the daemon accepts it only from an elevated Administrators client (checked on the pipe client's token); otherwise `permission_denied` with reason `not_elevated`. `lightsmithd run` and `--standalone` allow the current user.
- **New CLI command** `lightsmith zone resize <device> <zone> <count>` and `lightsmith zone resize <device> <zone> --default`.
- **Count precedence:** `[zones."<device-id>"]` > legacy `[hid.msi_mysticlight]` > driver default > controller-reported count.
- **Desired state is refitted** to the new length (static per-LED colour lists are truncated or padded; effects re-render).
- **No UI control and no MCP tool.** The UI shows counts read-only with an info link that names the command (specified in `redesign-windows-ui`). Agents can read counts through `list_devices` and can tell the user the command to run.
- **Docs:** `docs/cli.md`, `docs/protocol.md`, `docs/supported-devices.md` (default counts), `docs/agents.md` (how an agent should answer "only half my strip lights up").

### Out of scope

- Any resize control in the Windows UI or tray, and any MCP tool for it.
- Auto-detecting the number of lights (the hardware cannot report it).
- Renaming zones, giving zones friendly names (that is catalog metadata, `add-device-catalog-assets`), or disabling zones.
- Removing `[hid.msi_mysticlight]`; it keeps working as a fallback.
- General config editing over IPC. Only the `[zones]` tables are written by the daemon.

## Capabilities

### New Capabilities
- `zone-resize`: per-driver default LED counts, the `devices.resize_zone` method with its privilege check and persistence, and the `lightsmith zone resize` command.

### Modified Capabilities
<!-- None. ipc-protocol, cli, daemon and msi-mysticlight-driver are extended through the new zone-resize capability. -->

## Impact

- **`lightsmith-proto`:** `devices.resize_zone` request/response types; `zone_resize` in `daemon.hello` capabilities.
- **`lightsmith-engine`:** handler, client-token elevation check hook, `[zones]` config loader and writer (`toml_edit`, MIT/Apache-2.0, to keep comments), state refit, `device.changed` on success.
- **`lightsmithd`:** passes the pipe client's elevation to the request handler.
- **`lightsmith-drivers`:** `default_led_count` per resizable zone; `msi_mysticlight` defaults to 60.
- **`lightsmith-cli`:** `zone resize` subcommand.
- **Behaviour change for the owner:** with no config, the four Mystic Light headers go from 0 to 60 lights each. An existing `[hid.msi_mysticlight]` entry still wins over the default.
- **Dependencies:** none on other phase 2 changes. `redesign-windows-ui` depends on this one for the read-only counts.
