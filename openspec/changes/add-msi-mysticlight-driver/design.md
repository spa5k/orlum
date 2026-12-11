# Design

## Context

mvp-03 left vendor HID drivers as a placeholder (task group 8) until the owner's hardware was known. `docs/hardware-inventory.md` now shows one candidate: MSI Mystic Light at `0db0:0076`, interface 0, usage page `0xFF00` usage `0x01`. The driver plugs into the existing `Detector`/`Device` traits (`crates/lightsmith-drivers/src/lib.rs`) and `HidTransport` (`src/hid/transport.rs`); `src/hid/lamparray.rs` is the model for structure. Porting rule: `AGENTS.md` and docs/PLAN.md §18c.

## Goals / Non-Goals

**Goals:** drive the owner's board (static per zone, Direct, hardware modes, off) without persisting anything; fail closed on anything unexpected.

**Non-Goals:** flash saves, other MSI products, golden tests (deferred), trait or IPC changes.

## Decisions

### D1. Port from OpenRGB rather than reimplement
Upstream `Controllers/MSIMotherboardController/` at commit `efb0857028a05ed28ad186a5c0ca322935bc89e9`: `MSIMotherboardCommon.h`, `MSIMotherboardControllerDetect.cpp` and all four `MSIMotherboard{112,162,185,761}Controller` directories carry `SPDX-License-Identifier: GPL-2.0-or-later` (checked file by file). Ported Rust files keep the GPL-3.0-or-later line 1, then `// Ported from OpenRGB: <path> @ <commit> (upstream GPL-2.0-or-later)` and the upstream copyright lines.
*Alternative:* reimplement from USB captures. Rejected: slower, and the licence allows the port.

### D2. Variant by probe; implement only what the owner's board uses
Upstream registers PID `0x0076` twice (`0x0001/0x00` "Common", `0xFF00/0x01` "X870") and picks 185/162/112 from the length of feature report `0x52`, falling back to the 761-byte report. The driver does the same probe but only needs to fully implement the variant the owner's board answers with (expected: 761, since the board exposes `0xFF00/0x01`). Other variants are detected and published as `unsupported` with a hint ("protocol variant N not implemented yet") instead of being guessed at. The read-only `mystic-probe` example confirms the variant before any write code runs.
*Alternative:* port all four variants now. Rejected: untestable without hardware, and each is a write path to a motherboard.

### D3. Board config
Upstream keys zone layouts on the DMI board name. The service runs as LocalSystem and can read the board name from the registry (`HKLM\HARDWARE\DESCRIPTION\System\BIOS\BaseBoardProduct`); no WMI. An unknown board gets status `unsupported` with a hint naming the board string, unless the protocol itself reports the zone layout.

### D4. Read-modify-write shadow report
The driver keeps the last report read from the controller as a shadow buffer. Each operation edits only lighting fields in a copy, validates id and length, sends it, and adopts the copy as the new shadow on success. The save flag byte is forced to "do not save" on every write. This gives the "byte-for-byte" guarantee by construction.

### D5. Mapping onto the Lightsmith model
- Single-colour areas (onboard, JRGB) are 1-LED zones; ARGB headers are linear zones with their LED count, resizable if the report carries a count.
- `write_frame` (Direct / static colours): per-LED data where the variant has a direct per-LED report; otherwise each zone is set to its hardware static mode with the frame's first colour for that zone, and `caps.per_led` is false.
- `set_mode`: applies the hardware mode to all zones; params `speed`, `brightness`, `color`/`color2` as the mode supports.
- `min_frame_interval` is conservative (feature reports are slow); unchanged frames are already skipped by the worker.
- Close does not restore or save anything; the controller keeps the last volatile state until power cycle.

## Risks / Trade-offs

- **Wrong write to a motherboard controller** → probe first, fail closed (D2), shadow report (D4), never save, owner-approved live test only.
- **OpenRGB running concurrently** fights over the same reports → conflict detection already warns; live test requires the owner to quit it.
- **Board not in the upstream table** → `unsupported` with the board string in the hint; add the config in a follow-up.
- **No automated tests** (owner decision) → the live smoke test is the only verification; recorded in `docs/hardware-inventory.md`.
