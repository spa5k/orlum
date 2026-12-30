---
name: orlum
description: Control RGB lighting and device settings on this Windows PC or Mac with Orlum - colors, effects, profiles (scenes), brightness, mouse DPI, headset sidetone, battery and temperatures. Use when the user asks to change, save or check their lights ("make my keyboard red", "turn the lights off", "movie mode"), asks about a mouse, keyboard or headset setting, or asks how warm or busy the PC is. For a device Orlum does not light yet, use orlum-add-device.
---

# Orlum

Orlum runs as a Windows service, or on macOS as a launchd agent of the signed-in user. You reach
it in one of two ways, both with the same result:

- **MCP tools**, if your session has them (`list_devices`, `set_color`, `apply_effect`, ...).
- **The `orlum` command**, always with `--json`. It never prompts. Success is one JSON line on
  stdout; failure is one on stderr with `error.code`, `error.message` and `error.hint`. Follow
  the hint.

## Start here

```sh
orlum --json devices     # ids, kinds, zones, status, and other lighting apps in the way
orlum --json state       # what each device shows now
```

Never guess a device id. If `status` is not `ok`, tell the user what `hint` says.

## Say which devices

`all`, `kind:keyboard`, `name:*strip*`, an exact id, `zone:<id>/<zone>`, or
`led:<id>/<zone>/<light>` for one key (only `color` takes the last two). Join several with
commas in one call: `"kind:keyboard, kind:mouse"`.

## Change the lights

```sh
orlum --json color kind:keyboard "#ff8800" --brightness 0.5
orlum --json color "led:<id>/Keys/W, led:<id>/Keys/A" blue  # single keys, after the whole keyboard
orlum --json effect list                                   # effects and their parameters
orlum --json effect apply breathing all --param color=#0000ff --param period_s=6
orlum --json effect apply fire all
orlum --json mode <id> Rainbow                             # an effect built into the device
orlum --json off all
```

Colors: `#rrggbb`, names such as `teal`, white by temperature such as `2700k`. Brightness is
`0.0` to `1.0`, and a device keeps it until you give another. `orlum --json info <id>` lists a
device's zones, the name of every light, and its built-in modes. Coloring a whole device
replaces single keys, so do it first.

Each device gets its own `outcome`. `applied` is done. `deferred` means it changes when the
device is back (asleep, or held by another app). `skipped` means it cannot do this. Report
`failed`.

## Profiles

A profile is a saved look for every light. A user may also call it a scene.

```sh
orlum --json profile list
orlum --json profile load "Movie night"        # name or display name
orlum --json profile save my-desk --display-name "My desk" --icon star
orlum --json profile add                       # ready-made ones: Fireplace, Ocean, Focus, ...
orlum --json profile add fireplace ocean       # add some; the lights stay as they are
```

For a mood ("something cozy", "party mode"), look at the ready-made ones first, then `add` and
`load` one.

The name takes `a-z`, `0-9`, `-` and `_`; the display name is free text. Icons: `scene` (standard),
`power`, `work`, `moon`, `sun`, `game`, `film`, `music`, `focus`, `party`, `sleep`, `heart`, `fire`,
`water`, `star`, `leaf`, `cloud`.

Orlum has no undo. If the current look is not a saved profile (`active_profile` is null in `state`)
and you are about to replace all of it, loading a profile included, offer to save it first. Saving
over a profile needs `--force`, and deleting one cannot be undone: ask the user before either.

## Settings and readings

```sh
orlum --json prop list                                     # what each device offers
orlum --json prop get kind:mouse battery.level
orlum --json prop set kind:mouse pointer.dpi=1600          # id=value, one word
```

Only properties with access `read_write` can be set. `prop list` gives each one's range, step or
options; a value in between is refused, and the hint says what fits.

## When it does not work

| You see | Do |
| --- | --- |
| `daemon_unavailable` (exit 4) | The service is stopped. Ask the user to run `orlumd start` in an administrator terminal (on macOS a normal one; `orlumd install` if Orlum was never installed). |
| `not_found` (exit 3) | List devices or profiles again and use a real name. |
| `busy` device, or a `vendor_software_running` warning | Another lighting app holds the device. Ask the user to close it. |
| Device `unsupported`, or missing from the list | Use the `orlum-add-device` skill. |
| Only part of a strip lights up | The light count is wrong. Give the user `orlum zone resize <id> "<zone>" <count>` to run in an administrator terminal (on macOS a normal one). |

Do not use `--standalone` while the service runs: it fails with exit 7.
