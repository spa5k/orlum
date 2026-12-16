# Tasks

Not started. The owner decides on the three questions in `design.md` first.

## 1. Drivers without a restart

- [ ] 1.1 Replaceable detector table and gate, and reopening of only the devices whose driver changed. Verify with an engine test: one device changes, another keeps its effect.
- [ ] 1.2 `drivers.set`, `orlum driver enable|disable|list`, elevation as for `devices.resize_zone`. Verify with tests for both privileges and that comments in `config.toml` survive.
- [ ] 1.3 Change the hint of a switched-off driver to the new command.

## 2. Packs at run time

- [ ] 2.1 Checks of D4. Verify with one test per refusal, and that nothing was written to the transport.
- [ ] 2.2 `packs.try`, `packs.keep`, `packs.remove` and the trial's end. Verify with a test clock.
- [ ] 2.3 `orlum pack check|list|show|try|keep|remove`; `orlum dev pack` stays as an alias for one release.
- [ ] 2.4 Update the `orlum-add-device` skill, the playbook and `docs/protocol-packs.md`.

## 3. App and sharing

- [ ] 3.1 `orlum pack share`.
- [ ] 3.2 The card on "Add a device", on trial and kept.

## 4. Real hardware

- [ ] 4.1 The owner turns a driver off and on, and tries a copy of a working pack under a new id, on a device of their choice.
