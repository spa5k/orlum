# Orlum for AI Agents

Single reference for AI agents, MCP hosts, and scripts controlling Orlum on Windows 11 and macOS.

## Overview

Orlum exposes two machine-friendly interfaces over the same lighting engine:

- **MCP server (`orlum mcp`)** — a stdio Model Context Protocol server with 15 schema-described tools: eight for lighting and device settings (`list_devices`, `get_state`, `set_color`, `apply_effect`, `load_profile`, `save_profile`, `get_properties`, `set_property`) and seven for [device support](#device-support-tools-and-prompt).
- **JSON CLI (`orlum --json`)** — deterministic JSON envelopes on stdout/stderr with stable exit codes `0`–`10` and zero interactive prompts.

By default, both connect to the `Orlum` Windows service over the local named pipe `\\.\pipe\orlum`, or on macOS to the per-user launchd agent over the Unix socket `~/Library/Application Support/Orlum/orlum.sock`. Talking to the service keeps animated effects running after the agent disconnects, persists state across reboots, and records attribution (`mcp:<client-name>` or `cli:orlum-cli`) in `daemon.status` and `get_state`. Passing `--standalone` runs an embedded in-process engine on machines without the service.

Recommended agent flow:

1. Call `list_devices` (or `orlum --json devices`) first to discover device ids, kinds, zones, statuses, and conflicts.
2. Inspect current lighting and recent attribution with `get_state` (or `orlum --json state`).
3. Apply changes with `set_color`, `apply_effect`, or `load_profile`.
4. Snapshot setups with `save_profile` (confirming with the user before passing `overwrite: true`).

## Agent skills

Orlum carries two skills (`SKILL.md` folders) that teach an agent the commands below without
reading this whole page. They are built into the `orlum` binary, so they match the installed version
and need no download:

| Skill | For |
| --- | --- |
| `orlum` | Lights, profiles, device settings and readings |
| `orlum-add-device` | A device Orlum does not light yet: turn on a driver, write a protocol pack, or record what the vendor app sends |

```pwsh
orlum skill install --agent claude     # %USERPROFILE%\.claude\skills (~/.claude/skills on macOS)
orlum skill install --agent codex      # %USERPROFILE%\.agents\skills (~/.agents/skills on macOS)
orlum skill install --dir <folder>     # any other agent's skills folder
```

Start a new agent session afterwards. The skills work with the MCP server and without it. After
an Orlum update, run the same command with `--force`.

## Quick setup (MCP)

### Claude Code

With Orlum installed (`%ProgramFiles%\Orlum` on `PATH`; on macOS, `orlum` on your `PATH` and the agent installed with `orlumd install`):

```pwsh
claude mcp add orlum -- orlum mcp
```

Restart Claude Code after running this command; it will list the `orlum` server with 15 tools.

On a machine without the `Orlum` Windows service installed, use standalone mode instead:

```pwsh
claude mcp add orlum -- orlum mcp --standalone
```

> Standalone mode takes the `Global\Orlum.HardwareOwner` mutex (on macOS the lock file `~/Library/Application Support/Orlum/orlum.lock`) for the entire session and exits with code `7` (`ownership_conflict`) if the service or another Orlum daemon is running. Effects stop when the standalone MCP process exits.

### Generic MCP client configuration

For Claude Desktop, Cursor, or any other stdio MCP client:

```json
{
  "mcpServers": {
    "orlum": {
      "command": "orlum",
      "args": ["mcp"]
    }
  }
}
```

Add `"--standalone"` to `"args"` only if no Orlum service or daemon is running. If `orlum` is not on the client's `PATH`, set `"command"` to `"C:\\Program Files\\Orlum\\orlum.exe"`, or on macOS to the full path of your `orlum` binary.

### Lifecycle guarantees

- `orlum mcp` connects to the daemon **lazily** on the first tool call: `initialize` and `tools/list` succeed even when the service is stopped.
- **stdout** carries only MCP JSON-RPC frames; all logs and diagnostics go to **stderr**.
- When stdin reaches EOF, the server closes its daemon connection and exits `0`.

## CLI JSON contract

Every `orlum` command supports `--json`.

- **The CLI never prompts and never reads stdin.** Consent-requiring or destructive operations require explicit flags (`--force` or `--yes`).
- **Forward compatibility:** consumers MUST ignore unknown JSON fields and unknown event types in `watch`.

### Success envelope (stdout)

A successful command writes exactly one JSON line to **stdout** and exits `0`:

```json
{"schema":"orlum.v1","ok":true,"data":{...},"warnings":[{"code":"device_skipped","message":"...","hint":"..."}]}
```

`warnings` is an optional array of `{code, message, hint?}` and is omitted when empty. Warnings never change the exit code.

Real output example (`orlum --json --standalone --virtual color kind:keyboard red`):

```json
{"schema":"orlum.v1","ok":true,"data":{"devices":[{"id":"virtual:0000:0002:kbd0","outcome":"applied"}]}}
```

### Failure envelope (stderr)

A failed command writes nothing to stdout and exactly one JSON line to **stderr**:

```json
{"schema":"orlum.v1","ok":false,"error":{"code":"not_found","message":"selector 'name:*Missing*' matched no device","hint":"Run `orlum devices` to list device ids, kinds, names and zones."}}
```

`hint` is a recovery hint string (or `null` when none applies). CLI argument syntax errors (missing argument, unknown flag, malformed `--param`) use error code `usage` (exit `2`).

### Per-device mutation outcomes

Every `state.*` mutation (`color`, `mode`, `off`, `effect apply`) and `profile load` returns `data.devices: [{id, outcome, code?, message?}]` with `outcome` one of:

| Outcome | Meaning |
| --- | --- |
| `applied` | Change written (or accepted with `--no-wait`) |
| `deferred` | Desired state recorded; device is `busy`, `offline`, `opening`, or in `error` and will receive it once available |
| `skipped` | Unsupported under a broad selector (`all`, `kind:`, `name:`); also emitted as a `device_skipped` warning in CLI mode |
| `absent` | Listed in a loaded profile but not currently connected |
| `failed` | Write failed (carries `code`, e.g. `device_io` or `permission_denied`) |

Exit rule: for `color`, `mode`, `off`, and `effect apply`, the exit code is `0` if at least one device is `applied` or `deferred`, otherwise the first failure's code. For `profile load`, the exit code is `0` unless a device is `failed`.

`orlum watch` emits NDJSON on stdout, one flushed line per event:

```json
{"schema":"orlum.v1","event":"state.changed","data":{"id":"virtual:0000:0002:kbd0","source":{"kind":"static","colors":["#ff0000"]},"brightness":1.0}}
```

## Exit codes and error codes

IPC, CLI, and MCP share one error-code table. MCP tool calls do not define MCP-only error codes; every tool failure returns `isError: true` with text JSON `{"ok":false,"error":{"code","message","hint"}}` (plus optional `reason` such as `"untrusted_server"`, or `retry_after_ms` on `rate_limited`). MCP protocol errors (`ErrorData`) are reserved for unknown tools and schema validation failures.

| Error code | Exit code | Meaning |
| --- | --- | --- |
| *(success)* | `0` | Command succeeded |
| `internal` | `1` | Unexpected internal error |
| `invalid_params` | `2` | Invalid argument, selector, color, brightness, or parameter value |
| `usage` | `2` | CLI argument syntax error (maps to `invalid_params` in MCP) |
| `not_found` | `3` | Unknown device, mode, effect, or profile, or selector matched nothing |
| `daemon_unavailable` | `4` | Service/daemon not running, pipe or socket busy, or request timed out |
| `permission_denied` | `5` | Access denied, command not elevated, or untrusted pipe or socket server (`untrusted_server`) |
| `device_io` | `6` | Hardware I/O failure reading or writing a device |
| `ownership_conflict` | `7` | Another Orlum process owns `Global\Orlum.HardwareOwner` (macOS: `orlum.lock`) |
| `unsupported` | `8` | Operation unsupported by the target device, daemon capability, or build |
| `already_exists` | `9` | Profile already exists without `--force`/`overwrite: true`, or service or launchd agent already installed |
| `rate_limited` | `10` | Per-session MCP lighting change rate limit exceeded (10 calls/s, burst 10) |

## Selectors

Selectors are resolved exclusively by the engine. Multiple terms may be combined as a comma-separated union (deduplicated in device-id order).

| Form | Meaning | Example |
| --- | --- | --- |
| `all` | Every connected device | `all` |
| `<bus>:<vid4>:<pid4>:<discriminator>` | Exact device id from `devices` / `list_devices` | `virtual:0000:0002:kbd0` |
| `kind:<kind>` | Every device of a kind | `kind:keyboard` |
| `name:<glob>` | Anchored, case-insensitive glob (`*` = any chars, `?` = one char) | `name:*Keyboard*` |
| `zone:<device-id>/<zone-name>` | One zone of one device (case-insensitive zone name) | `zone:virtual:0000:0004:mouse0/Logo` |
| `led:<device-id>/<zone-name>/<led-name>` | One light, such as one key (case-insensitive; names from `orlum info`; quote names with `/`, `,` or quotes; `color` only) | `led:virtual:0000:0002:kbd0/Keys/W` |
| `<sel1>, <sel2>` | Comma-separated union | `kind:keyboard, kind:mouse` |

### Valid `kind:` values

`motherboard`, `dram`, `gpu`, `keyboard`, `mouse`, `mousepad`, `headset`, `cooler`, `fan_hub`, `led_strip`, `light`, `speaker`, `microphone`, `system`, `other`.

### Matching and quoting rules

- **`name:<glob>`** is anchored to the full device name and matches **case-insensitively** (`*` matches zero or more characters; `?` matches one character).
- **Quoting:** values containing commas, double quotes, backslashes, or leading/trailing whitespace must be wrapped in double quotes using `\"` and `\\` escapes, for example `name:"K70 RGB, MK.2"`.
- **`zone:` scope:** `color` and `set_color` accept `zone:` selectors. Whole-device operations (`mode`, `off`, `effect apply`, `apply_effect`) reject `zone:` selectors with `invalid_params`.
- **Explicit vs broad selectors:** exact device ids and `zone:` selectors are *explicit* (an unsupported operation fails the whole call with `unsupported`). `all`, `kind:`, and `name:` are *broad* (unsupported devices report `skipped`, failing with `unsupported` only if every matched device is skipped).

### Valid and invalid selector examples

| Selector | Expected result (against default virtual devices) |
| --- | --- |
| `all` | Valid — matches all devices |
| `virtual:0000:0002:kbd0` | Valid — matches the virtual keyboard by exact id |
| `kind:keyboard` | Valid — matches all keyboards |
| `name:*keyboard*` | Valid — case-insensitive glob match |
| `zone:virtual:0000:0004:mouse0/Logo` | Valid — targets the `Logo` zone on `mouse0` |
| `kind:keyboard, kind:mouse` | Valid — union of keyboards and mice |
| `keyboard` | **Invalid** → `invalid_params` (exit `2`); hint suggests `kind:keyboard` |
| `kind:toaster` | **Invalid** → `invalid_params` (exit `2`); unknown device kind |
| `zone:virtual:0000:0002:kbd0` | **Invalid** → `invalid_params` (exit `2`); missing `/<zone-name>` |
| `name:*Trident*` | **No match** → `not_found` (exit `3`); call `list_devices` / `orlum devices` |
| `kind:gpu` | **No match** (when no GPU is present) → `not_found` (exit `3`) |

## Colors

Accepted color input forms (case-insensitive; transparency is rejected):

| Form | Example | Normalized `#rrggbb` |
| --- | --- | --- |
| `#rgb` (3-digit hex with `#`) | `#f80` | `#ff8800` |
| `#rrggbb` (6-digit hex with `#`) | `#ff8800` | `#ff8800` |
| `rrggbb` (bare 6-digit hex) | `ff8800` | `#ff8800` |
| `rgb(r, g, b)` or `rgb(r% g% b%)` | `rgb(255, 136, 0)` | `#ff8800` |
| `hsl(h, s%, l%)` | `hsl(32, 100%, 50%)` | `#ff8800` |
| CSS named colors | `red`, `teal`, `rebeccapurple` | `#ff0000`, `#008080`, `#663399` |
| `off` | `off` | `#000000` |
| Kelvin (`1000k`–`40000k`) | `2700k`, `6500k` | `#ffa757`, `#fffefa` |

- Bare 3-digit hex (`f80`), out-of-range RGB channels, out-of-range Kelvin (`500k`), `transparent`, and `rgba()`/`hsla()` with alpha `< 1` fail with `invalid_params` (exit `2`).
- **`brightness`** is an optional number in `0.0`–`1.0`, applied in linear light before quantizing to the device's output format (`rgb` or `rgbw`). Values outside `0.0`–`1.0` fail with `invalid_params`.
- **Effect color parameters** in `apply_effect` accept `#rrggbb` strings (and `color_list` takes a JSON array of `#rrggbb` strings in MCP, or comma-separated values in CLI `--param colors=#ff0000,#0000ff`).

## MCP tools

These are the eight lighting and property tools; the seven `support_*` tools are [further down](#device-support-tools-and-prompt). Every tool input schema rejects unknown properties (`additionalProperties: false` → MCP protocol error). Every successful result provides both `structuredContent` (matching `outputSchema`) and a JSON text mirror in `content`. Tool errors return `isError: true` with JSON text `{"ok":false,"error":{"code","message","hint"}}` and no `structuredContent`.

| Tool | Title | `readOnlyHint` | `destructiveHint` | `idempotentHint` | `openWorldHint` |
| --- | --- | --- | --- | --- | --- |
| `list_devices` | List lighting devices | `true` | — | — | `false` |
| `get_state` | Get lighting state | `true` | — | — | `false` |
| `set_color` | Set a static color | `false` | `false` | `true` | `false` |
| `apply_effect` | Apply a lighting effect | `false` | `false` | `true` | `false` |
| `load_profile` | Load a lighting profile | `false` | `false` | `true` | `false` |
| `save_profile` | Save a lighting profile | `false` | `true` | `false` | `false` |
| `get_properties` | Read device properties | `true` | — | — | `false` |
| `set_property` | Change a device property | `false` | `false` | `true` | `false` |

### `list_devices`

Discover known devices, zones, capabilities, statuses, and active conflicts.

- **Inputs:**
  - `selector` *(string, optional, default `"all"`)* — filter returned devices.
- **Output:**
  - `devices`: array of `{id, name, vendor, kind, status, hint?, led_count, zones: [{name, led_count}], capabilities, properties: [{id, label, access}]}`.
  - `conflicts`: array of `{kind, name, detail}` (running vendor RGB software or Windows Dynamic Lighting; empty if `diagnostics.conflicts` is unavailable).
  - If `devices` is empty, an extra text note explains that the user may need to connect hardware or resolve reported `conflicts`.

### `get_state`

Read current desired lighting state and change attribution without modifying any device.

- **Inputs:**
  - `selector` *(string, optional, default `"all"`)* — filter returned devices.
- **Output:**
  - `devices`: array of `{id, source, brightness, status, last_change}` where `source` is `kind`-tagged (`static`, `hardware_mode`, `effect`, `off`, `external`) or `null` when unmanaged, and `last_change` is `{client, method, at}` (e.g. `client: "mcp:claude-code"`) or `null`.
  - `active_profile`: loaded profile name or `null` (cleared by any later `set_color`/`apply_effect`/state mutation).

### `set_color`

Set matched devices or zones to one static color (stops any running effect on targeted devices). Subject to the shared 10 calls/s session rate limit.

- **Inputs:**
  - `selector` *(string, required)* — target devices or zones.
  - `color` *(string, required)* — any accepted color form.
  - `brightness` *(number `0.0`–`1.0`, optional)* — desired-state brightness.
- **Output:**
  - `devices`: per-device mutation outcomes `[{id, outcome, code?, message?}]`.
  - `color`: normalized `#rrggbb` string (before brightness scaling).
  - `brightness`: brightness value sent, or `null`.

### `apply_effect`

Run a built-in software lighting effect on devices supporting Direct mode (devices without Direct mode are `skipped` under broad selectors). Subject to the shared 10 calls/s session rate limit.

- **Inputs:**
  - `effect` *(string, required)* — an effect id from the table below.
  - `selector` *(string, optional, default `"all"`)* — whole-device target selector.
  - `params` *(object, optional)* — parameter overrides by key (omitted keys take defaults).
  - `brightness` *(number `0.0`–`1.0`, optional)* — desired-state brightness.
- **Output:**
  - `devices`: per-device mutation outcomes `[{id, outcome, code?, message?}]`.
  - `effect`: applied effect id.
  - `params`: effective parameter map with defaults filled in.

Built-in effects:

| Effect id | Parameter | Type | Range / Values | Default |
| --- | --- | --- | --- | --- |
| `static` | `color` | color | `#rrggbb` | `"#ffffff"` |
| `breathing` | `color` | color | `#rrggbb` | `"#ffffff"` |
| | `period_s` | number | `0.5`–`30`, step `0.1` (s) | `4.0` |
| | `min_level` | number | `0`–`1`, step `0.01` | `0.0` |
| `spectrum-cycle` | `period_s` | number | `1`–`120`, step `0.5` (s) | `10.0` |
| `rainbow-wave` | `period_s` | number | `0.5`–`60`, step `0.1` (s) | `5.0` |
| | `wavelength` | number | `0.1`–`4`, step `0.05` | `1.0` |
| | `direction` | enum | `left`, `right`, `up`, `down` | `"right"` |
| `gradient` | `colors` | color_list | 2–8 `#rrggbb` colors | `["#ff0000", "#0000ff"]` |
| | `direction` | enum | `horizontal`, `vertical` | `"horizontal"` |
| | `speed` | number | `0`–`2`, step `0.05` (cycles/s) | `0.0` |
| `color-fade` | `colors` | color_list | 2–8 `#rrggbb` colors | `["#ff0055", "#7a00ff", "#00c8ff"]` |
| | `period_s` | number | `0.5`–`60`, step `0.1` (s) | `4.0` |
| `heartbeat` | `color` | color | `#rrggbb` | `"#ff1e3c"` |
| | `period_s` | number | `0.8`–`10`, step `0.1` (s) | `1.4` |
| | `min_level` | number | `0`–`1`, step `0.01` | `0.08` |
| `candle` | `color` | color | `#rrggbb` | `"#ff8a2b"` |
| | `period_s` | number | `1`–`20`, step `0.1` (s) | `3.0` |
| | `min_level` | number | `0`–`1`, step `0.01` | `0.35` |
| `fire` | `colors` | color_list | 2–8 `#rrggbb` colors | `["#ff1500", "#ff6a00", "#ffc23a"]` |
| | `period_s` | number | `0.5`–`10`, step `0.1` (s) | `1.5` |
| | `height` | number | `0.1`–`1`, step `0.05` | `0.7` |
| `aurora` | `colors` | color_list | 2–8 `#rrggbb` colors | `["#00ff87", "#00c3ff", "#7a00ff"]` |
| | `period_s` | number | `2`–`120`, step `0.5` (s) | `12.0` |
| `rain` | `color` | color | `#rrggbb` | `"#4aa8ff"` |
| | `background` | color | `#rrggbb` | `"#000818"` |
| | `period_s` | number | `1`–`10`, step `0.1` (s) | `1.6` |
| | `density` | number | `0.05`–`1`, step `0.05` | `0.5` |
| `twinkle` | `color` | color | `#rrggbb` | `"#ffffff"` |
| | `background` | color | `#rrggbb` | `"#020828"` |
| | `period_s` | number | `0.5`–`20`, step `0.1` (s) | `3.0` |
| | `density` | number | `0.05`–`1`, step `0.05` | `0.35` |
| `ripple` | `color` | color | `#rrggbb` | `"#00b7ff"` |
| | `background` | color | `#rrggbb` | `"#000a1e"` |
| | `period_s` | number | `0.5`–`20`, step `0.1` (s) | `2.5` |
| | `width` | number | `0.1`–`1`, step `0.05` | `0.35` |
| `comet` | `color` | color | `#rrggbb` | `"#00c8ff"` |
| | `background` | color | `#rrggbb` | `"#000000"` |
| | `period_s` | number | `0.5`–`30`, step `0.1` (s) | `2.5` |
| | `tail` | number | `0.1`–`1`, step `0.05` | `0.4` |
| | `direction` | enum | `left`, `right`, `up`, `down` | `"right"` |
| `scanner` | `color` | color | `#rrggbb` | `"#ff1414"` |
| | `background` | color | `#rrggbb` | `"#000000"` |
| | `period_s` | number | `1`–`30`, step `0.1` (s) | `3.0` |
| | `width` | number | `0.05`–`1`, step `0.05` | `0.25` |
| | `direction` | enum | `horizontal`, `vertical` | `"horizontal"` |
| `stripes` | `colors` | color_list | 2–8 `#rrggbb` colors | `["#ff0000", "#ffffff"]` |
| | `period_s` | number | `0.5`–`30`, step `0.1` (s) | `2.0` |
| | `width` | number | `0.05`–`1`, step `0.05` | `0.25` |
| | `direction` | enum | `left`, `right`, `up`, `down` | `"right"` |
| `color-wipe` | `colors` | color_list | 2–8 `#rrggbb` colors | `["#ff0055", "#00c8ff", "#ffb000"]` |
| | `period_s` | number | `0.5`–`30`, step `0.1` (s) | `2.0` |
| | `direction` | enum | `left`, `right`, `up`, `down` | `"right"` |
| `confetti` | `colors` | color_list | 2–8 `#rrggbb` colors | `["#ff2d55", "#ffcc00", "#34c759", "#0a84ff", "#af52de"]` |
| | `period_s` | number | `0.5`–`20`, step `0.1` (s) | `1.5` |
| | `density` | number | `0.05`–`1`, step `0.05` | `0.6` |

### `load_profile`

Apply a saved lighting profile by name.

- **Inputs:**
  - `name` *(string, required)* — profile name or display name.
- **Output:**
  - `name`: the name you gave.
  - `devices`: per-device mutation outcomes `[{id, outcome, code?, message?}]` (disconnected devices are `absent`).
  - If `name` does not exist, fails with `not_found` and a hint listing existing profile names.

### `save_profile`

Snapshot the current desired lighting state of all devices into a named profile.

- **Inputs:**
  - `name` *(string, required)* — 1–64 chars from `a-z`, `0-9`, `-`, `_`, starting with a letter or digit.
  - `overwrite` *(boolean, optional, default `false`)* — always sent explicitly; if `false` and the profile exists, fails with `already_exists`. Only pass `true` after confirming with the user.
- **Output:**
  - `name`: normalized profile name.
  - `overwritten`: `true` if an existing profile was replaced, `false` if newly created.

### `get_properties`

Read device properties that are not lighting (battery, connection, DPI, polling rate, button
mapping, audio, microphone, temperatures, loads, fan speeds). Never changes a device.

- **Inputs:**
  - `selector` *(string, optional, default `"all"`)*.
  - `ids` *(array of strings, optional)* — property ids to read; default every property.
- **Output:** `devices`: array of `{id, values: {<property id>: value}, unavailable: [ids]}`.
- `list_devices` reports each device's property ids, labels and access.

### `set_property`

Change one property on the matched devices. Subject to the same 10 changes/s session limit as
`set_color` and `apply_effect`.

- **Inputs:**
  - `selector` *(string, required)*.
  - `property` *(string, required)* — a property id with access `read_write`.
  - `value` *(boolean, number or string, required)* — must match the property's type, range,
    step or options.
- **Output:** `devices` (per-device outcomes), `property`, `value`.
- Out-of-range or wrong-type values fail with `invalid_params` (`reason: "out_of_range"`) and a
  hint stating what the property accepts; read-only properties fail with `reason: "read_only"`.
  A mouse always keeps at least one button mapped to `click`.

Well-known property ids:

| Group | Ids |
| --- | --- |
| battery | `battery.level` (percent), `battery.charging` |
| connection | `connection.type`, `connection.link` |
| pointer | `pointer.dpi`, `pointer.polling_rate_hz` |
| buttons | `buttons.<n>.action` (`click`, `right_click`, `middle_click`, `back`, `forward`, `dpi_cycle`, `none`) |
| audio | `audio.sidetone`, `audio.sidetone_level`, `audio.eq_preset`, `audio.eq.band<n>` (dB) |
| microphone | `mic.gain`, `mic.mute`, `mic.monitor` |
| sensors | `temp.<name>` (°C, e.g. `temp.cpu`, `temp.gpu`), `load.<name>` (percent, e.g. `load.cpu`, `load.memory`, `load.gpu`) |
| fans | `fan.<n>.rpm`, `fan.<n>.duty` (percent) |
| power | `power.auto_off_minutes` |

Devices with properties but no lights (kind `system`, or a GPU seen only through its sensors)
are not lighting targets: `set_color` and `apply_effect` leave them out of broad selectors and
fail with `unsupported` for their exact id.

## Examples

Each example shows both the CLI form and the MCP tool-call form.

### 1. List devices

**CLI:**

```pwsh
orlum --json devices
```

```json
{
  "schema": "orlum.v1",
  "ok": true,
  "data": {
    "devices": [
      {
        "id": "virtual:0000:0002:kbd0",
        "kind": "keyboard",
        "vendor": "Orlum",
        "name": "Virtual Keyboard",
        "location": "virtual:0000:0002:kbd0",
        "serial": "kbd0",
        "status": "ok",
        "hint": null,
        "zones": [{"name": "Keys", "shape": "matrix", "led_count": 104, "resizable": null}],
        "modes": ["Direct", "Static", "Breathing", "Rainbow", "Wave"],
        "caps": {"direct": true, "per_led": true, "hardware_modes": true, "hardware_brightness": false, "resizable_zones": false, "save_to_flash": true, "output_format": "rgb"},
        "min_frame_interval_ms": 16,
        "keepalive_interval_ms": null
      }
    ]
  }
}
```

**MCP (`list_devices`):**

```json
// Tool call: list_devices
{}
```

```json
// structuredContent
{
  "devices": [
    {
      "id": "virtual:0000:0002:kbd0",
      "name": "Virtual Keyboard",
      "vendor": "Orlum",
      "kind": "keyboard",
      "status": "ok",
      "led_count": 104,
      "zones": [{"name": "Keys", "led_count": 104}],
      "capabilities": {"direct": true, "per_led": true, "hardware_modes": true, "hardware_brightness": false, "resizable_zones": false, "save_to_flash": true, "output_format": "rgb"}
    }
  ],
  "conflicts": []
}
```

### 2. Set all devices to a color

**CLI:**

```pwsh
orlum --json color all 2700k --brightness 0.5
```

```json
{
  "schema": "orlum.v1",
  "ok": true,
  "data": {
    "devices": [
      {"id": "virtual:0000:0001:strip0", "outcome": "applied"},
      {"id": "virtual:0000:0002:kbd0", "outcome": "applied"}
    ]
  }
}
```

**MCP (`set_color`):**

```json
// Tool call: set_color
{"selector": "all", "color": "2700k", "brightness": 0.5}
```

```json
// structuredContent
{
  "devices": [
    {"id": "virtual:0000:0001:strip0", "outcome": "applied"},
    {"id": "virtual:0000:0002:kbd0", "outcome": "applied"}
  ],
  "color": "#ffa757",
  "brightness": 0.5
}
```

### 3. Color one device kind

**CLI:**

```pwsh
orlum --json color kind:keyboard "#ff0080"
```

```json
{
  "schema": "orlum.v1",
  "ok": true,
  "data": {
    "devices": [
      {"id": "virtual:0000:0002:kbd0", "outcome": "applied"}
    ]
  }
}
```

**MCP (`set_color`):**

```json
// Tool call: set_color
{"selector": "kind:keyboard", "color": "#ff0080"}
```

```json
// structuredContent
{
  "devices": [
    {"id": "virtual:0000:0002:kbd0", "outcome": "applied"}
  ],
  "color": "#ff0080",
  "brightness": null
}
```

### 4. Run `rainbow-wave`

**CLI:**

```pwsh
orlum --json effect apply rainbow-wave all --param period_s=4 --param direction=right
```

```json
{
  "schema": "orlum.v1",
  "ok": true,
  "data": {
    "devices": [
      {"id": "virtual:0000:0001:strip0", "outcome": "applied"},
      {"id": "virtual:0000:0002:kbd0", "outcome": "applied"}
    ]
  }
}
```

**MCP (`apply_effect`):**

```json
// Tool call: apply_effect
{
  "effect": "rainbow-wave",
  "selector": "all",
  "params": {"period_s": 4, "direction": "right"}
}
```

```json
// structuredContent
{
  "devices": [
    {"id": "virtual:0000:0001:strip0", "outcome": "applied"},
    {"id": "virtual:0000:0002:kbd0", "outcome": "applied"}
  ],
  "effect": "rainbow-wave",
  "params": {"direction": "right", "period_s": 4.0, "wavelength": 1.0}
}
```

### 5. Save a profile safely (handling `already_exists`)

First attempt omits `--force` / `overwrite` so an existing profile is never silently clobbered.

**CLI:**

```pwsh
orlum --json profile save gaming
```

Stderr (exit `9`):

```json
{
  "schema": "orlum.v1",
  "ok": false,
  "error": {
    "code": "already_exists",
    "message": "profile 'gaming' already exists",
    "hint": "Pick another name, or replace it: `--force` in the CLI, `overwrite: true` over IPC and MCP."
  }
}
```

After the user confirms overwriting `gaming`:

```pwsh
orlum --json profile save gaming --force
```

```json
{"schema":"orlum.v1","ok":true,"data":{"name":"gaming","overwritten":true}}
```

**MCP (`save_profile`):**

```json
// Tool call: save_profile
{"name": "gaming"}
```

Tool error (`isError: true`):

```json
{
  "ok": false,
  "error": {
    "code": "already_exists",
    "message": "profile 'gaming' already exists",
    "hint": "A profile with this name already exists. Retry with `overwrite: true` only if the user agreed to replace it, otherwise pick another name."
  }
}
```

After the user confirms:

```json
// Tool call: save_profile
{"name": "gaming", "overwrite": true}
```

```json
// structuredContent
{"name": "gaming", "overwritten": true}
```

### 6. Recover from `daemon_unavailable`

**CLI:**

```pwsh
orlum --json state
```

Stderr (exit `4`):

```json
{
  "schema": "orlum.v1",
  "ok": false,
  "error": {
    "code": "daemon_unavailable",
    "message": "the Orlum daemon is not running (no pipe \\\\.\\pipe\\orlum)",
    "hint": "run `orlumd start` from an elevated prompt, or add `--standalone` to run without the daemon"
  }
}
```

**MCP (`get_state`):**

```json
// Tool call: get_state
{}
```

Tool error (`isError: true`):

```json
{
  "ok": false,
  "error": {
    "code": "daemon_unavailable",
    "message": "the Orlum daemon is not running (no pipe \\\\.\\pipe\\orlum)",
    "hint": "The Orlum service is not running. Ask the user to start it with `orlumd start` or install it with `orlumd install` (both from an elevated prompt), or to run `orlum mcp --standalone` on a machine without the service. Developers can run `orlumd run`."
  }
}
```

**Recovery:** ask the user to run `orlumd start` (or `orlumd install` if not yet installed) from an elevated terminal, or run `orlumd run` during development, or switch to `--standalone` (`orlum mcp --standalone`) on a machine without the service. On macOS the messages name the socket instead of the pipe, and `orlumd start` / `orlumd install` need no elevation. In MCP mode, the server stays alive and reconnects automatically on the next tool call once the service is up.

### 7. Handle `rate_limited`

`set_color` and `apply_effect` share a per-session token bucket of 10 calls/s (burst 10). Calling an 11th lighting change within one second is rejected locally without contacting the daemon. Read-only (`list_devices`, `get_state`) and profile tools are never rate-limited.

**MCP (`set_color`, 11th rapid call):**

```json
// Tool error (isError: true)
{
  "ok": false,
  "error": {
    "code": "rate_limited",
    "message": "too many lighting changes in this MCP session (limit: 10 per second)",
    "hint": "Retry after 100 ms (retry_after_ms: 100). Batch targets into one call with a comma-separated selector, e.g. `kind:keyboard, kind:mouse`.",
    "retry_after_ms": 100
  }
}
```

Wait at least `retry_after_ms`, and batch multiple targets into a single call with a comma-separated selector:

```json
// Tool call: set_color
{"selector": "kind:keyboard, kind:mouse", "color": "blue"}
```

**CLI:** the CLI maps `rate_limited` to exit code `10` if ever returned by a server. Batch multiple targets in one command with a quoted comma-separated selector:

```pwsh
orlum --json color "kind:keyboard, kind:mouse" blue
```

## Limits and policy

- **Advisory, not a security boundary.** Client names (`clientInfo.name`, sanitized to at most 64 characters with control characters stripped, or `unknown` if omitted), change attribution (`mcp:<client-name>` in `daemon.status` `last_changes` and `get_state` `last_change`), and the per-session rate limit (10 calls/s, burst 10, shared by `set_color`, `apply_effect` and `set_property`) are **advisory only**.
- **Access model.** Access to the `Orlum` service is governed by the Windows named pipe DACL (`SYSTEM` and `Administrators` full access, `Interactive Users` read/write; owner-only in `orlumd run`). Any interactive user on the machine can reach the service directly through `orlum`. On macOS the socket is `0600` in a `0700` folder and the daemon accepts only its own user. `orlum mcp` grants no capabilities beyond what `orlum` already has for that user. No MCP tool requires elevation.
- **User responsibility.** If a user points their agent at Orlum, what the agent does is up to them. Agents should confirm with the user before overwriting an existing profile (`save_profile` with `overwrite: true`).
- **No per-LED streaming.** Single lights can be set to a static colour with `led:<device-id>/<zone-name>/<led-name>`, but there is no per-LED animation stream.

### Deferred past the MVP

The following features are intentionally out of scope for the MVP and are not available yet:

- Undo / undo stack
- MCP resources and MCP prompts (and additional tools such as `describe_layout`, `set_leds`, `set_mode`, `list_effects`, `set_effect_param`, `list_profiles`, `delete_profile`, `undo`, `rescan`)
- `orlum schema`
- `[agents]` policy configuration in `config.toml`
- Streamable-HTTP (or any non-stdio) MCP transport

## Profiles from a shell

A profile is a saved look for the lights. Besides its `name` (`a-z 0-9 - _`) it can have a display
name ("Movie night"), an icon and an order. `load_profile` takes either name; a name wins over
another profile's display name, and two profiles with the same display name are an error that lists
their names. Some things have no MCP tool:

```sh
orlum --json profile list                          # names, display names, colors
orlum --json profile add                           # the ready-made profiles
orlum --json profile add fireplace ocean           # add some; the lights do not change
orlum --json profile edit <name> --display-name "..." --icon <id> --order <n>
```

Older versions called a profile a **scene**; `orlum scene ...` still works. A user who says
"scene" means a profile.

## Wrong number of lights on a strip (zone resize)

Addressable headers and strips do not report how many lights are connected, so drivers use a
default (60 per MSI Mystic Light header). Symptoms of a wrong count: only part of a strip
lights up, or an effect looks compressed or cut off. `list_devices` reports each zone's
`led_count` and `resizable` range, so compare it with what the user describes.

There is **no MCP tool** to change a count, on purpose: the change is rare, persistent and
machine-wide, and against the Windows service it needs an elevated terminal (on macOS a normal
terminal). Give the user the command to run themselves, on Windows from an elevated terminal (Run
as administrator):

```sh
orlum zone resize <device-id> "<zone>" <count>
orlum zone resize <device-id> "<zone>" --default   # back to the driver default
```

A non-elevated call against the service fails with `permission_denied`, reason
`not_elevated` (exit 5). The new count applies immediately and is saved in `config.toml`.

## Switch a driver or add a device

Experimental drivers are on by default; their devices carry `"experimental": true`.
`orlum driver disable|enable <name>` switches a driver off and on, and `orlum pack try <file>` runs a
protocol pack for ten minutes. Both work without a restart. There is **no MCP tool** for them, on
purpose: they let untested code talk to hardware, and against the Windows service they need an
elevated terminal (on macOS a normal one). Give the user the command. The `orlum-add-device` skill (`orlum skill install`)
has the whole path; the commands are in [cli.md](cli.md#drivers-and-protocol-packs).

## Troubleshooting

- **Service not running (`daemon_unavailable`, exit `4`):** Run `orlum daemon status` to check connectivity. Ask the user to start the service (`orlumd start`) or install it (`orlumd install`) from an elevated prompt. If no service is installed, use `--standalone` (`orlum mcp --standalone`), or `orlumd run` for foreground development. Requests time out after 5 seconds (`reason: "timeout"`). On macOS: `orlumd start`, or `orlumd install` if the launchd agent is not installed, in a normal terminal.
- **Untrusted pipe server (`permission_denied`, `reason: "untrusted_server"`, exit `5`):** Before writing any data to `\\.\pipe\orlum`, `orlum-client` verifies via `GetNamedPipeServerProcessId` that the server runs as `LocalSystem` (or matches the running `Orlum` service PID) or as the current user. If another process squats the pipe, nothing is sent and both CLI and MCP fail with `untrusted_server`. Check for a rogue process holding the pipe and reinstall the service with `orlumd install --force` from an elevated prompt. On macOS the client compares the socket server's user id with its own (root is also accepted); a server of another user is refused the same way.
- **Non-elevated install (`permission_denied`, `reason: "not_elevated"`, exit `5`):** `orlumd install`, `uninstall`, `start`, and `stop` require Administrator privileges. Reopen the terminal as Administrator and re-run. Everyday `orlum` and `orlum mcp` calls do not require elevation. On macOS none of these commands needs elevation.
- **Hardware ownership conflict (`ownership_conflict`, exit `7`):** Only one Orlum process can hold `Global\Orlum.HardwareOwner`. If `orlum --standalone`, `orlum mcp --standalone`, or `orlumd run` exits `7`, drop `--standalone` to talk to the running service, or stop the other Orlum instance. On macOS the lock is `orlum.lock` in `~/Library/Application Support/Orlum/`; it is released when its process ends.
- **Keyboard or mouse `access_denied` on macOS:** the user must allow `orlumd` under System Settings > Privacy & Security > Input Monitoring, then restart Orlum (`orlumd stop`, `orlumd start`). An ad hoc signed build loses the permission when the binary changes.
- **Busy devices or competing software:** Check `conflicts` in `list_devices` (or `warning:` lines in `orlum devices`). Devices held exclusively by vendor software (e.g. iCUE, SignalRGB, OpenRGB, Armoury Crate, MSI Center, G HUB, Synapse, NZXT CAM, L-Connect) report status `busy` and outcome `deferred` until the conflicting software is closed. Relay the device's `hint` to the user.

## Device support tools and prompt

In addition to the lighting tools, `orlum mcp` exposes seven local device-support tools and one MCP prompt so an agent can help a device owner collect descriptors, mark capture steps, analyze traffic, build a redacted bundle, and render a draft GitHub issue — without needing the Orlum service.

See the full agent playbook in [docs/agents/device-support.md](agents/device-support.md) (served verbatim by the `device_support` MCP prompt).

### Support tools

| Tool | Title | `readOnlyHint` | `destructiveHint` | `idempotentHint` | `openWorldHint` |
| --- | --- | --- | --- | --- | --- |
| `support_enumerate` | Enumerate USB HID devices passively | `true` | — | — | `false` |
| `support_start_session` | Start a device support session | `false` | `false` | `false` | `false` |
| `support_status` | Get device support status | `true` | — | — | `false` |
| `support_mark` | Record a timestamped capture mark | `false` | `false` | `false` | `false` |
| `support_analyze` | Analyze a captured support session | `false` | `false` | `true` | `false` |
| `support_bundle` | Build a redacted support bundle | `false` | `false` | `true` | `false` |
| `support_report_draft` | Render a draft GitHub issue report | `true` | — | — | `false` |

### Deliberately excluded from MCP

The following device-support operations are **not** exposed as MCP tools and must be run or explicitly authorized by the user in their own terminal:

- `support probe --read-reports --yes` (Level 1 HID report reads)
- `support replay` (Level 2 captured-command replay)
- `support review --approve` (human privacy approval bound to bundle hash)
- `support report --open --yes` / `--gh --yes` (opening a browser or creating a GitHub issue)
- `support capture start` (elevated foreground USBPcap recording)
- `support session clean` (deleting local support sessions)

### MCP prompt: `device_support`

Requesting prompt `device_support` (optional argument: `device`) returns the version-matched device support playbook (`docs/agents/device-support.md`).

```json
// Tool call: support_enumerate
{"vid": "093a", "pid": "522c"}
```

```json
// Tool call: support_status
{}
```
