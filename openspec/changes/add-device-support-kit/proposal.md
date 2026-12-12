# Proposal

## Why

Lightsmith supports very few devices, and most of the owner's own peripherals have no public protocol documentation (`add-device-capabilities` design D9). Maintainers cannot buy every mouse and headset. But the people who own those devices now usually have an AI coding agent at hand. The owner's idea (docs/PLAN.md §18d #4): give users an interface — a prompt plus our CLI — that their **own agent** can drive to collect exactly the data a driver author needs, package it safely, and share it on GitHub.

Today a device request asks for a VID/PID and "a USB capture" (`.github/ISSUE_TEMPLATE/device-request.yml`), with no tool to produce either, no privacy protection (a raw USB capture of a keyboard contains every keystroke typed during it), and no guidance on what is safe or legal to do.

## What Changes

- **`lightsmith support …` commands** (new crate `lightsmith-support`), read-only by default, all with the `lightsmith.v1` JSON envelope:
  - `support enumerate` — USB and HID descriptors, interfaces, usage pages, report descriptors and report sizes, string descriptors with serials redacted, driver/service binding. Passive: no report is sent to the device.
  - `support probe --read-reports --yes` — optional, explicit: reads feature/input reports the descriptor declares. Never writes.
  - `support session start|list|clean`, `support capture check|start|import`, `support mark "<label>"` — a guided capture workflow around USBPcap/Wireshark: the user changes one setting at a time in the vendor app, and each action is time-stamped with a label.
  - `support analyze` — turns the capture plus marks into per-action report lists and byte-level differences (candidate protocol notes).
  - `support bundle` + `support review` — one sanitized, reviewable archive (JSON, a markdown summary, optionally a filtered capture) and a privacy review listing every file and every redaction. Raw captures never leave the session folder.
  - `support report` — renders a GitHub issue body from the bundle; opening a prefilled issue page or calling `gh` happens only with explicit flags after the user approved the bundle.
  - `support replay` — the only write path: an explicitly consented, rate-limited, byte-identical replay of reports the vendor app was captured sending, to confirm a finding.
- **Agent integration:** a playbook an owner hands to their agent (`docs/agents/device-support.md`), an MCP prompt `device_support`, and MCP tools for the read-only and local steps. Probing, replaying, approving and submitting are **not** exposed over MCP.
- **Draft-driver scaffolding for contributors:** `lightsmith dev new-driver` and `lightsmith dev pcap2golden` turn an analyzed session into a driver skeleton and golden-packet tests in a repository checkout.
- **Safety and legal rules**, written into `openspec/config.yaml` as binding: no firmware flashing, no flash/EEPROM writes, observation of vendor-app traffic rather than decompiling, no vendor code anywhere, the OpenRGB `GPL-2.0-or-later` porting rule, redaction of personal data, nothing leaves the machine without review and consent.
- **GitHub side:** the device request template extended, a new capture-submission template, labels, a user guide and a maintainer guide for turning a submission into a driver.

### Out of scope

- Writing any driver. This change builds the pipeline; each driver is its own change.
- Installing USBPcap or Wireshark for the user (the kit detects them and explains; installing a kernel capture driver is the user's decision).
- Capturing Bluetooth, SMBus/I²C or network traffic; only USB (HID and vendor interfaces) in this change.
- Uploading files anywhere. The kit never performs network requests itself; it can open a browser URL or run the user's `gh`.
- Fuzzing, brute-forcing report ids, or sending any report the vendor app was not seen sending.
- Decompiling, disassembling or instrumenting vendor software.
- A hosted database of submissions or automatic protocol inference by a service.
- UI for the workflow in the Windows app beyond the Help page's pointers (`redesign-windows-ui`).

## Capabilities

### New Capabilities
- `device-support-kit`: the `support` and `dev` commands, sessions, capture guidance, analysis, redaction, bundle and review, report rendering, replay rules, MCP tools and prompt.
- `device-support-contribution`: the agent playbook and its allowed/forbidden actions, issue templates, labels, the submission statement, the user and maintainer guides, and where accepted protocol notes live.

### Modified Capabilities
<!-- None. cli, mcp-server, agent-docs and repo-governance are extended through the two new capabilities. -->

## Impact

- **New crate `lightsmith-support`** (workspace member ten; `AGENTS.md` crate map and CI Linux list updated by a task): portable analyzer, redaction and bundling; `cfg(windows)` enumeration (SetupAPI/CfgMgr + hidapi) and capture control.
- **`lightsmith-cli`:** `support` command group; `dev new-driver`, `dev pcap2golden` in the hidden `dev` group.
- **`lightsmith-mcp`:** seven tools and the first MCP prompt.
- **Candidate dependencies (to pass `cargo deny`):** `pcap-file` (MIT) for pcap/pcapng, `zip` (MIT), `sha2` (MIT/Apache-2.0). No dependency on Wireshark or tshark.
- **Files on the user's machine:** `%LOCALAPPDATA%\Lightsmith\support\<session-id>\` only.
- **Repository:** `.github/ISSUE_TEMPLATE/device-request.yml` (extended), `capture-submission.yml` (new), `docs/agents/device-support.md`, `docs/device-support/README.md`, `docs/device-support/maintainers.md`, `docs/protocols/`, driver template files under `crates/lightsmith-drivers/templates/`.
- **No IPC change and no daemon involvement:** the kit runs in the user's CLI process. It needs no service and takes the hardware-owner mutex only for `replay`.
- **Dependencies:** none. It can ship before or alongside track A. `add-device-capabilities` follow-up drivers and the "My device isn't listed" help text in `redesign-windows-ui` rely on it.
