# Spec Delta

## Purpose

Documentation that teaches AI agents and script authors to control Lightsmith reliably. It covers the CLI JSON contract, exit codes, selectors, colors and MCP setup, and is kept in sync with the code by automated checks.

## ADDED Requirements

### Requirement: Agent guide exists at docs/agents.md
The repository SHALL contain `docs/agents.md`, the single reference for agents using Lightsmith. It SHALL have these sections in order: Overview, Quick setup (MCP), CLI JSON contract, Exit codes and error codes, Selectors, Colors, MCP tools, Examples, Limits and policy, Troubleshooting.

#### Scenario: Guide has the required sections
- **WHEN** a reader opens `docs/agents.md`
- **THEN** it contains each listed section as a level-2 heading in that order

### Requirement: CLI JSON contract is documented
`docs/agents.md` SHALL document the `--json` envelope exactly: success `{"schema":"lightsmith.v1","ok":true,"data":...}` on stdout, and failure `{"schema":"lightsmith.v1","ok":false,"error":{"code","message","hint"}}` on stderr. It SHALL state that the CLI never prompts and that unknown fields must be ignored by consumers.

#### Scenario: Envelope examples are real output
- **WHEN** the docs test suite runs each envelope example command from the guide with `--standalone` against virtual devices
- **THEN** the actual output matches the documented example shape: the same keys, and the same `schema` and `ok` values

### Requirement: Exit and error codes are documented without drift
`docs/agents.md` SHALL contain one table mapping every shared contract error code to its CLI exit code, including `already_exists` (9) and `rate_limited` (10), with no separate MCP-only codes. An automated test SHALL fail when the table and the code's error-code enumeration differ.

#### Scenario: Table matches code
- **WHEN** `cargo test` runs the docs drift test
- **THEN** it parses the table in `docs/agents.md` and asserts that it equals the error-code-to-exit-code mapping defined in code, including `already_exists` → 9 and `rate_limited` → 10

#### Scenario: New code added without docs
- **WHEN** a developer adds an error code to the code but not to the table
- **THEN** the drift test fails and names the missing code

### Requirement: Selector and color grammar are documented
`docs/agents.md` SHALL document every selector form, comma unions, matching rules (glob syntax and case sensitivity for `name:`), and the errors for malformed versus non-matching selectors. It SHALL also document every accepted color form, with at least one example each.

#### Scenario: Selector examples are valid
- **WHEN** the docs test suite passes each documented selector example to `lightsmith --json --standalone color <selector> red` against virtual devices only
- **THEN** every example marked valid is accepted, and every example marked invalid fails with the documented error code

### Requirement: MCP setup and tools are documented
`docs/agents.md` SHALL give the Claude Code setup command `claude mcp add lightsmith -- lightsmith mcp`, the standalone variant, and a generic JSON config for other MCP clients. It SHALL list each of the six tools with its inputs, output fields and annotations. A test SHALL fail when the documented tool names differ from the server's `tools/list`.

#### Scenario: Tool list drift
- **WHEN** the docs drift test compares the tool names in `docs/agents.md` with `tools/list` from an in-process server
- **THEN** the sets are equal, otherwise the test fails and names the difference

#### Scenario: Setup command works
- **WHEN** a user on a machine with Lightsmith on PATH runs the documented `claude mcp add` command and restarts Claude Code
- **THEN** Claude Code lists the `lightsmith` server with six tools

### Requirement: Worked examples
`docs/agents.md` SHALL include worked examples for: listing devices, setting all devices to a color, coloring one device kind, running `rainbow-wave`, saving a profile safely, recovering from `daemon_unavailable`, and handling `rate_limited`. Each example SHALL show both the CLI and the MCP tool-call form, using contract effect ids.

#### Scenario: Error-recovery example present
- **WHEN** a reader looks for how to handle the daemon being down
- **THEN** the guide shows the `daemon_unavailable` error output in both forms and the recovery steps: `lightsmithd start` or `lightsmithd install` from an elevated prompt, or `--standalone` on a machine without the service

#### Scenario: Safe profile save example present
- **WHEN** a reader looks for how to save a profile without clobbering one
- **THEN** the guide shows the `already_exists` error (exit 9 in CLI form) and the retry with overwrite after user confirmation

### Requirement: Limits and policy are stated honestly
`docs/agents.md` SHALL state that attribution, client names and rate limits are advisory and not a security boundary, that access is governed by the service pipe's ACL (interactive users), and that if a user points their agent at Lightsmith, what the agent does is up to them. It SHALL list the features deferred past the MVP: undo, MCP resources and prompts, `lightsmith schema`, the agent skill, the `[agents]` policy, and HTTP transport.

#### Scenario: Advisory disclaimer present
- **WHEN** a reader opens the Limits and policy section
- **THEN** it says explicitly that the policy is not a security boundary, that what an agent does is up to the user who points it at Lightsmith, and lists the deferred features

### Requirement: README agent quickstart
`README.md` SHALL contain an "Use with AI agents" quickstart of no more than 15 lines. It SHALL show `claude mcp add lightsmith -- lightsmith mcp`, one `lightsmith --json` example, and a link to `docs/agents.md`.

#### Scenario: Quickstart links the guide
- **WHEN** a reader opens `README.md`
- **THEN** the agent quickstart section shows the MCP setup line and a JSON CLI example, and links to `docs/agents.md`
