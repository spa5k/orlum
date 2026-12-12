# Accepted Protocol Notes

This folder stores protocol documentation accepted from verified Lightsmith device support submissions and public specifications.

## File naming

Name each file `<vendor>-<model>.md` in lowercase kebab-case (for example `pixart-sc900pro.md` or `compx-24g-receiver.md`).

Every HID driver implemented from a capture submission MUST reference its protocol notes file in its module-level doc comment (for example `//! Protocol notes: docs/protocols/<vendor>-<model>.md`).

## Required sections

Each protocol notes file MUST contain:

1. **Device identification:** manufacturer, product name, USB `VID:PID`, bus, and relevant HID interfaces / usage pages / report IDs and byte lengths.
2. **Source submissions:** links to the GitHub `capture-submission` (and `device-request`) issue(s) and contributor credit.
3. **Confirmed vs. candidate table:** explicitly distinguish behavior confirmed on hardware from candidate observations not yet verified.
4. **Observed reports and field layout:** report IDs, byte lengths, constant headers, field offsets, encodings, checksums/counters, and vendor replies.
5. **Safety notes:** explicitly document which reports are volatile runtime commands versus persistent onboard-memory `save` commands (which Lightsmith does not send), and confirm no firmware/DFU commands are documented or used.

## Strictly prohibited content

Do **not** commit any of the following into `docs/protocols/` (or anywhere else in the repository):

- Vendor source code, decompiled or disassembled output, or vendor string tables
- Firmware images, bootloader dumps, or firmware-update packet captures
- Raw `capture.pcapng` files
- Unredacted serial numbers, Windows usernames, machine names, or personal file paths
- Code or verbatim tables copied from `GPL-2.0-only` or untagged OpenRGB files (see [docs/device-support/maintainers.md](../device-support/maintainers.md))

## Brand research notes

Files named after a brand or a topic (for example `razer.md`, `oem-chipsets.md`,
`gpu-lighting.md`) are a second kind of note, added by the change
`add-broad-device-support`. They are **research notes, unverified on hardware**: device
tables, transports, packet layouts and the vendor software of one brand, gathered from public
open-source projects and from static inspection of vendor installers (device databases,
manifests and strings only; nothing was executed, decompiled or copied).

Each brand note has these sections: summary, sources (with the licence of every open-source
file, and for OpenRGB files the SPDX tag, because only `GPL-2.0-or-later` files may be ported),
device table, protocol families, vendor software, confidence, implementation recommendation.

The prohibited-content rules above apply to them too. A driver or protocol pack built from a
brand note is `experimental` until someone confirms it on real hardware; see
`docs/protocol-packs.md` and `docs/supported-devices.md`.

Index: see the list of brand notes in `docs/supported-devices.md`.
