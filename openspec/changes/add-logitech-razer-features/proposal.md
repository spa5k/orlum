# Proposal

## Why

The owner asked (2026-12-25), before the first alpha release, to go through the Logitech and Razer
software, list the devices and what they can do beyond lighting (such as the extras of a
Superlight), and support both in Orlum. Until now a Logitech device had a colour and a read-only
speed, a Razer mouse only lights, and mice without lights were not supported at all.

## What Changes

- **Logitech HID++:** speed, lift-off distance, polling rate up to 8000 Hz, scroll wheel, thumb
  wheel, click feel, sidetone, equalizer, sleep, brightness, backlight, Fn and lock keys. The
  driver takes the lights from the firmware before the first frame and gives them back.
- **Razer mice:** speed, polling rate, sleep, low battery warning and scroll wheel; a new pack for
  77 mice without per-LED lighting.
- **Razer keyboards:** 34 more keyboards and Blade laptops; polling rate and key response.
- **Protocol packs can write properties,** and say where the value is kept.
- **Property groups** `keys` and `lighting`, and well-known ids for the new settings.
- **Windows app:** the new settings are in the section they belong to.

Capabilities modified: `device-properties`, `generic-hid-drivers`, `protocol-packs`.

### Out of scope

- Writing the onboard profiles of any device, button remapping, macros, firmware.
- Running or decompiling the vendor programs.
- Showing the equalizer in the Windows app, which hides it by design (`redesign-windows-ui`).
