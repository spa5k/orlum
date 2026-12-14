# Tasks

## 1. Daemon

- [x] 1.1 Add `Selector::Led` to `orlum-core` with parsing, canonical formatting and hints. Verify with unit tests for plain, quoted and malformed terms and a format/parse round trip.
- [x] 1.2 Resolve `led:` terms in `orlum-engine` to light indices; fill them in `state.set_color`; reject them in whole-device methods. Verify against a virtual keyboard: paint keys over static white, unknown light, `set_effect` rejection.
- [x] 1.3 Add the virtual keyboard `layout` option. Verify each layout's key count.
- [x] 1.4 Update `openspec/config.yaml`, `docs/cli.md`, `docs/agents.md`, `README.md` and the MCP selector text.

## 2. Windows UI

- [x] 2.1 Keyboard layout model: key geometry for full, 96 %, TKL, 75 %, 65 % and 60 %, name normalisation and form-factor detection.
- [x] 2.2 Keyboard view control: keycaps coloured from the preview, selection by click, drag and keyboard, automation names.
- [x] 2.3 Keyboard page: paint and effect views, groups, swatches, side panel. Verify with virtual keyboards in every layout.
