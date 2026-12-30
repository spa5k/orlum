---
name: orlum-add-device
description: Get a keyboard, mouse, headset, light strip or other RGB device working in Orlum when Orlum does not show or light it yet. Use when the user asks to add or support a device, says a device is missing or "unsupported" in Orlum, says an "Experimental" device does not light correctly, wants to write a protocol pack, or record what a vendor app sends so that support can be built.
---

# Add a device to Orlum

Most devices do not need new code. Go through the steps in order and stop at the first one that
fits. Say which case it is before you change anything.

## Rules

- **Never invent bytes.** Everything sent to a device comes from a capture of the vendor's own
  app, from published protocol notes, or from a built-in pack for the same protocol. No
  guessing, no trying values to see what happens. A wrong report can break a device for good.
- **Never** touch firmware, a bootloader, or a "save to device" command.
- **Never** decompile or disassemble vendor software.
- **Anything that needs administrator rights is the user's step.** Show the exact lines, say
  what they do, and wait.
- Say plainly that an experimental driver or a new pack has not been tested on this device.

## 1. Look

Ask first what the user wants to control (lights, battery, DPI, a mute button) and whether the
vendor's app can do it. If the vendor's app cannot, Orlum almost certainly cannot either.

```sh
orlum --json devices
orlum --json support enumerate       # every USB HID device; sends nothing to any of them
```

Find the device's `vid` and `pid` and confirm with the user that it is the right one. Then read
its `orlum` block in the second output:

| `orlum` | Case |
| --- | --- |
| `known: true`, `status: "verified"` | It should work already. Read `status` and `hint` in `devices`: asleep, or held by another app. |
| `known: true`, `status: "experimental"` | A driver exists and is on by default, but nobody has confirmed it on this device. Go to step 2. |
| `known: false` | No driver. Go to step 3. |
| Not in the list | Ask whether it is plugged in and awake. If it is, it is not a USB HID device. Memory, graphics cards, Hue, WLED and other network lights have their own sections in `config.toml`: see "Supported hardware" in Orlum's README. |

A wireless device can show up under its receiver's name.

On macOS `support enumerate` lists no devices yet. Find the `vid` and `pid` with
`system_profiler SPUSBHostDataType`, look them up in `orlum --json pack list --built-in`, and go
on from step 2 or 3.

## 2. Test a driver that exists

These drivers were written from protocol notes and never tried on the real device. They are on by
default, and the app marks their devices "Experimental". With the vendor's app closed, check that
`devices` lists the device as `ok`, set one plain color, ask the user what they see, and try a
second color. Go to step 5 with the answer, good or bad.

- `unsupported`: someone switched the driver off. `orlum driver enable <driver>` switches it on
  (`orlum driver list` shows the name).
- It misbehaves: "Experimental support" on the device's page in the app switches it off, or
  `orlum driver disable <driver>`.
- It lights wrongly, and you have evidence for other bytes: write a pack (step 4). It takes the
  device over from the untested driver for the trial.

Both commands need an administrator terminal on Windows (a normal one on macOS) and work at once,
without a restart. Some network and SDK drivers answer with a `restart_required` warning; its hint
says how.

## 3. No driver: is it a known protocol?

Many models share one protocol and differ only in product id and light count.

```sh
orlum --json pack list --built-in    # built-in packs with every vid:pid they cover
orlum pack show <id>                 # the full text of one
```

Look for a pack of the same vendor and kind of device, and for public protocol notes or source
code that name this `vid:pid`. If the user says that such notes exist, ask for the link and read
them. From OpenRGB, use only files marked `GPL-2.0-or-later`.

- **Notes or a capture for this model:** write a pack (step 4).
- **Only a sister model has a pack:** you may try its layout unchanged (step 4) when the device has an
  interface with the same usage page and a report of the same id and length (`support enumerate
  --vid <vid> --pid <pid>` lists them). Tell the user that it is a guess about the model, not
  about the bytes, and say so in `notes`. If several packs fit, try one at a time, the newest
  model first.
- **Neither:** tell the user that it will not work today and let them choose:

  - **Record what the vendor app sends.** This needs Windows, USBPcap (a capture driver), and some
    guided clicking. It is what support can be built from, and its analysis is evidence for a pack.
  - **Send a request without a recording.** Quick, but someone else has to have the device.

Both of these are in `references/device-support.md`. Both end in a redacted bundle that the user reviews
and can send to Orlum's maintainers.

A pack can describe a fixed byte layout with colors and a checksum. A device that needs a
handshake or encryption needs a driver in Rust: send the bundle.

## 4. Write a pack

A pack is one TOML file. The format is in `references/protocol-packs.md`. Start from the
closest built-in pack, give it a new `id`, save it as `<id>.toml`, and keep
`status = "experimental"`. Put the source of every byte in a comment at the top, and the link or
the capture's session id in `notes`.

Add `[[example]]` entries with the bytes taken **from the evidence**, not from what the pack
renders: they are the only test before real hardware. For a sister model of a built-in pack,
its examples carry over, but they prove only that you copied it right. Say so to the user.

```sh
orlum --json pack check <id>.toml     # sends nothing; exit 2 lists each problem
```

Before trying it, show the user the pack, what it will send, and where the bytes come from.
Trying it is their decision and their step. With the vendor's app closed and the device plugged
in, in an administrator terminal (on macOS a normal one):

```sh
orlum pack try <id>.toml
```

The pack now runs in memory for ten minutes and then goes away by itself. A warning
`undeclared_report` means that the device does not list a report with that id and length: the
first thing to look at when nothing lights up. Correct it from the evidence, not by trying
lengths. Orlum refuses the pack when a verified driver already drives the device.

While it runs:

- `orlum --json devices`: the device is listed with status `ok`.
- One plain color, then a second one. Ask the user what they see after each.

Then the user decides, in the Windows app (Devices > Add a device has Keep and Remove for it) or
again in the terminal:

```sh
orlum pack keep <id>       # it looks right: store it, and load it at every start
orlum pack remove <id>     # it does not: end the trial now (also deletes a kept pack)
```

If anything looks wrong (frozen, wrong lights, keys not typing), run `pack remove` or wait for
the ten minutes, then unplug the device and plug it in again.

## 5. Pass it on

A result helps the next person with the same device. Offer it, and let the user decide. Write
down the exact model, `vid:pid`, the driver or pack id, what worked and what did not.

- A driver that works moves from experimental to verified on such a report.
- A pack that works can become a built-in one. `orlum pack share <id>` writes the text with the
  file and its source; it sends nothing.
- `orlum support report` drafts the issue. It sends nothing unless the user tells it to.
