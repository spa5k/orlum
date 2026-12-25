# agent-skills Specification

## Purpose

The skills that ship inside `orlum.exe`, so that a user's AI agent can control the lights and help to
get an unsupported device working without risk to the hardware.

## Requirements

### Requirement: Skills built into the CLI
The CLI SHALL carry the skills `orlum` and `orlum-add-device`, and SHALL list, print and install
them with `orlum skill list`, `orlum skill show <name>` and `orlum skill install [<name>]`
without the daemon and without a network request. Every file a skill refers to SHALL be installed
with it.

#### Scenario: Install for Claude Code
- **WHEN** a user runs `orlum skill install --agent claude`
- **THEN** `~/.claude/skills/orlum/SKILL.md` and `~/.claude/skills/orlum-add-device/SKILL.md`
  exist with the references the latter names

#### Scenario: No agent named
- **WHEN** neither `--agent` nor `--dir` is given
- **THEN** the command exits 2, writes nothing, and the hint names the choices

#### Scenario: Edited skill
- **WHEN** an installed file differs from the built-in one and `--force` is not given
- **THEN** the command exits 9 and changes no file

### Requirement: Device safety in the add-device skill
The `orlum-add-device` skill SHALL tell the agent to send only bytes that come from a capture,
published protocol notes or a built-in pack, and to leave every step that needs administrator
rights to the user.

#### Scenario: Driver exists but is off
- **WHEN** the device's driver has status `experimental` and the device is `unsupported`
- **THEN** the skill has the agent say that the driver is untested and ask before it is switched on
