# Spec Delta

## Purpose

Gives a device owner, usually working through their own AI agent, a safe and private way
to collect what a driver author needs about an unsupported device: descriptors, a
labelled capture of the vendor app's traffic, an analysis of it, and a reviewed bundle
ready to share on GitHub.

## ADDED Requirements

### Requirement: Support commands run locally as the user
The CLI SHALL provide a `support` command group implemented in the `lightsmith-support`
crate. Its commands SHALL run in the invoking user's process, SHALL NOT require the
Lightsmith service, SHALL NOT perform network requests, and SHALL store session data
only under `%LOCALAPPDATA%\Lightsmith\support\<session-id>\` (or `LIGHTSMITH_HOME`).
Every command SHALL support `--json`, never prompt, and use only the shared error codes.

#### Scenario: Service not installed
- **WHEN** `lightsmith support enumerate` runs on a machine without the Lightsmith service
- **THEN** it succeeds

#### Scenario: Service installed
- **WHEN** a session is started while the service runs as LocalSystem
- **THEN** the session folder is created in the user's profile, not under `%ProgramData%`

#### Scenario: JSON failure
- **WHEN** a support command fails with `--json`
- **THEN** stdout is empty and stderr carries one failure envelope with a code from the shared table

### Requirement: Passive enumeration
`lightsmith support enumerate` SHALL describe a selected device (by `--vid`/`--pid` or a
Lightsmith device id), or all USB HID devices in summary: USB identification,
interfaces, HID collections, the report descriptor, declared report ids and sizes,
product strings, the serial in redacted form, the bound driver, and whether Lightsmith
already supports it. It SHALL NOT send any report or control request to the device.

#### Scenario: Unsupported mouse
- **WHEN** a user runs `lightsmith --json support enumerate --vid 093a --pid 522c`
- **THEN** the output lists each interface and collection with its report ids and sizes, the serial appears only as `redacted:<hex>`, and `lightsmith.known` is false

#### Scenario: Nothing is sent
- **WHEN** enumeration runs
- **THEN** no feature, output or input report request is issued to the device by Lightsmith

#### Scenario: Summary list
- **WHEN** it runs without a device argument
- **THEN** it lists every USB HID device with VID, PID, product, interfaces and whether it has vendor-defined collections

#### Scenario: Device not present
- **WHEN** the given VID and PID match no connected device
- **THEN** it fails with `not_found`

### Requirement: Reading reports is an explicit opt-in
`lightsmith support probe <device>` SHALL read feature and input reports only when both
`--read-reports` and `--yes` are given, only for report ids the report descriptor
declares, each at most once per run, at no more than ten requests per second. It SHALL
never send an output report or a feature SET. Without the flags it SHALL fail with
`invalid_params` and reason `consent_required`, with a hint describing what the flags
permit.

#### Scenario: Missing consent
- **WHEN** `support probe` runs with `--read-reports` but without `--yes`
- **THEN** it fails with `invalid_params`, reason `consent_required`, and nothing is read

#### Scenario: Read with consent
- **WHEN** both flags are given
- **THEN** each declared feature report is read once and saved as `probe.json` in the session, and the consent is recorded in the session's consent log

#### Scenario: A read fails
- **WHEN** the device rejects one report id
- **THEN** that id is recorded with its error and the remaining ids are still read

### Requirement: Sessions and marks
`support session start <device>` SHALL create a session folder containing `session.json`
and `enumerate.json` and print the session id. `support mark [<session>] "<label>"
[--kind normal|firmware|save]` SHALL append a time-stamped mark to `marks.jsonl`,
defaulting to the most recently started session and to kind `normal`. `support session
list` SHALL list sessions, and `support session clean` SHALL delete a session, or all
sessions with `--all --yes`.

#### Scenario: Mark during a capture
- **WHEN** the user changes the mouse to 800 DPI in the vendor app and runs `lightsmith support mark "DPI 800"`
- **THEN** a mark with that label, kind `normal` and the current UTC time is appended to the latest session

#### Scenario: No session
- **WHEN** `support mark` runs and no session exists
- **THEN** it fails with `not_found` and the hint names `support session start`

#### Scenario: Clean everything without consent
- **WHEN** `support session clean --all` runs without `--yes`
- **THEN** it fails with `invalid_params`, reason `consent_required`, and deletes nothing

### Requirement: Capture guidance and control
`support capture check` SHALL report whether USBPcap and Wireshark or tshark are
installed, whether the shell is elevated, which root hub the session's device is on,
and the next step in plain words. Lightsmith SHALL NOT install capture software.
`support capture start <session>` SHALL record that root hub with USBPcap into the
session until interrupted or until `--duration` elapses. `support capture import
<session> <file>` SHALL accept a pcap or pcapng file recorded by hand.

#### Scenario: USBPcap missing
- **WHEN** `support capture start` runs without USBPcap installed
- **THEN** it fails with `unsupported`, reason `usbpcap_not_installed`, and the hint explains how to capture manually and import

#### Scenario: Not elevated
- **WHEN** it runs in a non-elevated shell
- **THEN** it fails with `permission_denied`, reason `not_elevated`

#### Scenario: Manual capture
- **WHEN** the user records in Wireshark and runs `support capture import <session> capture.pcapng`
- **THEN** the file is copied into the session as its raw capture and later analysis uses it

#### Scenario: Not a capture file
- **WHEN** the imported file is not pcap or pcapng with a USB link type
- **THEN** it fails with `invalid_params`

### Requirement: Capture analysis
`support analyze <session>` SHALL read the session's raw capture, marks and enumeration
and produce `analysis.json` and `notes.md` containing, for the target device only, the
host-to-device reports in each marked interval, device replies on vendor-defined
collections, and byte-level differences between intervals. Interpretations SHALL be
labelled as candidates. Output SHALL be deterministic for the same inputs.

#### Scenario: Two DPI values
- **WHEN** a capture has marks "DPI 800" and "DPI 1600" and the vendor app sent one 64-byte report after each
- **THEN** the analysis lists both reports and names the byte positions that differ between them as a candidate DPI field

#### Scenario: Other devices in the capture
- **WHEN** the raw capture also contains traffic from a keyboard on the same root hub
- **THEN** none of the keyboard's packets appear in `analysis.json` or `notes.md`

#### Scenario: No capture yet
- **WHEN** `support analyze` runs on a session without a capture
- **THEN** it fails with `not_found` and the hint names the capture commands

#### Scenario: Marks outside the capture
- **WHEN** no mark falls within the capture's time span
- **THEN** analysis succeeds with all traffic under "startup" and a warning suggesting `--offset-ms`

### Requirement: Personal data is removed
Every file placed in a bundle SHALL have serial numbers, container ids, port chains and
device instance paths replaced by `redacted:<hex>` values derived from a per-session
secret, and user names, machine names, user-profile paths, SIDs, MAC addresses, IP
addresses and e-mail addresses replaced by placeholders.

#### Scenario: Serial in a device path
- **WHEN** the device instance path contains the serial number
- **THEN** the bundled files contain only the redacted form, the same value wherever that serial appeared

#### Scenario: Different bundles do not correlate
- **WHEN** the same device is bundled in two sessions
- **THEN** its redacted serial differs between the two bundles

### Requirement: Leftover scan fails closed
Before a bundle is completed, all its files, text and binary, SHALL be scanned for the
current user name, the machine name and the original serial strings. If any is found the
bundle command SHALL fail and SHALL NOT produce an archive.

#### Scenario: Leftover found
- **WHEN** the leftover scan finds the user's name in a bundled file
- **THEN** the bundle command fails, names the file and position, and produces no archive

#### Scenario: Clean bundle
- **WHEN** no leftover is found
- **THEN** the archive is written and the review output states that the scan passed

### Requirement: Raw captures never leave the session
A bundle SHALL NOT contain the session's raw capture. With `--include-pcap`, the bundle
SHALL contain a rewritten capture holding only the target device's packets, with input
reports from standard keyboard, keypad, mouse and consumer-control collections removed
and serial string data overwritten. Standard input reports SHALL be included only with
`--include-standard-input`, and the review output SHALL then warn that typed keys or
pointer movement may be present.

#### Scenario: Default bundle
- **WHEN** `support bundle <session>` runs without `--include-pcap`
- **THEN** the bundle contains no capture file

#### Scenario: Filtered capture
- **WHEN** it runs with `--include-pcap` for a keyboard with a vendor-defined lighting interface
- **THEN** the bundled capture contains the lighting interface's traffic and no key-press input reports

#### Scenario: Standard input explicitly included
- **WHEN** `--include-standard-input` is added
- **THEN** the review output states prominently that keystrokes may be included

### Requirement: Bundle
`support bundle <session>` SHALL produce a `bundle\` folder and one zip archive
containing a manifest (every file with size and SHA-256, tool version, consent log,
exclusions), the enumeration, analysis, notes, marks, probe results if any, the optional
filtered capture, and `REVIEW.md`. The archive SHALL be identical for identical inputs.

#### Scenario: Bundle without analysis
- **WHEN** a session has only an enumeration
- **THEN** bundling succeeds with the enumeration and notes, and the manifest states that no capture was analyzed

#### Scenario: Reproducible
- **WHEN** the bundle is built twice from an unchanged session
- **THEN** both archives have the same SHA-256

### Requirement: Privacy review and approval
`support review <session>` SHALL show exactly what the bundle contains: every file,
every redaction with its count, everything excluded, and all warnings. `support review
<session> --approve` SHALL record approval of that exact bundle, and rebuilding the
bundle SHALL clear the approval.

#### Scenario: Review lists everything
- **WHEN** a user runs `support review` after bundling
- **THEN** every file in the archive is listed with its size, and each redaction rule is listed with how many values it replaced

#### Scenario: Approval is bound to content
- **WHEN** the bundle is rebuilt after approval
- **THEN** the session is no longer approved

#### Scenario: Review before bundling
- **WHEN** `support review` runs on a session with no bundle
- **THEN** it fails with `not_found` and the hint names `support bundle`

### Requirement: Report rendering
`support report <session>` SHALL render a GitHub issue title and markdown body for the
`device-request` or `capture-submission` template from the bundle and print it. Without
a submitting flag it SHALL NOT start a browser or any external program.

#### Scenario: Draft only
- **WHEN** `support report <session>` runs without `--open` or `--gh`
- **THEN** the body is printed and no browser or external program is started

#### Scenario: No bundle yet
- **WHEN** it runs on a session without a bundle
- **THEN** it fails with `not_found` and the hint names `support bundle`

### Requirement: Report submission needs review and consent
With `--open --yes`, `support report` SHALL open the browser on a prefilled new-issue
URL; with `--gh --yes` it SHALL create the issue through the user's `gh` command. Both
SHALL require an approved bundle and SHALL fail with `invalid_params` and reason
`not_reviewed` otherwise. Afterwards the command SHALL tell the user where the archive
is and that it must be attached by hand.

#### Scenario: Submit without review
- **WHEN** `--open --yes` is given for a bundle that was not approved
- **THEN** it fails with `invalid_params`, reason `not_reviewed`, and no browser opens

#### Scenario: Submit after review
- **WHEN** the bundle was approved and `--open --yes` is given
- **THEN** the browser opens the new-issue page with title and body filled in, and the command prints the archive path to attach

#### Scenario: gh missing
- **WHEN** `--gh --yes` is given and `gh` is not installed or not signed in
- **THEN** it fails with `unsupported` and suggests `--open`

### Requirement: Replay is the only write path
The kit SHALL send data to a device only through `support replay <session> --mark
<label>`, and only when `--confirm-device <vid4>:<pid4>` matches the connected device and
both `--accept-risk` and `--yes` are given. It SHALL print a warning that the device's
reaction cannot be guaranteed, hold the hardware-owner mutex while sending, and record
the replay in the session's consent log.

#### Scenario: Confirm a finding
- **WHEN** a user replays the mark "DPI 1600" with all consent flags
- **THEN** exactly the reports captured under that mark are sent, and the consent log records the replay

#### Scenario: Consent missing
- **WHEN** `--accept-risk` is omitted
- **THEN** it fails with `invalid_params`, reason `consent_required`, and nothing is sent

#### Scenario: Wrong device
- **WHEN** `--confirm-device` does not match the session's connected device
- **THEN** it fails with `invalid_params` and nothing is sent

#### Scenario: Service is driving the device
- **WHEN** the Lightsmith service holds the hardware-owner mutex
- **THEN** it fails with `ownership_conflict`

### Requirement: Replay sends only what was captured
A replay SHALL send only host-to-device reports recorded in that session under the
chosen mark, byte-identical and in the recorded order, at no more than one report per
20 milliseconds and 64 reports per run. It SHALL refuse marks of kind `firmware` or
`save`, intervals flagged as possible firmware or save, non-HID interfaces, and devices
exposing a firmware-update interface.

#### Scenario: Bytes are identical
- **WHEN** a mark's interval holds three host-to-device reports
- **THEN** exactly those three reports are sent, unchanged and in order

#### Scenario: Save mark
- **WHEN** the mark has kind `save`
- **THEN** it fails with `unsupported` and nothing is sent

#### Scenario: Mislabelled firmware
- **WHEN** a `normal` mark's interval was flagged `possible_firmware` by the analyzer
- **THEN** it fails with `unsupported` and nothing is sent

#### Scenario: Too many reports
- **WHEN** the mark's interval holds more than 64 host-to-device reports
- **THEN** it fails with `invalid_params` and the hint suggests a narrower mark

### Requirement: No firmware or persistent-memory operations
No support or dev command SHALL start, assist or replay a firmware update, enter a
bootloader or DFU mode, or deliberately write to a device's flash or EEPROM. Payload
bytes of intervals flagged as possible firmware SHALL NOT be written to analysis
outputs or bundles.

#### Scenario: Firmware mark
- **WHEN** a session contains a mark of kind `firmware`
- **THEN** its interval appears in the analysis as a flagged summary without payload bytes, is excluded from the bundle's capture, and cannot be replayed

#### Scenario: Firmware-like traffic without a mark
- **WHEN** an interval contains a long run of large sequential transfers
- **THEN** it is flagged `possible_firmware` and its payload bytes are omitted from the outputs

### Requirement: MCP support tools
The MCP server SHALL add the tools `support_enumerate`, `support_start_session`,
`support_status`, `support_mark`, `support_analyze`, `support_bundle` and
`support_report_draft`, returning the same data as the CLI commands, with
`readOnlyHint: true` on `support_enumerate`, `support_status` and
`support_report_draft`. It SHALL NOT expose reading reports, replay, bundle approval,
report submission, capture start or session deletion.

#### Scenario: Agent enumerates
- **WHEN** an agent calls `support_enumerate` with a VID and PID
- **THEN** it receives the same redacted JSON as the CLI

#### Scenario: Agent marks an action
- **WHEN** the user tells the agent they changed a setting and the agent calls `support_mark` with a label
- **THEN** the mark is appended to the session

#### Scenario: No dangerous tools
- **WHEN** an MCP client lists the server's tools
- **THEN** none of them can read device reports, replay, approve a bundle or submit a report

### Requirement: MCP device_support prompt
The MCP server SHALL provide a prompt named `device_support`, with an optional device
argument, containing the device-support playbook for the running version.

#### Scenario: Prompt available
- **WHEN** an MCP client requests the prompt `device_support`
- **THEN** it receives the playbook text

#### Scenario: Prompt list
- **WHEN** an MCP client lists prompts
- **THEN** `device_support` is listed with a description

### Requirement: Golden files from captures
The CLI SHALL provide `lightsmith dev pcap2golden <session> --out <dir>`, which writes
one golden file per `normal` mark in the recording transport's format. It SHALL refuse
to write outside `<dir>` and SHALL NOT overwrite existing files without `--force`.

#### Scenario: Golden files
- **WHEN** `dev pcap2golden` runs on a session with three normal marks and one save mark
- **THEN** three golden files are written and the save mark is skipped with a warning

#### Scenario: Session not analyzed
- **WHEN** the session has no analysis
- **THEN** it fails with `not_found` and the hint names `support analyze`

### Requirement: Draft driver scaffolding
The CLI SHALL provide `lightsmith dev new-driver <name> --from <session> --repo
<checkout>`, which creates a driver skeleton with SPDX headers, a detector for the
session's device, protocol constants from the analysis marked as candidates, golden
tests and a protocol notes file. The scaffolded device SHALL report status `unsupported`
until completed. The command SHALL NOT register the detector, write outside the
checkout, or overwrite existing files without `--force`.

#### Scenario: Scaffold
- **WHEN** a contributor runs `lightsmith dev new-driver sc900_pro --from <session> --repo .` in a checkout
- **THEN** a new module exists under `crates/lightsmith-drivers/src/hid/sc900_pro/`, it passes `pwsh tools/check-spdx.ps1`, the workspace builds, and `HID_DETECTORS` is unchanged

#### Scenario: Existing module
- **WHEN** the target module already exists and `--force` is not given
- **THEN** it fails with `already_exists` and writes nothing
