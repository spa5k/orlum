# Tasks

## 1. CLI

- [x] 1.1 Corrected hints (`mode`, `profile save`, `profile delete`, Dynamic Lighting, missing subcommand with `--json`), aligned `profile list`, no `scene starter` warning for devices without lights. Verify by running each on an isolated virtual instance.
- [x] 1.2 Scenes load by name or display name. Verify with a unit test and on the virtual instance.
- [x] 1.3 `support enumerate` reports the driver status. Verify on connected devices with a verified and an experimental driver.
- [x] 1.4 `dev pack list|show`; test vectors required for lighting packs and checked when user packs load. Verify with unit tests.

## 2. Skills

- [x] 2.1 `skills/orlum`, `skills/orlum-add-device` and `orlum skill list|show|install`. Verify with unit tests and an install into an empty folder.
- [x] 2.2 `orlum-contribute` for this repository, in both skill folders.
- [x] 2.3 Try both user skills with an agent that knows nothing else about Orlum, on the virtual instance, and fix what it stumbles over.

## 3. Contributing

- [x] 3.1 `CONTRIBUTING.md`, README, `AGENTS.md`, Driver report form, pull request template, maintainer steps for a report.
- [x] 3.2 Bring `docs/agents.md`, `docs/cli.md`, `docs/protocol-packs.md`, the playbook and `openspec/config.yaml` in line.

## 4. Verification

- [x] 4.1 Run every check in `AGENTS.md` and `openspec validate agent-ready --strict`.
