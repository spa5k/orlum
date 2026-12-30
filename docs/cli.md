# `orlum` CLI reference

`orlum` controls RGB lighting through the Orlum daemon (`orlumd`). It never
prompts, never pages and never reads stdin, so it is safe in scripts and for agents.

- Output goes to **stdout**; errors, hints and warnings go to **stderr**.
- Colors and selectors are checked locally before anything is contacted, so a bad color is
  exit 2 even with no daemon running.
- Terminal colors are used only when stdout/stderr is a terminal and `NO_COLOR` is unset.

## Global flags

Every command accepts these flags (before or after the subcommand):

| Flag | Meaning |
| --- | --- |
| `--json` | Print one `orlum.v1` JSON document instead of human-readable text |
| `--standalone` | Run an in-process engine as the current user, without the daemon |
| `--virtual` | Enable the virtual demo devices (only meaningful with `--standalone`) |
| `--timeout <MS>` | Request timeout in milliseconds (default `5000`) |
| `--instance <NAME>` | Hidden: talk to test instance `NAME` (see [Instances](#instances)) |
| `--version`, `-V` | Print the version |
| `--help`, `-h` | Print help (`--help` also explains standalone persistence) |

## Commands

| Command | Effect |
| --- | --- |
| `devices [<selector>]` | List devices (waits for the initial scan) and conflict warnings |
| `info <selector-or-id>` | Full details of each matched device: zones, LED counts, modes, caps |
| `state [<selector>]` | Desired source, brightness and status of each device |
| `daemon status` | Daemon version, pid, mode, uptime, device counts, clients, last changes, warnings |
| `color <selector> <color> [--brightness B] [--no-wait]` | Set a static color |
| `mode <selector> <mode> [--speed N] [--mode-brightness N] [--color C]... [--direction D] [--brightness B] [--no-wait]` | Switch to a hardware mode |
| `off <selector> [--no-wait]` | Turn devices off |
| `watch [--events a,b,...]` | Stream daemon events until Ctrl+C |
| `effect list` | List software effects and their parameters |
| `effect apply <effect> <selector> [--param k=v]... [--brightness B] [--no-wait]` | Apply an effect through the daemon |
| `effect run <effect> <selector> [--param k=v]... [--brightness B]` | Apply an effect in-process and render until Ctrl+C (`--standalone` only) |
| `profile list` | List your profiles: display name, name, `*` on the current one, lights on or off |
| `profile load <name> [--no-wait]` | Switch to a profile, by name or display name |
| `profile save <name> [--force] [--selector S] [--display-name T] [--icon ID] [--order N]` | Save the current lighting as a profile |
| `profile add [<name>...] [--all] [--force]` | Add ready-made profiles; without names, list them |
| `profile edit <name> [--display-name T] [--icon ID] [--order N] [--clear FIELD]...` | Change a profile's display name, icon or order |
| `profile delete <name>` | Delete a profile |
| `prop list\|get\|set ...` | Read or change device properties (see [Device properties](#device-properties)) |
| `hue discover` | Look for Philips Hue bridges on the local network |
| `hue pair [--host HOST] [--bridge ID] [--wait S]` | Pair with a Hue bridge (press its link button when asked) |
| `hue list` | List the Hue bridges Orlum is paired with |
| `hue forget <bridge-id> --yes` | Drop the stored pairing of a Hue bridge |
| `bridge run [--allow-elevated]` | Run the SDK bridge host in this Windows session until stopped (see [SDK bridges](#sdk-bridges)) |
| `bridge status` | The bridge host, and the state of every bridge and its devices |
| `bridge autostart enable\|disable\|status` | Start the bridge host at every sign-in of the current user (one per-user Run value; no elevation) |
| `fix dynamic-lighting [--yes]` | Show how to turn off Windows Dynamic Lighting (see [below](#windows-dynamic-lighting)) |
| `skill list\|show <name>` | The agent skills built into this version |
| `skill install [<name>] --agent claude\|codex \| --dir DIR [--force]` | Copy the skills to your AI agent's skills folder (see [agents.md](agents.md#agent-skills)). A file that is there and differs gives exit 9 unless `--force` is given |

## JSON output

With `--json`, a successful command prints exactly one document on stdout:

```json
{"schema":"orlum.v1","ok":true,"data":{...},"warnings":[{"code":"device_skipped","message":"...","hint":"..."}]}
```

`warnings` is omitted when empty. A failure prints nothing on stdout and one document on stderr:

```json
{"schema":"orlum.v1","ok":false,"error":{"code":"not_found","message":"...","hint":"..."}}
```

Argument errors (unknown command, missing argument, `--param` without `=`) use the code `usage`.
`watch` always prints NDJSON, one flushed line per event:

```json
{"schema":"orlum.v1","event":"state.changed","data":{"id":"...","source":{...},"brightness":1.0}}
```

## Exit codes

| Exit | Code | Meaning |
| --- | --- | --- |
| 0 | *(success)* | |
| 1 | `internal` | Unexpected internal error |
| 2 | `invalid_params`, `usage` | Bad argument, color, selector or parameter |
| 3 | `not_found` | Unknown device, mode, effect, profile or Hue bridge, or a selector that matched nothing |
| 4 | `daemon_unavailable` | Daemon not running, pipe or socket busy, or a request timed out |
| 5 | `permission_denied` | Access denied, the pipe or socket server is not trusted (`untrusted_server`), or the Hue link button was not pressed |
| 6 | `device_io` | A device write failed |
| 7 | `ownership_conflict` | Another Orlum process owns the hardware |
| 8 | `unsupported` | The daemon, device or build does not support the operation |
| 9 | `already_exists` | The profile exists (use `--force`) |
| 10 | `rate_limited` | Too many requests |

## Selectors

Selectors are resolved by the engine. Several are comma-separated (union).

| Selector | Matches |
| --- | --- |
| `all` | Every device |
| `<bus>:<vid4>:<pid4>:<discriminator>` | One device by exact id, e.g. `virtual:0000:0002:kbd0` |
| `kind:<kind>` | A device kind: `keyboard`, `mouse`, `mousepad`, `headset`, `led_strip`, `dram`, `gpu`, `motherboard`, `cooler`, `fan_hub`, `light`, `speaker`, `microphone`, `system`, `other` |
| `name:<glob>` | Device name, case-insensitive `*` / `?` glob |
| `zone:<device-id>/<zone-name>` | One zone of one device |
| `led:<device-id>/<zone-name>/<led-name>` | One light, such as one key. Quote names that contain `/`, `,` or quotes: `led:<id>/Keys/"Numpad /"`. Only `color` accepts it. |

A selector that matches nothing fails with `not_found` (exit 3). `mode`, `off` and `effect`
apply to whole devices; `color` also accepts `zone:` selectors. Quote values that contain
commas: `name:"K70 RGB, MK.2"`.

## Color forms

`#rgb`, `#rrggbb`, bare `rrggbb`, `rgb(255,0,128)`, `rgb(100% 0% 50%)`, `hsl(330,100%,50%)`,
CSS named colors (`red`, `hotpink`), Kelvin (`2700k`, range `1000k`-`40000k`) and
`off` (black). Transparency is not supported.

## Lighting commands

- `color` sets a static color. `--brightness` is the desired-state brightness (`0.0`-`1.0`),
  applied in linear light by the daemon (white at `0.5` gives 188 on each 8-bit channel).
- `mode` selects a hardware mode by name (case-insensitive). `--speed`, `--color` (repeat for
  several color slots) and `--direction` are the mode's own parameters, validated against the
  mode's ranges shown by `orlum info`. `--mode-brightness` is the mode's own brightness
  parameter, while `--brightness` is the stored desired-state brightness (not applied to
  hardware modes).
- `off` writes black, or selects the device's `Off` mode.
- `color`, `mode` and `off` wait for the writes by default (bounded). `--no-wait` returns as
  soon as the change is recorded.

The output lists one outcome per device:

| Outcome | Meaning |
| --- | --- |
| `applied` | Written to the device |
| `deferred` | Recorded; the device is busy, offline or opening, and gets it later |
| `skipped` | Not supported under a broad selector such as `all` or `kind:` |
| `absent` | Listed in a profile but not connected |
| `failed` | The write failed (with a code such as `device_io` or `permission_denied`) |

Exit rule: `0` if any device is `applied` or `deferred`, otherwise the first failure's code.
`skipped` devices do not fail the command; each is reported as a `device_skipped` warning.

## Effects

Effects are rendered by Orlum and need devices with Direct mode. `--param key=value` may be
repeated; values are sent as numbers or booleans when they parse as one and as strings
otherwise. A `--param` without `=` is a usage error. A daemon build without the effect host
answers `unsupported` (exit 8).

| Effect | Parameter | Type | Range | Default |
| --- | --- | --- | --- | --- |
| `static` | `color` | color | | `#ffffff` |
| `breathing` | `color` | color | | `#ffffff` |
| | `period_s` | number | 0.5-30, step 0.1 | `4` |
| | `min_level` | number | 0-1, step 0.01 | `0` |
| `spectrum-cycle` | `period_s` | number | 1-120, step 0.5 | `10` |
| `rainbow-wave` | `period_s` | number | 0.5-60, step 0.1 | `5` |
| | `wavelength` | number | 0.1-4, step 0.05 | `1` |
| | `direction` | enum | `left`, `right`, `up`, `down` | `right` |
| `gradient` | `colors` | color_list | 2-8 colors | `#ff0000,#0000ff` |
| | `direction` | enum | `horizontal`, `vertical` | `horizontal` |
| | `speed` | number | 0-2 cycles/s, step 0.05 | `0` |
| `color-fade` | `colors` | color_list | 2-8 colors | `#ff0055,#7a00ff,#00c8ff` |
| | `period_s` | number | 0.5-60, step 0.1 | `4` |
| `heartbeat` | `color` | color | | `#ff1e3c` |
| | `period_s` | number | 0.8-10, step 0.1 | `1.4` |
| | `min_level` | number | 0-1, step 0.01 | `0.08` |
| `candle` | `color` | color | | `#ff8a2b` |
| | `period_s` | number | 1-20, step 0.1 | `3` |
| | `min_level` | number | 0-1, step 0.01 | `0.35` |
| `fire` | `colors` | color_list | 2-8 colors | `#ff1500,#ff6a00,#ffc23a` |
| | `period_s` | number | 0.5-10, step 0.1 | `1.5` |
| | `height` | number | 0.1-1, step 0.05 | `0.7` |
| `aurora` | `colors` | color_list | 2-8 colors | `#00ff87,#00c3ff,#7a00ff` |
| | `period_s` | number | 2-120, step 0.5 | `12` |
| `rain` | `color` | color | | `#4aa8ff` |
| | `background` | color | | `#000818` |
| | `period_s` | number | 1-10, step 0.1 | `1.6` |
| | `density` | number | 0.05-1, step 0.05 | `0.5` |
| `twinkle` | `color` | color | | `#ffffff` |
| | `background` | color | | `#020828` |
| | `period_s` | number | 0.5-20, step 0.1 | `3` |
| | `density` | number | 0.05-1, step 0.05 | `0.35` |
| `ripple` | `color` | color | | `#00b7ff` |
| | `background` | color | | `#000a1e` |
| | `period_s` | number | 0.5-20, step 0.1 | `2.5` |
| | `width` | number | 0.1-1, step 0.05 | `0.35` |
| `comet` | `color` | color | | `#00c8ff` |
| | `background` | color | | `#000000` |
| | `period_s` | number | 0.5-30, step 0.1 | `2.5` |
| | `tail` | number | 0.1-1, step 0.05 | `0.4` |
| | `direction` | enum | `left`, `right`, `up`, `down` | `right` |
| `scanner` | `color` | color | | `#ff1414` |
| | `background` | color | | `#000000` |
| | `period_s` | number | 1-30, step 0.1 | `3` |
| | `width` | number | 0.05-1, step 0.05 | `0.25` |
| | `direction` | enum | `horizontal`, `vertical` | `horizontal` |
| `stripes` | `colors` | color_list | 2-8 colors | `#ff0000,#ffffff` |
| | `period_s` | number | 0.5-30, step 0.1 | `2` |
| | `width` | number | 0.05-1, step 0.05 | `0.25` |
| | `direction` | enum | `left`, `right`, `up`, `down` | `right` |
| `color-wipe` | `colors` | color_list | 2-8 colors | `#ff0055,#00c8ff,#ffb000` |
| | `period_s` | number | 0.5-30, step 0.1 | `2` |
| | `direction` | enum | `left`, `right`, `up`, `down` | `right` |
| `confetti` | `colors` | color_list | 2-8 colors | `#ff2d55,#ffcc00,#34c759,#0a84ff,#af52de` |
| | `period_s` | number | 0.5-20, step 0.1 | `1.5` |
| | `density` | number | 0.05-1, step 0.05 | `0.6` |

A `color_list` is comma-separated (`--param colors=ff0000,00ff00,0000ff`). Omitted parameters
take their defaults; out-of-range values fail with `invalid_params` (exit 2).

```sh
orlum effect apply breathing kind:keyboard --param color=ff0080 --param period_s=3
orlum --standalone effect run rainbow-wave all
```

`effect run` needs `--standalone`, and `effect apply` needs the daemon; each rejects the other
mode with exit 2 and a hint. `effect run` renders until Ctrl+C, then releases the hardware and
exits 0.

## Profiles

A profile is a named snapshot of the desired state stored as `profiles\<name>.toml` in the
daemon's data directory. Names are 1-64 characters from `a-z`, `0-9`, `-` and `_`, starting
with a letter or digit (uppercase input is lowercased). A daemon build without the profile store
answers `unsupported` (exit 8).

- `profile save <name>` fails with `already_exists` (exit 9) if the name exists; `--force`
  overwrites it. `--selector` saves only the matching devices.
- `profile load <name>` replaces the state of the devices it lists and leaves others unchanged.
  It exits 0 unless a device `failed`; devices that are not connected are `absent`.
- `profile save` and `profile add` need the daemon and exit 2 with `--standalone`.

`orlum scene ...` is the old name of `orlum profile ...` and still works.

### Display name, icon and order

- The **display name** is free text, 1-48 characters after trimming, without control characters.
  Two profiles may share one. `profile load` takes it too; a name wins over a display name.
- **Icon ids:** `scene` (the standard icon), `power`, `work`, `moon`, `sun`, `game`, `film`,
  `music`, `focus`, `party`, `sleep`, `heart`, `fire`, `water`, `star`, `leaf`, `cloud`. Any other
  id exits 2 (`invalid_params`) and the hint lists these.
- **Order:** an integer. Lists sort by order, then name; profiles without an order come last.
- `profile edit` sets each given field; `--clear display-name|icon|order` (repeatable) removes
  one. It prints the updated summary (`--json`: the `profiles.set_meta` result). An unknown
  profile exits 3 and the hint lists the existing names. A daemon without the `scene_meta`
  capability exits 8 (`unsupported`); so does `profile save` with these flags.
- `profile save --force` over an existing profile keeps its display name, icon and order unless
  they are given again.
- `profile list` marks nothing as current and prints `Current: Custom` when the lighting was
  changed after the last profile was loaded (`active_profile` is null).

### Ready-made profiles

`profile add` copies ready-made profiles into yours. It writes the files only; your lights stay as
they are until you load one. After that they are ordinary profiles: edit, overwrite or delete them.

| Name | Display name | Look |
| --- | --- | --- |
| `lights-off` | Lights off | Every light off |
| `work` | Work | Bright warm white |
| `focus` | Focus | Cool, clear white |
| `evening` | Evening | Warm light that breathes slowly |
| `movie-night` | Movie night | A dim blue that stays out of the way |
| `bedtime` | Bedtime | A faint deep orange |
| `candlelight` | Candlelight | A soft, uneven flicker |
| `fireplace` | Fireplace | Flames that rise from the bottom |
| `sunset` | Sunset | Orange, pink and purple drifting by |
| `ocean` | Ocean | Slow waves of blue and turquoise |
| `northern-lights` | Northern lights | Green, blue and violet curtains |
| `starry-night` | Starry night | White stars on a dark blue sky |
| `rainy-day` | Rainy day | Blue drops falling in the dark |
| `forest` | Forest | Greens with a little sunlight |
| `lava` | Lava | Slow red and orange glow |
| `gaming` | Gaming | A rainbow that runs along the lights |
| `neon` | Neon | Pink and cyan chasing each other |
| `party` | Party | Single lights popping up all over |
| `heartbeat` | Heartbeat | Two red beats, then a rest |
| `candy-cane` | Candy cane | Red and white stripes |

- Each one is written for every light connected now. With no lighting device connected it exits 3
  and creates nothing. A light you add later is not in the profile: run `profile add <name> --force`.
- A profile of yours with the same name is skipped unless `--force`. An unknown name exits 3 and
  adds none of the names given. `--json` data is `{created: [...], skipped: [...]}`; without
  names it is `{profiles: [...]}`.
- A daemon without the `ready_made_profiles` capability exits 8 (`unsupported`).

```sh
orlum profile add fireplace ocean
# Added profile 'fireplace'.
# Added profile 'ocean'.
orlum profile load fireplace
orlum profile edit ocean --display-name "Deep sea" --order 5
# Profile 'ocean' updated: display name Deep sea, icon water, order 5.
orlum profile list
#   Deep sea (ocean)  lights on  [water]
# * Fireplace (fireplace)  lights on  [fire]
```

## Zones

Addressable (ARGB) headers and strips cannot tell how many lights are plugged into them, so
each driver gives such a zone a default count (60 per MSI Mystic Light header; see
[supported-devices.md](supported-devices.md)). If only part of a strip lights up, or an effect
looks squashed, set the real count:

| Command | Effect |
| --- | --- |
| `zone resize <device> <zone> <count>` | Set the number of lights on a resizable zone and save it |
| `zone resize <device> <zone> --default` | Remove the saved count and use the driver default again |

- `<device>` is a device id, or a selector that matches exactly one device (`kind:motherboard`).
  A selector that matches several devices exits 2 (`invalid_params`) and the hint lists their
  ids. `<zone>` is matched case-insensitively; quote names with spaces (`"JARGB 1"`).
- The change applies at once, without a restart, and is saved to `config.toml` as
  `[zones."<device-id>"]` `"<zone>" = <count>`. Comments and other settings in the file are
  kept.
- **Elevation:** against the Windows service, run it from an elevated terminal (Run as
  administrator). Otherwise it exits 5 (`permission_denied`, reason `not_elevated`) and changes
  nothing. With `orlumd run` (and so on macOS, where the launchd agent runs `orlumd run`) and
  `--standalone` the current user may run it (standalone writes the user-scope `config.toml`).
- A count outside the zone's range exits 2 (`invalid_params`, reason `out_of_range`; the hint
  gives the range). A zone with a fixed number of lights exits 8 (`unsupported`). An unknown
  device or zone exits 3. A count that is not a whole number exits 2 (`usage`).
- If the device is offline, the count is still saved and applies when it opens again (a
  `device_offline` warning says so).
- `orlum info <device>` shows each zone's current count and range.

```sh
orlum zone resize kind:motherboard "JARGB 1" 30
# JARGB 1: 60 -> 30 lights (saved)
orlum zone resize kind:motherboard "JARGB 1" --default
# JARGB 1: 30 -> 60 lights (driver default)
orlum --json zone resize kind:motherboard "JARGB 1" 30
# {"schema":"orlum.v1","ok":true,"data":{"id":"...","zone":"JARGB 1","led_count":30,"previous":60,"source":"config"}}
```

`source` is `config` when the count comes from `config.toml` and `default` when it is the
driver default. A count is chosen in this order: `[zones."<device-id>"]`, the older
`[hid.msi_mysticlight]` section, the driver default, then what the controller reports. A saved
count outside the zone's range is clamped and `daemon status` shows a `config_invalid` warning.

## Drivers and protocol packs

Orlum has drivers that nobody has tried on the real device yet. They are on as well; their
devices are marked `(experimental)` in `orlum devices` (`"experimental": true` with `--json`).

| Command | Effect |
| --- | --- |
| `driver list [--all]` | The drivers of your connected devices and whether each is on; `--all` lists every driver of the buses that are on |
| `driver enable <name>` | Switch a driver on |
| `driver disable <name>` | Switch a driver off and release its devices |
| `pack check [<path>]` | Validate [protocol pack](protocol-packs.md) files and compare their `[[example]]` vectors; needs no daemon |
| `pack list` | Your own packs: the one on trial, then the ones you kept |
| `pack list --built-in` | The packs built into this version, with every `vid:pid` they cover; needs no daemon |
| `pack show <id>` | Print a built-in pack, as a starting point for a similar one; needs no daemon |
| `pack try <file>` | Run a pack on the connected device for ten minutes |
| `pack keep <id>` | Store the pack on trial; it loads at every start |
| `pack remove <id>` | End a trial, or delete a kept pack |
| `pack share <file or id>` | Write the text of an issue or pull request with the pack; sends nothing |

- Changes apply at once. Only devices whose driver changes are closed and opened; the others,
  and their effects, go on. A few drivers (Hue, network lights, SDK bridges) answer with a
  `restart_required` warning.
- `driver enable|disable` and `pack keep|remove` save to `[drivers]` in `config.toml`. Comments
  and other settings in the file are kept.
- **Elevation:** against the Windows service, `driver enable|disable` and `pack
  try|keep|remove` need an elevated terminal, otherwise they exit 5 (`permission_denied`, reason
  `not_elevated`) and change nothing. On macOS they need no elevation.
- An unknown driver or pack exits 3. `pack try` exits 2 for a pack with a problem, 3 when no
  connected device matches, and 9 when the id is taken, or when a verified driver or one that you
  switched on by name drives the device. Nothing is sent in any of these cases. See
  [Try a pack](protocol-packs.md#try-a-pack).
- `pack try|keep|remove` need the service or `orlumd run`; with `--standalone` they exit 2 or 8.

```sh
orlum driver enable aula_sc900
# aula_sc900 is on
#   SC900 Pro: ok
orlum pack try my_keyboard.toml
orlum color "name:My Keyboard" "#ff0000"
orlum pack keep my_keyboard
```

## Device properties

Battery, connection, pointer, button, audio and sensor settings are device properties
(see [protocol.md](protocol.md#device-properties-propertiesget-propertiesset)).

| Command | Effect |
| --- | --- |
| `prop list [<selector>]` | Each property with its label, id, current value (with unit) and whether it can be changed |
| `prop get <selector> [<id>...]` | Read values (all properties when no id is given); unreadable ones show `unavailable` |
| `prop set <selector> <id>=<value>...` | Change one or more properties in one call |

`prop set` parses each value by the property's type: `true`/`false` (also `on`/`off`) for
booleans, a number for numbers, an option value for choices. An argument without `=` exits 2
(`usage`); a value of the wrong type or out of range exits 2 (`invalid_params`) with a hint that
states what the property accepts. Read-only properties (sensor readings, battery) cannot be set.

```sh
orlum prop list kind:mouse
orlum prop set kind:mouse pointer.dpi=1600 pointer.polling_rate_hz=1000
orlum prop get kind:system load.cpu temp.cpu
orlum --json prop get kind:headset audio.sidetone
orlum watch --events property.changed   # includes live sensor readings
```

Plain `orlum watch` shows property changes too, but not the live readings of volatile
properties (sensors, battery); name `property.changed` in `--events` to get them.

## Philips Hue

Orlum controls Hue lights through their bridge, never the bulbs directly. A bridge admits
only paired applications, and pairing needs a press on the bridge itself, so it is a command of
its own. The daemon holds the keys; the CLI never sees them.

| Command | Effect |
| --- | --- |
| `hue discover` | Look for bridges on the local network (up to 3 seconds) |
| `hue pair [--host HOST] [--bridge ID] [--wait S]` | Pair with one bridge: one attempt, or one about every second for `S` seconds (default 30) |
| `hue list` | The bridges Orlum is paired with |
| `hue forget <bridge-id> --yes` | Remove the stored key of a paired bridge |

`discover` and `list` print one row per bridge: its id, address, model, whether it is paired,
and the name it was given in the Hue app. `--json` prints the `hue.discover`/`hue.list`,
`hue.pair` and `hue.forget` results (see [protocol.md](protocol.md#hue-bridges-huediscover-huepair-huelist-hueforget)).

- **Pick the bridge.** `hue pair` with neither flag pairs the only bridge found that is not
  paired yet. With none it exits 3 (`not_found`, reason `no_bridge`); with several it exits 2
  (`invalid_params`, reason `ambiguous_bridge`) and the hint lists their addresses. To choose
  one, pass its address (`--host 192.168.1.2`) or its id (`--bridge 001788fffe123456`, as
  `hue list` and `hue discover` show it; the case does not matter). The id follows a bridge
  when its address changes. A bridge that is already paired is never picked by the "only
  unpaired bridge" rule: name it to pair it again.
- **Press the button.** Each try needs the bridge's round link button to have been pressed.
  With `--wait S` (default 30) the command prints `Press the round button on the Hue bridge
  now...` to stderr once, then asks about once a second until the bridge accepts or `S` seconds
  pass. `--wait 0` is a single attempt and prints nothing extra. The command never prompts and
  never reads stdin; Ctrl+C stops it. With `--json`, stdout holds only the envelope.
- **After pairing** the daemon rescans at once, so the bridge's lights show up in
  `orlum devices` without a restart. Pairing works while `[hue]` is switched off; the
  result then carries a `hue_disabled` warning that names what `config.toml` still needs
  before the lights are controlled:

  ```toml
  [hue]
  enabled = true
  ```

  Restart Orlum after editing `config.toml`, or run the command again with
  `--standalone`. Bridges that discovery cannot see can be named by hand
  (`[[hue.bridge]]` with `host = "192.168.1.2"`).
- **Errors.** Until the button is pressed the bridge refuses with `permission_denied` (exit
  5), reason `link_button_not_pressed`; when `--wait` runs out, that is the error and its hint
  says how long was waited. Any other failure (no bridge, an ambiguous choice, a daemon that
  cannot be reached) ends the command at once. `hue forget` without `--yes` exits 2
  (`invalid_params`, reason `consent_required`) and changes nothing; an unknown bridge id
  exits 3 (`not_found`, reason `no_bridge`).
- **Which pairing counts.** Keys are stored per Orlum instance: the Windows service keeps
  them in `%ProgramData%\Orlum\hue\`, `orlumd run` and `--standalone` in
  `%LOCALAPPDATA%\Orlum\hue\` (or `%ORLUM_HOME%\hue\`), and on macOS
  `~/Library/Application Support/Orlum/hue/`. Pair against the daemon you will use.
- The `hue` commands wait up to 20 seconds for each answer (longer with a higher `--timeout`):
  a discovery alone takes up to 3 seconds, and pairing adds its own attempt and a rescan.

```sh
orlum hue discover
# BRIDGE ID         HOST         MODEL   PAIRED  NAME
# 001788fffe123456  192.168.1.2  BSB002  no      Hue Bridge 1
orlum hue pair --host 192.168.1.2
# Press the round button on the Hue bridge now...
# Paired with Hue bridge 'Hue Bridge 1' (001788fffe123456) at 192.168.1.2.
orlum --json hue list
# {"schema":"orlum.v1","ok":true,"data":{"bridges":[{"bridge_id":"001788fffe123456","host":"192.168.1.2","name":"Hue Bridge 1","model":"BSB002","paired":true}]}}
orlum hue forget 001788fffe123456 --yes
# Forgot Hue bridge 001788fffe123456.
```

There is no MCP tool for pairing: it needs the button on the bridge, so a person runs the
command.

## Standalone mode

`orlum --standalone` runs the engine in the CLI's own process as the current user:

- It takes the hardware ownership mutex first (on macOS the lock file `orlum.lock` next to the
  socket). If the daemon or the service already owns the hardware it exits 7 and asks you to
  drop `--standalone`.
- It uses the user data directory (`%LOCALAPPDATA%\Orlum\`, on macOS
  `~/Library/Application Support/Orlum/`, or `ORLUM_HOME`) and reads its `config.toml`.
- It never reads or writes `state.toml`: only the requested change is applied, and on-exit
  behavior is skipped. Static colors and hardware modes stay on the devices after exit, but a
  daemon started later does not know about them.
- Software effects run only while `effect run` is running.
- A device that needs keepalive writes may revert after the command exits; the CLI then adds a
  `keepalive_required` warning.
- `daemon status` and `watch` need the daemon and exit 2 with `--standalone`.

`--virtual` enables the virtual demo devices (nine devices: an LED strip, a keyboard, four DRAM
modules, a mouse, a headset and a PC with sensor readings), which is the easiest way to try commands without hardware:

```sh
orlum --standalone --virtual devices
orlum --standalone --virtual color all ff0080 --brightness 0.5
```

## Windows Dynamic Lighting

When Windows Dynamic Lighting is on, it can compete with Orlum for LampArray devices;
`orlum devices` then adds a `dynamic_lighting_enabled` warning. The `fix dynamic-lighting`
command turns the setting off for your account without elevation and without the daemon. It
never prompts and requires `--yes`; without it nothing is read or written and the command
exits 2. In the current build the setting cannot be changed automatically: with `--yes` nothing
is changed, the hint holds the exact manual steps (`Settings > Personalization > Dynamic
Lighting > turn off 'Use Dynamic Lighting on my devices'`) and the command exits 8
(`unsupported`). On macOS there is no such setting and the command exits 8.

## SDK bridges

Some devices are only reachable through their vendor's SDK (iCUE, Razer Chroma, G HUB,
SteelSeries GG, Armoury Crate, MSI Center). Those SDKs work only inside a signed-in Windows
session, and the Orlum service runs outside one. The **bridge host** closes the gap: it is
a normal user program that loads the SDKs, connects to the service, and carries colour frames
from the service to the vendor app. Bridge devices show up on the `sdk` bus like any other
device. The bridge host exists on Windows only; on macOS `orlum bridge run` exits 8
(`unsupported`).

Every bridge is experimental: none has been confirmed against the vendor's software yet. They do
nothing until the bridge host runs. To use them:

1. iCUE and Mystic Light need a line in `config.toml` and a restart. The others need nothing. To
   keep a bridge out, switch its driver off (`sdk_icue`, `sdk_chroma`, `sdk_logitech`,
   `sdk_gamesense`, `sdk_aura` or `sdk_mysticlight`) with `orlum driver disable sdk_chroma` from an
   elevated terminal, and restart Orlum.

   ```toml
   # Only iCUE and Mystic Light: the SDK DLL comes with the vendor's SDK download.
   # [bridges.icue]
   # library = 'C:\path\to\iCUESDK.x64_2019.dll'
   ```

2. Keep the vendor app running, with its "allow other programs to control lighting" switch on.
3. Run `orlum bridge run` in your Windows session (or `orlum bridge autostart enable`
   once, then sign out and in).
4. Check with `orlum bridge status`, then `orlum devices`.

`bridge run` starts a supervisor and a worker process. The worker holds the vendor libraries;
if one crashes or hangs, the supervisor restarts the worker, and leaves that bridge out after
repeated crashes. The host refuses to run as administrator unless you pass `--allow-elevated`
(only `sdk_mysticlight` needs it; autostart never elevates). A second host for the same service
exits with code 9 (`already_exists`); a service too old to know bridges gives 8
(`unsupported`).

**Who drives a device.** A device is never driven by a native driver and a bridge at once. By
default the native driver wins: a bridge device is hidden while an enabled native driver claims
a device of that brand and kind. Per bridge you can change that:

```toml
[bridges.chroma]
prefer = "bridge"          # "native" (default) or "bridge"
skip = ["*Mousepad*"]      # never publish matching bridge devices
include = ["*"]            # publish only matching bridge devices
```

With `prefer = "bridge"` the brand's native USB devices are released while the bridge is
healthy and come back when it is lost. See
[supported-devices.md](supported-devices.md#vendor-sdk-bridges-sdk-bus) for what each bridge
offers.

## Warning codes

| Code | Where | Meaning |
| --- | --- | --- |
| `device_skipped` | mutation commands | A device matched by a broad selector does not support the change |
| `keepalive_required` | standalone mutations | The device may revert when the command exits |
| `vendor_software_running` | `devices` | Another RGB application (for example iCUE or SignalRGB) is running |
| `dynamic_lighting_enabled` | `devices` | Windows Dynamic Lighting is on; the hint names the Windows setting |
| `conflict_check_failed` | `devices` | The conflict check failed; the device list is still printed |
| `hue_disabled` | `hue pair` | The bridge is paired, but `[hue]` is off or the `hue` driver is switched off in `[drivers]`; the hint names the lines to change |
| `restart_required` | `driver enable\|disable`, `pack keep\|remove` | Saved, but this driver takes full effect after a restart; the hint says how |
| `driver_switched_off` | `pack try` | A built-in driver that is off knows this device; try that one first |
| `driver_replaced` | `pack try` | The pack took the device from an untested built-in driver; `pack remove` gives it back |
| `undeclared_report` | `pack try` | The pack sends a report that the device does not list, with that id and length; a likely reason when nothing happens |
| `bridge_id_mismatch` | `hue pair` | The bridge at `--host` has another id than `--bridge` named; it was paired anyway |
| `bridge_host_missing` | `devices`, `daemon status` | An `sdk_*` driver is enabled by name but no bridge host is attached; the hint names `orlum bridge run` |
| `config_invalid`, `config_unknown_key`, `config_parse_error`, `config_unsupported_schema` | `daemon status` | `config.toml` problems; defaults are used |
| `config_unsupported_on_this_system` | `daemon status` | A Windows-only setting is on (`[smbus] enabled`, `[sensors] enabled`); it is ignored on this system |

Warnings never change the exit code. In human mode they are `warning:` lines (plus `hint:`) on
stderr.

## Data directories

| Mode | Directory |
| --- | --- |
| Windows service | `%ProgramData%\Orlum\` |
| `orlumd run` and `orlum --standalone` | `%LOCALAPPDATA%\Orlum\` |
| macOS: the launchd agent, `orlumd run` and `orlum --standalone` | `~/Library/Application Support/Orlum/` |
| Any mode with `ORLUM_HOME` set | `%ORLUM_HOME%\` |

Layout: `config.toml` (admin-writable in service scope, read at start), `state.toml` (the
daemon's saved desired state), `profiles\` and `logs\` (daily files, 7 kept). The daemon is
installed with `orlumd install` (see [The daemon](#the-daemon-orlumd)), or run in the foreground
for development with `orlumd run` (`--virtual` adds the demo devices).

## The daemon (`orlumd`)

| Command | Windows | macOS |
| --- | --- | --- |
| `orlumd run [--virtual] [--log-level <LEVEL>]` | Run the daemon in the foreground as the current user | The same |
| `orlumd install [--force]` | Copy to `%ProgramFiles%\Orlum`, register and start the `Orlum` service (elevated) | Write `~/Library/LaunchAgents/io.github.spa5k.orlum.daemon.plist` for the `orlumd` you ran, and start it (no elevation) |
| `orlumd uninstall [--purge]` | Stop and remove the service, app and shortcut (elevated) | Stop and remove the launchd agent |
| `orlumd start` / `orlumd stop` | Start or stop the service (elevated) | Start or stop the launchd agent |

- On Windows the four management commands exit 5 (`permission_denied`) without elevation. On
  macOS they never ask for a password.
- `install` with an existing installation exits 9 (`already_exists`); `--force` upgrades or
  rewrites it. `uninstall` keeps the data directory unless `--purge` is given.
- On macOS `--purge` deletes only `~/Library/Application Support/Orlum`. It never deletes a
  folder named by `ORLUM_HOME`, and it exits 7 (`ownership_conflict`) without deleting
  anything while another Orlum process (`orlum --standalone`, a daemon of a test instance)
  still holds a lock in that folder.
- On macOS `start`, `stop` and `uninstall` exit 3 (`not_found`) when the agent is not
  installed. The agent runs `orlumd run`, so `daemon status` reports `mode` `run`. It logs to
  the daily log files in `logs/` only; `logs/launchd.log` holds what the process prints
  before logging starts, such as a startup failure. The agent names the `orlumd` binary it was
  installed from: after moving it, `orlumd start` exits 3 and says so, and
  `orlumd install --force` from the new place repairs it (the app does this by itself).
- `orlumd run` stops on Ctrl+C. On macOS `SIGTERM` and `SIGHUP` stop it too.

## Instances

`ORLUM_INSTANCE=<name>` or `--instance <name>` (1-32 characters from `a-z`, `0-9`, `-`)
selects an isolated test instance: the pipe `\\.\pipe\orlum-<name>` and the ownership mutex
`Global\Orlum.HardwareOwner-<name>`, or on macOS the socket `orlum-<name>.sock` and the lock
`orlum-<name>.lock` in `~/Library/Application Support/Orlum/`. A test instance only sees virtual devices, so tests and
experiments never touch real hardware or a running service.

## Device support kit (`support` and `dev`)

The `support` command group runs strictly in the invoking user's process, does not require the
Orlum service, never makes network requests, and stores local session data under
`%LOCALAPPDATA%\Orlum\support\<session-id>\` (or `%ORLUM_HOME%\support\`). Every command
supports `--json`, never prompts, and uses the shared `orlum.v1` envelope and error codes.

On macOS sessions live in `~/Library/Application Support/Orlum/support/`. Device enumeration,
probing and capture control are Windows-only there: `support enumerate` lists no devices. Capture
import, marks, analysis, redaction and bundles are portable code.

See [docs/device-support/README.md](device-support/README.md) for the user guide and
[docs/agents/device-support.md](agents/device-support.md) for the AI agent playbook.

### `support` commands

| Command | Level | Effect |
| --- | --- | --- |
| `support enumerate [<device-id> \| --vid H --pid H]` | 0 Passive | List all USB HID devices with the Orlum driver that matches and its status (`experimental`: never tried on the real device), or dump redacted descriptors, interfaces, collections, and report sizes for one device (OS-cached only; sends nothing) |
| `support probe [<device> \| --vid H --pid H] [--session S] --read-reports --yes` | 1 Read | Issue read-only HID `GET_FEATURE` / `GET_INPUT` for declared report IDs only, once each, ≤ 10/s; saves `probe.json` |
| `support session start [<device> \| --vid H --pid H] [--name SLUG]` | 0 Passive | Create a session folder with `session.json` (random per-session redaction salt) and redacted `enumerate.json` |
| `support session list` | 0 Passive | List local support sessions and their status |
| `support session clean <session> \| --all --yes` | 0 Passive | Delete one session, or every session with `--all --yes` |
| `support capture check [<session>]` | 0 Passive | Report USBPcap/Wireshark installation, elevation, target USB root hub, and plain-language next step (installs nothing) |
| `support capture start [<session>] [--duration S] [--device FILTER]` | 0 Passive | Record the target root hub via `USBPcapCMD.exe` in the foreground until Ctrl+C or `--duration` (requires USBPcap and an elevated shell) |
| `support capture import <session> <file> [--offset-ms MS]` | 0 Passive | Validate and import a hand-recorded USB `.pcapng` or `.pcap` file into the session |
| `support mark [<session>] "<label>" [--kind normal\|firmware\|save]` | 0 Passive | Append a UTC + monotonic timestamped mark to `marks.jsonl` (defaults to the latest session and `normal`) |
| `support analyze [<session>] [--offset-ms MS]` | 0 Passive | Isolate the target device, segment by marks, compute candidate byte diffs, omit firmware payloads, and write `analysis.json` and `notes.md` |
| `support bundle [<session>] [--include-pcap] [--include-standard-input]` | 0 Passive | Redact, run the fail-closed UTF-8/UTF-16LE leftover scan, stage `bundle\`, and build a deterministic `.zip` archive (clears prior approval) |
| `support review [<session>] [--approve]` | 0 Passive | Print `REVIEW.md` (files, sizes, redaction counts, exclusions, warnings); `--approve` binds human approval to the bundle's exact SHA-256 |
| `support report [<session>] [--template device-request\|capture-submission] [--repo O/R] [--open \| --gh] [--yes]` | 0 Passive | Render a GitHub issue draft; `--open --yes` or `--gh --yes` submits only after the bundle is approved and prints the archive path to attach manually |
| `support replay <session> --mark "<label>" --confirm-device <vid4>:<pid4> --accept-risk --yes` | 2 Replay | Byte-identical, 20 ms-paced replay of ≤ 64 captured host-to-device HID reports for one `normal` mark (refuses `save`/`firmware`/DFU/bootloaders; holds `Global\Orlum.HardwareOwner`) |

### Hidden `dev` commands (contributors)

`orlum dev` is hidden from top-level `--help`. Most of it operates on a repository checkout:

| Command | Effect |
| --- | --- |
| `dev pack check\|list\|show` | Older name of `pack check`, `pack list --built-in` and `pack show` |
| `dev pcap2golden <session> --out <dir> [--force]` | Export one `orlum.golden.v1` file per `normal` mark (skips `save`/`firmware` marks with warnings; refuses traversal or overwrite without `--force`) |
| `dev new-driver <name> --from <session> --repo <checkout> [--force]` | Scaffold a draft HID driver under `crates/orlum-drivers/src/hid/<name>/` and `docs/protocols/<vendor>-<model>.md` with SPDX headers, `// CANDIDATE:` markers, `unsupported` status, and `HID_DETECTORS` untouched |

### Consent flags and error reasons

Missing consent or review prerequisites fail deterministically with exit code and `error.reason` in `--json` mode:

| Error code | `error.reason` | Exit | Trigger |
| --- | --- | --- | --- |
| `invalid_params` | `consent_required` | `2` | Missing `--yes` (`session clean --all`, `report --open\|--gh`), missing `--read-reports --yes` (`probe`), or missing `--accept-risk --yes` (`replay`) |
| `invalid_params` | `not_reviewed` | `2` | `support report --open --yes` or `--gh --yes` before approving the current bundle with `support review --approve` |
| `unsupported` | `usbpcap_not_installed` | `8` | `support capture start` when USBPcap is not installed |
| `permission_denied` | `not_elevated` | `5` | `support capture start` in a non-elevated shell |
