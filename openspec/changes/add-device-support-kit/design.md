# Design

## Context

- The project already has two read-only inspection examples: `hid-inventory` (what produced `docs/hardware-inventory.md`) and `mystic-probe` (descriptor + GET_FEATURE dump). They show the approach works and what a driver author needs first.
- docs/PLAN.md §5 planned golden-packet driver tests fed from USBPcap/Wireshark captures through a recording `Transport`; the tests were deferred for the first driver for lack of a capture tool.
- The CLI contract: `--json` envelope, never prompts, consent by flags (`openspec/config.yaml` "CLI"). Agent policy is advisory; the OS token is the real boundary (PLAN §18b #5).
- The licensing rule for existing open-source protocol code: `AGENTS.md` "OpenRGB porting rule".
- Binding rules for this change: `config.yaml` "Device support safety rules". Owner decision: PLAN §18d #4.

## Goals / Non-Goals

**Goals:** a non-expert with an agent can produce a submission a maintainer can write a driver from; the default path cannot harm a device or leak personal data; every risky or outward step is explicit, visible and the human's decision; output is deterministic and diff-friendly.

**Non-Goals:** automatic driver generation; a general USB reverse-engineering suite; any network service.

## Decisions

### D1. Runs in the user's CLI process, in a new library crate
`lightsmith-support` holds the logic; `lightsmith-cli` exposes it as `support …`, `lightsmith-mcp` as tools. No daemon, no IPC method: enumeration needs no hardware ownership, sessions are personal files, and nothing here should run as LocalSystem. Sessions live under the **user** root (`%LOCALAPPDATA%\Lightsmith\support\`, or `LIGHTSMITH_HOME`) even when the service is installed.
*Alternative:* put it in `lightsmith-drivers`. Rejected: pcap parsing, zip and markdown rendering do not belong in the driver crate, and the MCP library needs it without the CLI binary.

### D2. Three levels of contact with the device
| Level | Command | What reaches the device | Consent |
| --- | --- | --- | --- |
| 0 Passive | `support enumerate`, everything in sessions/capture/analyze/bundle/report | Nothing from Lightsmith. Descriptors come from what Windows already cached at plug-in | none |
| 1 Read | `support probe <device> --read-reports --yes` | GET_FEATURE / GET_INPUT for report ids the descriptor declares, at most 10 per second, each id once | flags |
| 2 Replay | `support replay <session> --mark <label> --confirm-device <vid4>:<pid4> --accept-risk --yes` | Byte-identical copies of host-to-device reports captured from the vendor app under that mark | flags + D8 rules |

There is no level that sends bytes invented by Lightsmith, the user or an agent. A missing consent flag is `invalid_params` with reason `consent_required` and a hint that states plainly what the flag allows. Level 0 never opens a HID handle for I/O; where a descriptor is only obtainable by opening the device, it opens with zero access rights (query only).

### D3. `support enumerate` output
One JSON document (also saved as `enumerate.json` in a session):
```json
{"tool":{"lightsmith":"0.x.y","schema":"lightsmith.support.v1"},
 "host":{"os":"Windows 11 26200","arch":"x64"},
 "device":{"bus":"hid","vid":"093a","pid":"522c","manufacturer":"Pixart","product":"SC900PRO",
           "serial":"redacted:7f3a91c2","usb":{"bcd_device":"0105","class":0,"speed":"full","port_chain":"redacted:1b44e0aa"},
           "driver":{"service":"HidUsb","provider":"Microsoft","inf":"input.inf"}},
 "interfaces":[{"number":2,"class":3,"subclass":0,"protocol":0,
   "collections":[{"usage_page":"ff00","usage":"0001",
     "reports":{"input":[{"id":4,"bytes":64}],"output":[{"id":4,"bytes":64}],"feature":[{"id":5,"bytes":33}]}}],
   "report_descriptor_hex":"06 00 ff 09 01 a1 01 …"}],
 "lightsmith":{"known":false,"driver":null,"status":null},
 "redactions":[{"field":"device.serial","rule":"serial"}]}
```
Sources: SetupAPI/CfgMgr device properties, hidapi for collections and the (reconstructed) report descriptor, `HidP_GetCaps`/value caps for report sizes. Selection: `--vid/--pid`, a Lightsmith device id, or no argument to list every USB HID device in summary form (the same table as `docs/hardware-inventory.md`). Standard keyboards/mice with no vendor collection are listed but flagged `"vendor_interfaces": false`, because there is nothing to learn from them.

### D4. Sessions and marks
`support session start <device> [--name <slug>]` creates `<root>\support\<yyyymmdd-hhmm>-<vid>-<pid>[-slug]\` with `session.json` (schema, device key, created, per-session redaction salt, consent log, tool versions) and `enumerate.json`, and prints the session id. `support mark [<session>] "<label>" [--kind normal|firmware|save]` appends `{t_utc, t_qpc, label, kind}` to `marks.jsonl`; without a session argument it uses the most recently started one. `kind` matters: `save` is for "Save to device/onboard memory" buttons and `firmware` for anything in an updater; both are analyzed but can never be replayed (D8) and `firmware` payloads never enter a bundle. Labels are free text the user or agent chooses ("DPI 800", "DPI 1600", "LED off"); the playbook teaches **one change per mark, two values per setting**. `support session list`, `support session clean <session>|--all [--yes]` (deletes; raw captures are large and sensitive).

### D5. Capture: guide first, automate where safe
`support capture check` reports: USBPcap installed (service + `USBPcapCMD.exe`), Wireshark/tshark present, whether the shell is elevated, which root hub the target device hangs off, and the next step in words. Lightsmith does not install USBPcap.
`support capture start <session> [--duration <s>]` runs `USBPcapCMD.exe` against that root hub, writing `capture.pcapng` in the session, in the foreground until Ctrl+C or the duration elapses; marks are made from a second terminal (or by the agent through MCP). It needs elevation: otherwise `permission_denied`/`not_elevated`. Not installed: `unsupported`/`usbpcap_not_installed` with the manual route in the hint.
`support capture import <session> <file>` accepts a pcap/pcapng recorded by hand in Wireshark; marks are aligned by wall-clock time (both are UTC), with `--offset-ms` for clock corrections.
*Alternative:* ship our own capture driver or use ETW USB tracing. Rejected: a kernel component is far beyond scope; ETW traces are harder to obtain and parse for end users. USBPcap is what OpenRGB contributors already use.

### D6. Analyzer
Pure Rust, portable, no tshark. Input: pcap/pcapng with USBPcap link type, `marks.jsonl`, `enumerate.json`. Steps:
1. Find the target's device address from descriptor traffic or VID/PID in the capture; drop every packet of every other device immediately (in memory; nothing else is ever written out).
2. Classify transfers: control SET_REPORT/GET_REPORT (feature/output/input, report id), interrupt OUT/IN per endpoint, and map endpoints to interfaces/collections using `enumerate.json`.
3. Segment by marks: each interval from a mark to the next is that label's traffic; traffic before the first mark is "startup".
4. Per segment: ordered host-to-device reports, deduplicated with counts; device-to-host replies kept only for vendor collections.
5. Differences: for labels that differ only in a value ("DPI 800" vs "DPI 1600"), align equal-length reports with the same id and list bytes that differ; flag constant headers, likely checksums (last byte/word changing with any change), counters and echo replies. These are **candidates**, worded as such.
6. Flags: `possible_firmware` (large sequential transfers, DFU class requests, or anything under a `firmware` mark), `possible_save` (reports seen only under `save` marks).
Output: `analysis.json` (machine-readable, stable ordering) and `notes.md` (a human summary: device, interfaces, per-label report tables in hex, candidate fields, open questions).

### D7. Privacy: redaction, the keystroke problem, bundle and review
**The keystroke problem.** USBPcap records a whole root hub. A raw capture can contain keystrokes, mouse movement, storage traffic and other devices' serials. Therefore:
- `capture.pcapng` is **raw, local only** and is never copied into a bundle.
- A bundle's optional capture (`--include-pcap`) is a rewritten file containing only the target device's packets, with input reports from standard HID collections (Generic Desktop keyboard/keypad/mouse, Consumer) removed, and string-descriptor responses carrying the serial overwritten with same-length filler. `--include-standard-input` restores those input reports for the rare device that needs them, and the review step prints a prominent warning that typed keys may be included.
- `analysis.json` and `notes.md` are built from the same filtered view.

**Redaction rules** (applied to every text file in the bundle; each hit recorded in `REVIEW.md`):
| What | Replaced with |
| --- | --- |
| USB/HID serial numbers | `redacted:<8 hex>` (HMAC of the value with the session salt: stable within a bundle, unlinkable across bundles) |
| Container ids, port chains, device instance paths | same scheme |
| Windows user name, machine name, domain | `<user>`, `<machine>` |
| Paths under the user profile, `%LOCALAPPDATA%`, `%ProgramData%` | environment-variable form |
| SIDs, MAC addresses, IPv4/IPv6 addresses, e-mail addresses | `<sid>`, `<mac>`, `<ip>`, `<email>` |
A final **leftover scan** searches every bundle file (including binary, as UTF-8 and UTF-16LE) for the current user name, machine name and the original serial strings; any hit fails the bundle (`internal`, with the file and offset) rather than shipping it.

**Bundle.** `support bundle <session> [--include-pcap]` writes `bundle\`: `manifest.json`, `enumerate.json`, `analysis.json`, `notes.md`, `marks.json`, `probe.json` (if level 1 was used), `capture.filtered.pcapng` (optional), and `REVIEW.md`; then `lightsmith-support-<vid>-<pid>-<yyyymmdd>.zip` beside it. `manifest.json` has every file's size and SHA-256, tool version, consent log, and a statement of what was excluded.

**Review.** `support review <session>` prints `REVIEW.md` content: the file list with sizes, every redaction with counts, what was left out (raw capture, other devices, standard input, firmware segments), any warnings, and the path to open the folder. `support review <session> --approve` records the bundle hash as approved in `session.json`. Rebuilding the bundle clears the approval. Approval is the human's act: it is not exposed over MCP, and the playbook forbids agents from passing the flag.

### D8. Replay: the only write, tightly fenced
Purpose: confirm that "report X sets DPI to 1600" before a maintainer builds on it. Rules, all enforced in code:
- Only host-to-device reports present in this session's analysis, sent byte-identically, in captured order, on the same interface/report type.
- Only from marks of kind `normal`. Segments flagged `possible_firmware` or `possible_save` are refused even if mis-labelled.
- HID interfaces only; devices whose descriptors show a DFU interface or a bootloader VID/PID from the built-in list are refused.
- At most one report per 20 ms and 64 reports per run; one mark per run.
- `--confirm-device <vid4>:<pid4>` must match the connected device; `--accept-risk` and `--yes` are required; the command prints (stderr) a fixed warning that replaying vendor commands can change device settings and that Lightsmith cannot guarantee the device's reaction.
- Takes the `Global\Lightsmith.HardwareOwner` mutex; if the service is driving this device the command fails with `ownership_conflict`.
- Logged in the session's consent log and shown in the bundle.
Lightsmith cannot know what an unknown device does with a report. The fence is therefore "only what the vendor's own software was seen doing in normal use", plus exclusion of the two kinds of action that are designed to be persistent.
*Alternative:* allow hand-written or agent-written reports behind the same flags. Rejected by the safety rules: that is how devices get bricked.
*Alternative:* no write path at all. Considered; kept because confirming a finding on the real device is what turns notes into a driver, and the fence is narrow.

### D9. `support report`
`support report <session> [--template device-request|capture-submission]` renders an issue title and markdown body from the bundle (device, interfaces, summary table, the first lines of `notes.md`, checklist of what the bundle contains, the submission statement) to stdout / `data.body`. It needs no approval because nothing leaves the machine.
Submitting is separate and explicit, and requires an approved bundle (`invalid_params`/`not_reviewed` otherwise):
- `--open --yes`: opens the default browser on `https://github.com/spa5k/lightsmith/issues/new?template=<file>&title=…&body=…` (body trimmed to fit URL limits, with a note to paste the rest).
- `--gh --yes`: runs the user's `gh issue create --repo spa5k/lightsmith --title … --body-file …`; fails with `unsupported` if `gh` is missing or not signed in.
Neither can attach the zip (GitHub offers no way to do that from a URL or `gh issue create`), so the command ends by telling the user to drag the zip into the issue, and prints its path. The repository slug is a build-time constant overridable with `--repo`.

### D10. Agent integration
- **Playbook** `docs/agents/device-support.md`: a self-contained prompt. Sections: goal; the rules (D11); the step list with exact commands and what to say to the user at each step; how to choose marks (one change at a time, two or three values per setting, include "off"/"default"); how to read `analysis.json`; how to write good notes; when to stop and ask. It is plain markdown so it works pasted into any agent.
- **MCP prompt** `device_support` (argument: optional device) returning the same text, version-matched to the binary (embedded with `include_str!`).
- **MCP tools** (thin wrappers over the library): `support_enumerate` (read-only), `support_start_session`, `support_status` (read-only: sessions, capture tool check, whether a capture is running/imported, marks so far), `support_mark`, `support_analyze`, `support_bundle`, `support_report_draft` (read-only). Outputs are the same JSON as the CLI.
- **Not on MCP:** `probe --read-reports`, `replay`, `review --approve`, `report --open|--gh`, `capture start` (needs elevation and runs in the foreground), `session clean`.
The agent's part in a capture is conversational: it tells the user what to click in the vendor app, then calls `support_mark`.

### D11. What an agent may and may not do
May, without asking each time: enumerate; start a session; check capture tools; add marks the user confirmed; analyze; build a bundle; draft a report; in a repository checkout, run `dev new-driver`, `dev pcap2golden`, write protocol notes and driver code from the analysis; check OpenRGB for an existing `GPL-2.0-or-later` controller and say so.
Must ask the user first, every time, and let the user run or explicitly authorise the command: installing USBPcap/Wireshark; starting an elevated capture; `--read-reports`; `replay`; `review --approve`; `report --open|--gh`; deleting sessions.
Must never: flash or update firmware, or guide the user through it as part of a capture; send any report to the device by any other means (scripts, other tools) — the kit's replay is the only write; decompile, disassemble, debug or unpack vendor software or firmware; copy vendor code, strings tables or firmware images into notes, bundles, issues or the repository; port from OpenRGB files not tagged `GPL-2.0-or-later`; submit anything the user has not reviewed; include other devices' data.
These rules are advisory for an agent with a shell (it could ignore them), which is why the dangerous steps are also fenced in code (D2, D7, D8) and kept off MCP.

### D12. Legal position, stated plainly
The method is interoperability by observation: recording what the user's own device and lawfully used vendor app say to each other on the user's own machine, and describing the wire format. The kit and docs do not help circumvent protections, do not extract code, and the submission templates ask the contributor to confirm that. Laws differ by country and this is not legal advice; issues where a contributor reports having decompiled vendor software get the `legal-review` label and their findings are not used. Existing open-source knowledge is used under its licence: OpenRGB files tagged `GPL-2.0-or-later` may be ported with attribution; anything else is a reference for facts only if its licence allows, and otherwise is not read by the person writing the driver.

### D13. From session to draft driver (contributors)
- `lightsmith dev pcap2golden <session> --out <dir>`: for each `normal` mark, writes a golden file of the host-to-device reports (and expected replies) in the recording `Transport`'s text format, named after the label.
- `lightsmith dev new-driver <name> --from <session> --repo <checkout>`: copies the template in `crates/lightsmith-drivers/templates/hid_driver/` into `src/hid/<name>/` with the SPDX header, a detector for the session's VID/PID/usage page, a `protocol.rs` whose constants and report layouts are filled from `analysis.json` with every inferred field marked `// CANDIDATE:`, a device that reports status `unsupported` until `// TODO(driver)` items are done, golden tests wired to the `pcap2golden` output, and `docs/protocols/<vendor>-<model>.md` seeded from `notes.md`. It never registers the detector in `HID_DETECTORS`; a human does that in review.
Both refuse to write outside `--repo` and never overwrite without `--force`.

### D14. GitHub side
- `.github/ISSUE_TEMPLATE/device-request.yml` (existing file and `device-request` label kept): adds fields for the `support enumerate` JSON, the vendor app name/version, which settings matter to the requester, and a checkbox for willingness to capture.
- `.github/ISSUE_TEMPLATE/capture-submission.yml` (new): link to the request issue, the `support report` body, the attached bundle, kit version, and required confirmations (own device and captures; no decompiling; reviewed the bundle; no firmware update during capture; licence grant of the notes under GPL-3.0-or-later).
- Labels: `device-request`, `needs-capture`, `capture-submitted`, `protocol-notes`, `driver-wanted`, `driver-in-progress`, `legal-review`.
- `docs/device-support/README.md` (users): what is collected, what is never collected, the steps with and without an agent.
- `docs/device-support/maintainers.md`: triage (labels, checking the bundle manifest and the statement), verifying a bundle (hashes, no leftover personal data, no firmware), licence check of any prior art, writing `docs/protocols/<vendor>-<model>.md`, scaffolding, golden tests, asking the submitter for a replay confirmation or a test build, crediting the submitter, closing the loop.

## Risks / Trade-offs

- **A device damaged by a replay** → narrow fence (D8), loud warning, off MCP, not needed for a submission at all.
- **Personal data in a submission** → raw capture never bundled, target-only filter, standard-input stripping, redaction, leftover scan that fails closed, human review with an explicit approval step.
- **Agents ignoring the playbook** → code-level fences for every harmful or outward action; honest statement that a shell-capable agent is bounded only by the OS.
- **USBPcap friction** (admin, kernel driver, sometimes needs a replug) → `capture check` explains each obstacle; manual Wireshark + `capture import` is always available.
- **Analyzer over-claims** → output is worded as candidates; `notes.md` separates observed bytes from interpretation; maintainers verify with golden tests and a tester.
- **Windows descriptor reconstruction differs from the raw descriptor** → noted in `enumerate.json` (`"report_descriptor_source":"reconstructed"`); the capture, when present, contains the real one.
- **Scope** → large; the task list is ordered so that enumerate + bundle + report (useful alone) land before capture and analysis, and replay and scaffolding come last.
