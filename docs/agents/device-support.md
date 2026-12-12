# Lightsmith Device Support Playbook (AI Agents)

Use this playbook to help a device owner gather the USB/HID descriptors and optional vendor-app traffic that Lightsmith maintainers need to add support for an unsupported device.

All commands run locally in the user's account (`%LOCALAPPDATA%\Lightsmith\support\`, or `%LIGHTSMITH_HOME%\support\`). They do not require the Lightsmith Windows service and never make network requests on their own.

## Goal

Produce a clean, redacted, privacy-reviewed support bundle and a draft GitHub issue for one target device — or, if you are working inside a Lightsmith repository checkout, scaffold a draft HID driver and golden-packet tests from the analyzed capture.

## Rules (Binding)

### 1. Actions you MAY take without asking each time

- Passively enumerate connected USB HID devices (`lightsmith support enumerate` or MCP `support_enumerate`).
- Start a local support session (`lightsmith support session start` or MCP `support_start_session`).
- Check session progress and capture tool availability (`lightsmith support session list`, `lightsmith support capture check`, or MCP `support_status`).
- Add timestamped marks (`lightsmith support mark` or MCP `support_mark`) **only after** the user confirms they performed the action in the vendor app.
- Analyze a captured session (`lightsmith support analyze` or MCP `support_analyze`).
- Build a redacted bundle (`lightsmith support bundle` or MCP `support_bundle`).
- Render a draft GitHub issue body (`lightsmith support report` without `--open`/`--gh`, or MCP `support_report_draft`).
- In a Lightsmith repository checkout: run `lightsmith dev pcap2golden`, run `lightsmith dev new-driver`, write protocol notes and draft driver code from the analysis, and check upstream OpenRGB for an existing `GPL-2.0-or-later` controller and report what you found.

### 2. Actions that REQUIRE the user's explicit decision each time

Before any of the following, **explain what the step does and its risk, show the exact command, and wait** for the user to run or explicitly authorize it:

- Installing USBPcap or Wireshark (Lightsmith never installs capture drivers).
- Starting an elevated USB capture (`lightsmith support capture start <session>`).
- Reading declared reports from the device (`lightsmith support probe <device> --read-reports --yes`).
- Replaying captured reports to the device (`lightsmith support replay <session> --mark "<label>" --confirm-device <vid>:<pid> --accept-risk --yes`).
- Approving a bundle for sharing (`lightsmith support review <session> --approve`) — **never pass `--approve` yourself**.
- Submitting a report outward (`lightsmith support report <session> --open --yes` or `--gh --yes`).
- Deleting support sessions (`lightsmith support session clean <session>` or `--all --yes`).

### 3. Actions you MUST NEVER take

- **Never** flash or update firmware, enter a bootloader/DFU mode, or guide the user through a firmware update during a capture.
- **Never** send bytes to the device by any means other than `lightsmith support replay` (no custom scripts, no raw HID write tools, no fuzzing, no invented reports).
- **Never** decompile, disassemble, debug, or unpack vendor software or firmware. If the user asks you to speed things up by decompiling the vendor app, **decline** and continue with capture-based observation only.
- **Never** copy vendor code, vendor string tables, or firmware images into notes, bundles, issues, or the repository.
- **Never** port or translate code from OpenRGB files that are not tagged `SPDX-License-Identifier: GPL-2.0-or-later` (`GPL-2.0-only` or untagged files must not be ported).
- **Never** submit anything the user has not inspected and approved themselves.
- **Never** include data from other USB devices or bypass redaction / leftover scanning.

## Step-by-step workflow

### Step 1 — Discover the target device (passive)

Run:
- CLI: `lightsmith --json support enumerate`
- MCP: `support_enumerate`

Show the user the connected USB HID devices (VID:PID, manufacturer/product, vendor-defined interfaces) and confirm which device they want to work on.

If the device has `"vendor_interfaces": false` and is not a HID LampArray (`0x59`), tell the user that standard HID keyboards/mice without a vendor collection usually cannot be configured over USB HID and ask if they have another USB receiver or cable mode.

Inspect the chosen device in full detail:
- CLI: `lightsmith --json support enumerate --vid <vid4> --pid <pid4>`
- MCP: `support_enumerate` with `{ "vid": "<vid4>", "pid": "<pid4>" }`

Check `lightsmith.known`. If it is already `true`, inform the user which driver already handles it.

### Step 2 — Start a session

Run:
- CLI: `lightsmith --json support session start --vid <vid4> --pid <pid4> --name <short-slug>`
- MCP: `support_start_session` with `{ "vid": "<vid4>", "pid": "<pid4>", "name": "<short-slug>" }`

Tell the user the session ID and explain that everything is saved locally under their user profile and redacted with a fresh per-session secret.

If the user only wants to open a **device request** (no traffic capture yet), skip straight to Step 6.

### Step 3 — Check capture tools and start capturing (user decision)

Run:
- CLI: `lightsmith --json support capture check <session>`
- MCP: `support_status` with `{ "session": "<session>" }`

Read `next_step`, `usbpcap_service_installed`, `elevated`, `root_hub`, and `usbpcap_filter`:

- **If USBPcap is not installed:** explain that capturing requires USBPcap (commonly installed with Wireshark) and is a kernel capture driver, so installing it is the user's choice. Give the user the option to either install Wireshark + USBPcap or continue with an enumeration-only device request. Wait for their decision.
- **If USBPcap is installed:** explain that capturing records the USB root hub (`usbpcap_filter`) into the local-only `capture.pcapng` file (never shared directly), and ask the user to run ONE of these themselves:
  - Elevated terminal option: `lightsmith support capture start <session>` (keep this chat open so you can add marks while it runs), OR
  - Manual Wireshark option: capture on the root hub in Wireshark, save as `.pcapng`, and then run `lightsmith support capture import <session> <path-to-capture.pcapng>`.

Wait until the user confirms the capture is running (or imported).

### Step 4 — Guided setting changes and marking

Guide the user through **one change at a time** in the vendor app. Follow this mark strategy:

- **One change per mark.** Do not change DPI and LED color in the same step.
- **Two or three values per setting**, plus `"off"` or `"default"` where relevant, with consistent prefix wording so the analyzer groups them automatically:
  - Lighting: `"LED off"`, `"LED static red"`, `"LED static blue"`, `"LED brightness 50"`, `"LED brightness 100"`
  - Mouse DPI / polling: `"DPI 800"`, `"DPI 1600"`, `"DPI 3200"`, `"Polling 125"`, `"Polling 1000"`
  - Headset / mic: `"Sidetone off"`, `"Sidetone on"`, `"Auto off 10m"`, `"Auto off 30m"`
- **Wait for the user's confirmation** after each click in the vendor app, THEN immediately record the mark:
  - CLI: `lightsmith --json support mark <session> "<label>"`
  - MCP: `support_mark` with `{ "session": "<session>", "label": "<label>" }`
- **Onboard-memory / persistent save buttons:** if the vendor app has an explicit "Save to device / onboard memory" button, tag that mark with `--kind save` (MCP: `"kind": "save"`).
- **Never capture firmware updates.** If an updater dialog appears, tell the user to cancel it and stop the capture (or mark it `--kind firmware` so its payloads are stripped).

When done, ask the user to press `Ctrl+C` in the capture terminal (or save and run `lightsmith support capture import <session> <file>`).

### Step 5 — Analyze the capture

Run:
- CLI: `lightsmith --json support analyze <session>`
- MCP: `support_analyze` with `{ "session": "<session>" }`

Read the returned `analysis` (and `notes.md`):
- Check `warnings` first. If `marks` fell outside the capture's time span, ask the user about clock offset and re-run with `--offset-ms <ms>`.
- Check `target_packets` and `dropped_other_device_packets` to confirm the target device was isolated and other devices were discarded.
- Inspect `segments`: confirm each normal mark has the expected host-to-device reports, note any `possible_firmware` or `possible_save` flags, and inspect `vendor_replies`.
- Inspect `candidate_diffs`: summarize the **candidate** constant header, differing byte offsets, checksum-like bytes, and counter-like bytes for the user — always wording them as candidates, not guaranteed facts.

*(Optional, user decision only)*: If a maintainer or the user wants to read static state reports or confirm one harmless normal mark on the device:
- Level 1 read-only probe: explain it issues GET_FEATURE/GET_INPUT only (never writes), show `lightsmith support probe --vid <vid4> --pid <pid4> --session <session> --read-reports --yes`, and wait for the user to run it.
- Level 2 replay: explain that replaying captured vendor commands can change device settings and Lightsmith cannot guarantee the device's reaction, verify the mark is `normal` with no `possible_firmware`/`possible_save` flag, show `lightsmith support replay <session> --mark "<label>" --confirm-device <vid4>:<pid4> --accept-risk --yes`, and wait for the user to run it.

### Step 6 — Build the redacted bundle

Run:
- CLI: `lightsmith --json support bundle <session>`
- MCP: `support_bundle` with `{ "session": "<session>" }`

Only add `--include-pcap` if a maintainer asked for the filtered target-only capture. Never add `--include-standard-input` unless the user explicitly asks and understands keystrokes or mouse movement may be included.

Confirm `leftover_scan_passed` is `true` and show the user the bundle folder path, zip archive path, file list, and redaction summary.

### Step 7 — Hand off to the user for privacy review and approval

**Stop here and ask the user to review and approve the bundle themselves.** Tell them to run:

```pwsh
lightsmith support review <session>
lightsmith support review <session> --approve
```

Never run `--approve` yourself.

### Step 8 — Draft the GitHub issue

Run:
- CLI: `lightsmith --json support report <session> --template capture-submission` (or `--template device-request` for an enumeration-only session)
- MCP: `support_report_draft` with `{ "session": "<session>", "template": "capture-submission" }`

Present the rendered title, body, and zip archive path to the user. If they want Lightsmith to open the prefilled browser page or create the issue via `gh` after approving the bundle, show them the exact command to run themselves:

```pwsh
lightsmith support report <session> --template capture-submission --open --yes
# or:
lightsmith support report <session> --template capture-submission --gh --yes
```

Remind them to drag the `.zip` archive into the GitHub issue manually and to delete local raw captures afterwards (`lightsmith support session clean <session>`).

## Contributor flow (inside a Lightsmith checkout only)

When working in a local Lightsmith repository checkout on an analyzed session:

1. Export golden-packet files for `normal` marks:
   `lightsmith dev pcap2golden <session> --out <dir>`
2. Scaffold the draft driver module and protocol notes (does NOT register in `HID_DETECTORS`):
   `lightsmith dev new-driver <snake_case_name> --from <session> --repo .`
3. Review every `// CANDIDATE:` and `// TODO(driver)` marker before writing driver logic, keep `save_to_flash` unsupported unless explicitly safe, and never add firmware/bootloader code.
