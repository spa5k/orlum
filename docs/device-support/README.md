# Helping Lightsmith Support Your Device

Lightsmith's **device support kit** (`lightsmith support …`) lets you (or an AI coding agent working with you) gather the USB/HID descriptor information and optional vendor-app traffic needed to write a clean, safe driver for an unsupported device — without sending raw captures or personal data off your machine.

Everything runs locally under your user account (`%LOCALAPPDATA%\Lightsmith\support\`, or `%LIGHTSMITH_HOME%\support\`). It does not require the Lightsmith Windows service and never makes network requests on its own.

## Privacy: what is collected and what is never shared

### What a bundle contains

- **Redacted USB/HID enumeration (`enumerate.json`)** — VID, PID, manufacturer/product names, USB interfaces, HID collections, declared report IDs and byte sizes, driver binding, and OS build (no username or hostname).
- **Timestamped labels (`marks.json`)** — the short action labels you recorded (for example `"DPI 800"`, `"LED red"`).
- **Protocol analysis (`analysis.json`, `notes.md`)** — if you captured traffic, host-to-device reports per label, vendor-collection replies, and byte-level candidate diffs for your target device only.
- **Optional read-only probe (`probe.json`)** — only if you explicitly ran `support probe --read-reports --yes`.
- **Optional filtered capture (`capture.filtered.pcapng`)** — only if you explicitly passed `--include-pcap` when bundling.
- **Manifest & review (`manifest.json`, `REVIEW.md`)** — exact file list, byte sizes, SHA-256 checksums, redaction counts, consent log, and list of everything excluded.

### What is never shared (and how keystrokes are protected)

- **Raw USB captures (`capture.pcapng`) never leave your machine.** USBPcap records an entire USB root hub, which can include other devices such as your keyboard or mouse. `capture.pcapng` stays strictly in your local session folder and is never copied into a bundle.
- **Standard HID input reports are stripped by default.** Even when you pass `--include-pcap`, `capture.filtered.pcapng` contains **only** the target device's packets, with standard HID keyboard, keypad, mouse, pointer, and consumer-control input reports removed, and with any device serial strings overwritten with filler.
  - Standard input reports are included **only** if you explicitly add `--include-standard-input`, in which case `support review` prints a prominent warning that typed keys or pointer movement may be present.
- **Firmware transfers are never included.** Any segment marked `--kind firmware` or detected as `possible_firmware` has its payload bytes omitted from `analysis.json`, `notes.md`, and `capture.filtered.pcapng`.
- **Personal identifiers are redacted and fail-closed scanned.**
  - Serial numbers, container IDs, USB port chains, and device instance paths are replaced with `redacted:<8hex>` values keyed to a random per-session salt (consistent inside one bundle, unlinkable across sessions).
  - Windows usernames, machine names, domains, user-profile paths, SIDs, MAC addresses, IP addresses, and e-mail addresses are replaced with neutral placeholders.
  - Before any zip archive is created, a **leftover scan** checks every bundled file (both UTF-8 and UTF-16LE) for your Windows username, machine name, and original device serials. If anything slips through, bundling aborts and creates no archive.
- **Nothing leaves your machine without your review and consent.** You inspect `REVIEW.md`, approve the exact bundle hash yourself, and choose whether to paste the draft issue text manually or pass `--open --yes` / `--gh --yes`.

## Workflow with an AI agent (recommended)

1. Connect your AI agent to Lightsmith's MCP server (`lightsmith mcp`), or open a terminal-capable agent and give it the playbook in [docs/agents/device-support.md](../agents/device-support.md) (MCP clients can load the built-in `device_support` prompt directly).
2. Tell the agent which device you want supported (for example "help me collect support data for my SC900PRO mouse").
3. The agent can passively enumerate your devices, start a session, check capture tools, guide you through one change at a time in the vendor app, add marks after you confirm each change, run the analyzer, build the redacted bundle, and render a draft GitHub issue.
4. **Steps that always remain your decision:** installing USBPcap/Wireshark, running an elevated capture, running `support probe --read-reports --yes`, running `support replay`, approving a bundle (`support review --approve`), submitting a report (`support report --open|--gh --yes`), and deleting sessions.

## Workflow by hand (CLI)

### Part A — Enumeration-only device request (no capture software needed)

Useful right away when opening a device support request:

```pwsh
# 1. List connected USB HID devices (passive; sends nothing to any device)
lightsmith support enumerate

# 2. Start a session for your target device (replace VID/PID from step 1)
lightsmith support session start --vid 093a --pid 522c --name my-mouse

# 3. Build a redacted bundle and deterministic zip archive
lightsmith support bundle

# 4. Inspect every file, size, redaction count, and exclusion
lightsmith support review

# 5. Approve this exact bundle after inspecting it
lightsmith support review --approve

# 6. Render a GitHub issue draft (prints to stdout; starts nothing)
lightsmith support report --template device-request
```

To open the prefilled GitHub issue page in your browser (or submit via GitHub CLI `gh`) after approving:

```pwsh
lightsmith support report --template device-request --open --yes
# or:
lightsmith support report --template device-request --gh --yes
```

GitHub does not allow attaching zip files via URL or `gh issue create`, so `support report` prints the path to the `.zip` archive to drag into the issue page.

### Part B — Capturing vendor-app traffic (for writing a driver)

Capturing shows maintainers the exact HID reports the vendor app sends when you change settings:

```pwsh
# 1. Check whether USBPcap/Wireshark are installed, whether your shell is elevated,
#    and which USB root hub your device uses (installs nothing)
lightsmith support capture check

# 2a. Record directly from an elevated terminal (stops on Ctrl+C or --duration)
lightsmith support capture start <session-id> --duration 120

# 2b. Or record manually in Wireshark with USBPcap and import the capture
lightsmith support capture import <session-id> C:\path\to\capture.pcapng
```

While capturing, open a second normal terminal and change **one setting at a time** in the vendor app (testing two or three values per setting, plus "off" or "default"), marking each change right after you make it:

```pwsh
lightsmith support mark "DPI 800"
lightsmith support mark "DPI 1600"
lightsmith support mark "LED static red"
lightsmith support mark "LED off"
# If you click a "Save to onboard memory" button, tag it as save:
lightsmith support mark "Save to device" --kind save
```

Never run a firmware update during a capture. If an updater window pops up accidentally, stop the capture or mark it `--kind firmware` so its payloads are excluded.

Then analyze, bundle, review, approve, and draft the `capture-submission` report:

```pwsh
lightsmith support analyze <session-id>
lightsmith support bundle <session-id>
lightsmith support review <session-id>
lightsmith support review <session-id> --approve
lightsmith support report <session-id> --template capture-submission
```

Add `--include-pcap` to `support bundle` if a maintainer asks for the filtered target-only capture.

## Optional steps and their risks

| Step | Command | Risk & safeguards |
| --- | --- | --- |
| Passive enumeration | `support enumerate` | None (Level 0). Reads only OS-cached descriptors; sends nothing to the device. |
| Read-only report probe | `support probe <device> --read-reports --yes` | Low (Level 1). Sends HID `GET_FEATURE` / `GET_INPUT` only for report IDs declared by the descriptor, once each, at ≤ 10/s. Never sends `SET` or output reports. Requires `--read-reports --yes`. |
| Filtered capture in bundle | `support bundle <session> --include-pcap` | Low privacy risk. Drops other devices, firmware payloads, and standard HID keyboard/mouse/consumer input reports, and overwrites serials. Never add `--include-standard-input` unless a maintainer specifically asks for it. |
| Captured command replay | `support replay <session> --mark "<label>" --confirm-device <vid>:<pid> --accept-risk --yes` | Moderate (Level 2). Sends byte-identical copies of host-to-device reports the vendor app itself sent under that `normal` mark, capped at 64 reports and ≤ 1 per 20 ms. Refuses `save`/`firmware` marks, non-HID interfaces, and bootloader/DFU devices. Requires all three consent flags and stops if the Lightsmith service owns hardware. Not needed for submitting a capture. |

## Deleting everything afterwards

Raw captures can be large and contain traffic from other devices on the same USB root hub. Delete your session data once your issue is filed (or at any time):

```pwsh
# List sessions
lightsmith support session list

# Delete one session
lightsmith support session clean <session-id>

# Delete every local support session (requires --yes)
lightsmith support session clean --all --yes
```
