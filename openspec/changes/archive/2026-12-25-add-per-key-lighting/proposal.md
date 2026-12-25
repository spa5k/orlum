# Proposal

## Why

The redesigned Keyboard page should let people paint single keys (WASD red, arrows
blue), the main reason to have a picture on a keyboard page. Today the smallest thing a
client can colour is a zone (`zone:<device-id>/<zone>`), and the page draws one
tenkeyless picture for every keyboard, so a full-size keyboard's 104 lights land
between and outside the drawn keys.

## What Changes

- **New selector `led:<device-id>/<zone>/<led-name>`** for one light, matched by the
  light's name (case-insensitive). Values that contain `/`, `,`, quotes or backslashes are
  quoted like other selector values. Several are comma-separated as usual. It works with
  `state.set_color` (the light changes, the others keep their colours) and, like `zone:`,
  is rejected by methods that act on whole devices.
- **Virtual keyboards take `layout`**: `full` (104 keys, default), `96`, `tkl`, `75`, `65`
  or `60`, so every form factor can be tried without hardware.
- **Keyboard page (Windows UI):** the app draws the keyboard from the key names the
  device reports, picking the form factor (full, 96 %, TKL, 75 %, 65 %, 60 %). Keys can be
  selected by click, drag or group (WASD, arrows, F-keys …) and painted. An "Effect" view
  shows the existing lighting controls. Keyboards whose lights are not named after keys
  keep the catalog picture.

### Out of scope

- ISO and other regional layouts (drawn as ANSI; keys still match by name).
- Per-key effects (a key colour layered over an animated effect).
- Keyboard settings such as Windows-key lock or game mode: they need device properties
  that no driver reports yet.

## Capabilities

### New Capabilities
- `key-lighting`: the `led:` selector, virtual keyboard layouts, and the Keyboard page's
  key painting.

## Impact

- **`orlum-core`:** `Selector::Led`, parse/format and hints.
- **`orlum-engine`:** resolution to light indices; `state.set_color` fills them.
- **`orlum-drivers`:** virtual keyboard `layout` option.
- **Docs:** `openspec/config.yaml` selector line, `docs/cli.md`, `docs/agents.md`,
  `README.md`, MCP selector text.
- **Windows UI:** keyboard layout model, keyboard view control, Keyboard page.
