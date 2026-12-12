# Tasks

## 1. Checks before code

- [ ] 1.1 Confirm the NVML route: pick the crate (`nvml-wrapper` or direct `libloading`), run `cargo deny check` with it, and write down in design D10 why loading the system's `nvml.dll` at run time is acceptable under GPL-3.0-or-later. If it is not, remove the GPU device from the scope and say so in the proposal. Verify with a 20-line example that prints the GPU temperature on the owner's machine.
- [ ] 1.2 Check `openspec/config.yaml` "Properties" against this change's specs (ids, units, reasons, hello capability) and fix any drift before implementing. Verify by reading both side by side.

## 2. Core model

- [ ] 2.1 Add `PropertySpec`, `PropertyAccess`, `PropertyPersistence` and the unit enum to `lightsmith-core`, with serde (snake_case) and a `validate(&ParamValue)` function covering type, range, step, options and access. Verify with unit tests for every rejection reason.
- [ ] 2.2 Add `DeviceKind::{Microphone, System}` and optional `firmware_version` / `properties` on `DeviceInfo`; update the kind list in selector parsing and docs. Verify that old JSON without the fields still deserializes and that `kind:system` parses.
- [ ] 2.3 Add the four `Device` trait methods with defaults (design D4). Verify that every existing driver compiles unchanged and reports no properties.

## 3. Engine

- [ ] 3.1 Add `ReadProperties` / `WriteProperties` commands to the worker queue and a per-device property cache. Verify with a recording device that a write lands between two frames, never inside one.
- [ ] 3.2 Implement subscriber-driven polling of volatile properties with per-device coalescing (max 1/s) and drop-first under queue pressure. Verify with tests: no polling without a subscriber; one notification per second under rapid change.
- [ ] 3.3 Implement the `properties.get` handler (cache/freshness, `unavailable`, `unknown_property`). Verify with integration tests on virtual devices.
- [ ] 3.4 Implement the `properties.set` handler (descriptor validation, all-or-nothing per device, broad-selector `skipped`, offline rules, attribution in `last_changes`). Verify each spec scenario.
- [ ] 3.5 Implement the primary-click guard for `buttons.*` on mice. Verify with a test that unmapping the only click is rejected and that swapping two buttons in one call is accepted.
- [ ] 3.6 Persist `daemon`-persistence values in `state.toml` and reapply after open and resume; standalone never writes. Verify with a restart test and a simulated replug.
- [ ] 3.7 Leave zoneless devices out of broad selectors in `state.*`, `profiles.save` and `profiles.load`; explicit id → `unsupported`. Verify with tests and that `lightsmith color all red` prints no new warning.

## 4. Protocol, client, CLI, MCP

- [ ] 4.1 Add request/response/notification types and the `properties` hello capability to `lightsmith-proto`, and typed methods to `lightsmith-client`. Verify with serde round-trip tests.
- [ ] 4.2 Add `lightsmith prop list|get|set` with value parsing by type, human tables and `--json`; add `property.changed` to `watch`. Verify with CLI integration tests including `usage` and `invalid_params` paths.
- [ ] 4.3 Add MCP `get_properties` and `set_property` (schemas, annotations, shared rate limit) and property ids in `list_devices`. Update the tool-list snapshot test and the "exactly six tools" assertion. Verify with MCP integration tests.

## 5. Virtual devices and sensors

- [ ] 5.1 Give the virtual mouse its properties and add a virtual headset and a virtual system device with slowly varying synthetic readings. Verify with `lightsmith --standalone --virtual prop list`.
- [ ] 5.2 Implement the `os` bus and the host device (processor and memory load) behind feature `os-sensors`, plus the `[sensors]` config section with validation. Verify on Windows as a user (standalone) and note the service check for task 7.2.
- [ ] 5.3 Implement the NVML GPU device (dynamic load, per-GPU device, optional readings, three-strikes error status). Verify on the owner's machine and by forcing a load failure.
- [ ] 5.4 Keep the Linux CI build green: `os` code is `cfg(windows)` and the portable crates build with the new core types. Verify with the Linux commands from `AGENTS.md`.

## 6. Research spikes (results go into design D9; no product code)

- [ ] 6.1 Windows audio endpoint spike for the Razer Seiren V3 Mini: can a LocalSystem service read and set capture gain and mute for a USB microphone, and map the endpoint to the HID device by container id? Record go/no-go and, on no-go, that microphone gain belongs in the per-user UI process.
- [ ] 6.2 HyperX Cloud Alpha Wireless desk research: find the public protocol notes believed to exist, record project, file, commit and exact licence, and whether PID `098d` is covered. Do not port anything in this task.
- [x] 6.3 Ask the owner which product the Compx `3554:fa09` receiver belongs to and update `docs/hardware-inventory.md` (answered 2026-12-12: it is the keyboard's receiver).
- [ ] 6.4 Update the D9 table with the findings and list the follow-up driver changes to open (one per device), each depending on a capture from `add-device-support-kit` unless a licence-compatible source was confirmed.

## 7. Docs and checks

- [ ] 7.1 Update `docs/protocol.md` (model, methods, notification, `os` bus, id-stability note), `docs/cli.md`, `docs/agents.md` (new tools, well-known ids), `docs/supported-devices.md` (properties column) and add the property hooks to the driver-writing guide. Verify examples against `lightsmithd run --virtual`.
- [ ] 7.2 Owner check with the installed service: `lightsmith prop get kind:system` and `kind:gpu` return plausible values as LocalSystem; record in `docs/hardware-inventory.md`.
- [ ] 7.3 Run the CI commands from `AGENTS.md`. Verify all pass.
