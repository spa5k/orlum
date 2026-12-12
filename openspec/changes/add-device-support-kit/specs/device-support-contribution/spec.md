# Spec Delta

## Purpose

Defines the human and agent side of device support: the playbook a user hands to their
agent, what that agent may and may not do, how a submission arrives on GitHub, and how
maintainers turn it into a driver without legal or safety shortcuts.

## ADDED Requirements

### Requirement: Agent playbook
The repository SHALL contain `docs/agents/device-support.md`, a self-contained playbook
that a user can give to any AI agent with shell or MCP access to run the device-support
workflow end to end. It SHALL state the goal, the rules, each step with the exact
command and what to tell the user, how to choose and label marks, how to read the
analysis, and when to stop and ask. The `device_support` MCP prompt SHALL serve the same
text.

#### Scenario: Agent with only the playbook
- **WHEN** a user pastes the playbook into an agent that has a terminal and says which device they want supported
- **THEN** the agent can reach a reviewed-ready bundle and a draft issue using only commands named in the playbook

#### Scenario: Playbook and binary agree
- **WHEN** the CLI's support commands change
- **THEN** a test fails unless every command named in the playbook exists in the CLI

### Requirement: Actions an agent may take on its own
The playbook SHALL list the actions an agent may take without asking each time:
enumeration, starting a session, checking capture tools, adding marks the user
confirmed, analysis, bundling, drafting a report, and scaffolding or writing driver code
in a repository checkout from the analysis.

#### Scenario: Routine step
- **WHEN** an agent following the playbook needs the device's descriptors
- **THEN** it runs `support enumerate` without asking for permission first

#### Scenario: Marks follow the user
- **WHEN** the agent has asked the user to change a setting in the vendor app
- **THEN** it adds the mark only after the user confirms the change was made

### Requirement: Actions that need the user's decision
The playbook SHALL require the user's explicit decision, each time, before: installing
capture software, starting an elevated capture, reading reports, replay, approving a
bundle, submitting a report, and deleting sessions. For these the agent SHALL explain
what the step does and its risk, show the exact command, and wait.

#### Scenario: Agent wants to confirm a finding
- **WHEN** an agent following the playbook wants to replay a mark
- **THEN** it explains the risk, shows the exact command and waits for the user to run or authorise it

#### Scenario: Approval is the user's
- **WHEN** a bundle is ready
- **THEN** the agent asks the user to run `support review` and approve, and does not pass `--approve` itself

### Requirement: Actions an agent must never take
The playbook SHALL forbid: firmware flashing or updates; sending data to a device by any
means other than the kit's replay; decompiling or disassembling vendor software or
firmware; copying vendor code or firmware into any output; porting from files not
licensed `GPL-2.0-or-later` or compatible; and submitting anything the user has not
reviewed.

#### Scenario: Agent asked to speed things up by decompiling
- **WHEN** a user asks the agent to decompile the vendor app
- **THEN** the playbook instructs the agent to decline and continue with capture-based observation

#### Scenario: Agent tempted to script raw writes
- **WHEN** an agent considers sending a hand-written report with another tool
- **THEN** the playbook forbids it and names `support replay` as the only write path

### Requirement: User guide
The repository SHALL contain `docs/device-support/README.md` explaining in plain
language what the kit collects, what it never collects or sends, the workflow with and
without an agent, the risks of each optional step, and how to delete everything
afterwards.

#### Scenario: Privacy question
- **WHEN** a user wants to know whether their keystrokes are shared
- **THEN** the guide states that raw captures stay on their machine, what the filtered capture contains, and that including standard input is off by default

### Requirement: Issue templates
The repository SHALL provide two issue forms: the existing device request form, extended
with the `support enumerate` output, the vendor app and version, the settings that
matter to the requester and willingness to capture; and a capture submission form with
the related request, the rendered report, the attached bundle and the kit version.

#### Scenario: Report matches the form
- **WHEN** `support report --template capture-submission` renders a body
- **THEN** its sections correspond to the form's fields

#### Scenario: Request with enumeration
- **WHEN** a user files a device request with the `support enumerate` output pasted in
- **THEN** a maintainer can see the device's interfaces and report sizes without asking

### Requirement: Submission confirmations
The capture submission form SHALL require the submitter to confirm that: the device and
captures are their own, no vendor software was decompiled or disassembled, they reviewed
the bundle, no firmware update was captured, and the notes are contributed under
`GPL-3.0-or-later`.

#### Scenario: Submission without confirmations
- **WHEN** a contributor opens a capture submission without ticking a required confirmation
- **THEN** GitHub does not accept the form

### Requirement: Labels
The repository SHALL define the labels `device-request`, `needs-capture`,
`capture-submitted`, `protocol-notes`, `driver-wanted`, `driver-in-progress` and
`legal-review`, with their meanings documented in the maintainer guide.

#### Scenario: Request without data
- **WHEN** a device request arrives with only a VID and PID
- **THEN** it is labelled `device-request` and `needs-capture`, and a reply points to the user guide

#### Scenario: Reported decompilation
- **WHEN** a submission says vendor software was decompiled
- **THEN** it is labelled `legal-review` and its findings are not used for a driver

### Requirement: Maintainer guide
The repository SHALL contain `docs/device-support/maintainers.md` describing how a
submission becomes a driver: triage, verifying a bundle, the licence check of prior art
under the OpenRGB `GPL-2.0-or-later` porting rule, protocol notes, scaffolding, golden
tests, hardware confirmation by an owner of the device, safety review of every write
path, and crediting the submitter.

#### Scenario: Prior art under an incompatible licence
- **WHEN** a maintainer finds the protocol implemented in a `GPL-2.0-only` file
- **THEN** the guide directs them not to port or translate it and to implement from the submitted notes and captures

#### Scenario: Driver review checklist
- **WHEN** a driver written from a submission is reviewed
- **THEN** the guide's checklist requires golden tests from the capture, no save-to-memory or firmware command, fail-closed detection, and a hardware confirmation from an owner of the device

### Requirement: Accepted protocol notes live in the repository
Protocol knowledge accepted from submissions SHALL be recorded as
`docs/protocols/<vendor>-<model>.md`, stating the device, the source submissions, what
is confirmed and what is still a candidate, and containing no vendor code, vendor
strings tables or firmware data. A driver written from a submission SHALL reference its
protocol notes file.

#### Scenario: Notes for a new mouse
- **WHEN** a capture submission for a mouse is accepted
- **THEN** a notes file exists that lists the confirmed reports and links to the submission issue

#### Scenario: Vendor material offered
- **WHEN** a contributor attaches vendor source code or a firmware image
- **THEN** it is not added to the repository and the issue is labelled `legal-review`
