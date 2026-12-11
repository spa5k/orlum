# Proposal

## Why

The owner's machine has exactly one RGB controller Lightsmith could drive today: the MSI Mystic Light motherboard controller (`hid:0db0:0076`, usage page `0xFF00`, see `docs/hardware-inventory.md`). The installed service currently finds 0 devices. This change adds the first vendor-specific HID driver (mvp-03 task group 8, "Driver A"), so Lightsmith controls real hardware.

## What Changes

- **New driver `msi_mysticlight`** in `lightsmith-drivers` (`src/hid/msi_mysticlight/`), ported from OpenRGB `Controllers/MSIMotherboardController/` at pinned commit `efb0857028a05ed28ad186a5c0ca322935bc89e9`. Every file in that directory is tagged `GPL-2.0-or-later` there, so porting is allowed; ported files carry the attribution header required by `AGENTS.md`.
- **Detector** for VID `0x0DB0` / PID `0x0076` on the vendor interface (usage page `0xFF00`, usage `0x01`, or the legacy `0x0001`/`0x00` collection), registered in `HID_DETECTORS` ahead of LampArray. The protocol variant (112/162/185/761-byte feature report) is chosen by probing the feature report length, as upstream does.
- **Device model:** kind `motherboard`; zones for the board's onboard LEDs, JRGB headers and JARGB headers (ARGB headers resizable where the protocol carries an LED count); a Direct mode (per-LED where the protocol supports it, per-zone otherwise) and the controller's hardware modes with speed/brightness/colour params.
- **Safety rules for a real motherboard:**
  - Read the current feature report first; modify only colour/mode fields and write everything else back byte-for-byte.
  - Never set the save-to-flash flag. `save_to_flash` returns `unsupported`.
  - Validate report ids and lengths before every write.
  - On any read, length or parse mismatch at open, publish the device as `unsupported` with a hint and never write to it.
- **Read-only probe example** `mystic-probe` that dumps the feature report without writing, used to confirm the variant on the owner's board.
- **Docs:** provenance table and live-test results in `docs/hardware-inventory.md`; an entry in `docs/supported-devices.md`.

### Out of scope

- Saving to flash, firmware updates, and any write to fields other than colour/mode/LED-count.
- MSI SMBus (DRAM/GPU) controllers, MSI keyboards/monitors/GPUs, and other MSI board PIDs than `0x0076` (other PIDs may be added to the table later).
- USB captures and golden-file tests (owner decision: tests deferred).
- Any change to IPC methods, wire shapes or the `Device`/`Detector` traits.

## Capabilities

### New Capabilities
- `msi-mysticlight-driver`: detection, device model, write safety rules and release behaviour of the MSI Mystic Light motherboard HID driver.

### Modified Capabilities
<!-- None. hid-devices (mvp-03) is consumed, not modified. -->

## Impact

- **`lightsmith-drivers`:** new module `hid/msi_mysticlight/`, one line in `HID_DETECTORS`, new example `mystic-probe`. No new dependencies.
- **Docs:** `docs/hardware-inventory.md`, `docs/supported-devices.md`.
- **Users:** the owner's motherboard RGB shows up in `lightsmith devices` and can be driven. OpenRGB or MSI Center must not be running at the same time (already reported by conflict detection).
