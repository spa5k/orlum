# Tasks

Built on 2026-12-16. Open: 4.1, on real hardware.

## 1. Drivers without a restart

- [x] 1.1 Replaceable detector table and gate, and reopening of only the devices whose driver changed. Verify with an engine test: one device changes, another keeps its effect.
- [x] 1.2 `drivers.set`, `orlum driver enable|disable|list`, elevation as for `devices.resize_zone`. Verify with tests for both privileges and that comments in `config.toml` survive.
- [x] 1.3 Change the hint of a switched-off driver to the new command.

## 2. Packs at run time

- [x] 2.1 Checks of D4. Verify with one test per refusal, and that nothing was written to the transport.
- [x] 2.2 `packs.try`, `packs.keep`, `packs.remove` and the trial's end. Verify with a test clock.
- [x] 2.3 `orlum pack check|list|show|try|keep|remove`; `orlum dev pack` stays as an alias.
- [x] 2.4 Update the `orlum-add-device` skill, the playbook and `docs/protocol-packs.md`.

## 3. App and sharing

- [x] 3.1 `orlum pack share`.
- [x] 3.2 The card on "Add a device", on trial and kept.

## 4. Real hardware

- [ ] 4.1 The owner turns a driver off and on, and tries a copy of a working pack under a new id, on a device of their choice.

## 5. More devices first (2026-12-17)

- [x] 5.1 Experimental drivers and user packs on by default; verified and named drivers come first. Verify with engine tests.
- [x] 5.2 Undeclared reports warn, no limit on failed writes, a pack takes over from an untested driver. Verify with engine tests.
- [x] 5.3 `DeviceSummary.experimental`, shown by the CLI and the app. Verify in the running app.
- [x] 5.4 Docs, skill and playbook.
- [x] 5.5 "Experimental support", a switch on the device's page (`DeviceSummary.driver`, `switched_off`). Verify off and on in the running app: name, page and lights come back.
