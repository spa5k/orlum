# Accepted Protocol Notes

This folder stores protocol documentation accepted from verified Orlum device support submissions and public specifications.

## File naming

Name each file `<vendor>-<model>.md` in lowercase kebab-case (for example `pixart-sc900pro.md` or `compx-24g-receiver.md`).

Every HID driver implemented from a capture submission MUST reference its protocol notes file in its module-level doc comment (for example `//! Protocol notes: docs/protocols/<vendor>-<model>.md`).

## Sources that are not in the repository

Some notes name a file under `<research>\`. That is the author's folder of downloaded vendor packages
and SDKs. They were read as data, never run, and are not part of the repository.

## Required sections

Each protocol notes file MUST contain:

1. **Device identification:** manufacturer, product name, USB `VID:PID`, bus, and relevant HID interfaces / usage pages / report IDs and byte lengths.
2. **Source submissions:** links to the GitHub `capture-submission` (and `device-request`) issue(s) and contributor credit.
3. **Confirmed vs. candidate table:** explicitly distinguish behavior confirmed on hardware from candidate observations not yet verified.
4. **Observed reports and field layout:** report IDs, byte lengths, constant headers, field offsets, encodings, checksums/counters, and vendor replies.
5. **Safety notes:** explicitly document which reports are volatile runtime commands versus persistent onboard-memory `save` commands (which Orlum does not send), and confirm no firmware/DFU commands are documented or used.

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

### Index of notes

- [AMD graphics cards through ADLX](amd-adlx.md)
- [ASRock protocol notes](asrock.md)
- [Aqua Computer protocol notes](aqua-computer.md)
- [Alienware protocol notes](alienware.md)
- [ASUS protocol notes](asus.md)
- [Aula protocol notes](aula.md)
- [Compx protocol notes](compx.md)
- [Cooler Master protocol notes](cooler-master.md)
- [Corsair protocol notes](corsair.md)
- [Deepcool protocol notes](deepcool.md)
- [Ducky protocol notes](ducky.md)
- [EK protocol notes](ek.md)
- [Elgato protocol notes](elgato.md)
- [Endgame Gear protocol notes](endgame-gear.md)
- [EVGA protocol notes](evga.md)
- [Fifine protocol notes](fifine.md)
- [Gigabyte protocol notes](gigabyte.md)
- [Glorious protocol notes](glorious.md)
- [Govee LAN API](govee.md)
- [GPU lighting: NVIDIA illumination zones through NVAPI](gpu-lighting.md)
- [G.Skill protocol notes](gskill.md)
- [HP Omen / Victus protocol notes](hp-omen.md)
- [HyperX protocol notes](hyperx.md)
- [ITE 829x laptop keyboard and lightbar protocol notes](ite-829x.md)
- [Keychron protocol notes](keychron.md)
- [Kingston FURY protocol notes](kingston-fury.md)
- [Lian Li protocol notes](lian-li.md)
- [LIFX LAN protocol](lifx.md)
- [Lenovo Legion protocol notes](lenovo-legion.md)
- [Logitech HID++ 2.0 (`logitech_hidpp` driver)](logitech.md)
- [MSI protocol notes](msi.md)
- [Nanoleaf OpenAPI and external control](nanoleaf.md)
- [NZXT protocol notes](nzxt.md)
- [OEM keyboard and mouse chipsets — protocol notes](oem-chipsets.md)
- [Patriot protocol notes](patriot.md)
- [Phanteks protocol notes](phanteks.md)
- [Philips Hue protocol notes](philips-hue.md)
- [QMK / VIA raw HID lighting (`qmk_via` driver)](qmk-via.md)
- [Razer protocol notes](razer.md)
- [Redragon protocol notes](redragon.md)
- [Roccat / Turtle Beach protocol notes](roccat.md)
- [Sapphire protocol notes](sapphire.md)
- [SDK bridges: vendor SDK interface notes](sdk-bridges.md)
- [SMBus DRAM RGB - generic notes](smbus-dram.md)
- [SteelSeries protocol notes](steelseries.md)
- [Sony protocol notes](sony-controllers.md)
- [TeamGroup protocol notes](teamgroup.md)
- [Thermaltake protocol notes](thermaltake.md)
- [TP-Link Kasa legacy protocol (port 9999)](tp-link-kasa.md)
- [Twinkly xled protocol](twinkly.md)
- [WiZ local UDP API](wiz.md)
- [Wooting protocol notes](wooting.md)
- [Yeelight Inter-Operation protocol](yeelight.md)
- [Zotac protocol notes](zotac.md)
