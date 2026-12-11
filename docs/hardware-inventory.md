# Owner Hardware Inventory

Snapshot of the owner's development machine captured with the `hid-inventory` example on **2026-12-12**.

## How to regenerate

```pwsh
cargo run -p lightsmith-drivers --example hid-inventory
```

## HID enumeration (2026-12-12)

| id | device | interfaces (iface:usage page/usage) | serial | 0x59 |
| --- | --- | --- | --- | --- |
| `hid:03f0:098d:<redacted>` | HP, Inc / HyperX Cloud Alpha Wireless | 3:000c/0001, 3:ff43/0202 | yes | no |
| `hid:093a:522c:<redacted>` | Pixart / SC900PRO (mouse) | 0:0001/0006, 1:0001/0002, 2:0001/0006, 2:0001/0080, 2:000c/0001, 2:ff00/0001, 2:ff01/0001, 3:ff05/0001 | yes (hashed) | no |
| `hid:0db0:0076:<redacted>` | MSI / MYSTIC LIGHT (motherboard RGB) | 0:ff00/0001 | yes | no |
| `hid:0db0:cd0e:<redacted>` | Generic / USB Audio | 7:ffc0/0001 | no (port chain hashed) | no |
| `hid:1532:056a:<redacted>` | Razer Seiren V3 Mini | 2:000c/0001 | no (container ID) | no |
| `hid:3554:fa09:<redacted>` | Compx / 2.4G Wireless Receiver | 0:0001/0006, 1:0001/0002, 1:0001/0006, 1:0001/0080, 1:000c/0001, 1:ff02/0002, 1:ff04/0002 | no (container ID) | no |

## Machine environment notes

- **HID LampArray (`0x59`):** None of the connected devices exposes HID usage page `0x59` (Lighting and Illumination / LampArray).
- **Competing RGB software:** `OpenRGB` was running on this machine and is detected by Lightsmith's conflict detection (`diagnostics.conflicts` / `vendor_software_running` warning in `lightsmith devices`).
- **Windows Dynamic Lighting:** Disabled for the current user account during this capture.

## Vendor driver selection (pending)

Selection of 1–3 vendor-specific HID drivers (`mvp-03-hardware` tasks 1.3 and 8.x) is **still pending the owner's decision**.

- The **MSI Mystic Light** motherboard RGB controller (`hid:0db0:0076:<redacted>`, interface `0`, usage page `0xff00`/usage `0x0001`) is the most likely first vendor driver candidate.
- Any candidate derived from OpenRGB (including Rust translations) must come strictly from an upstream file tagged `GPL-2.0-or-later` at a pinned 40-hex commit, or be reimplemented from protocol documentation / USBPcap captures.

| Device | VID:PID | Source & license provenance | Status |
| --- | --- | --- | --- |
| MSI / MYSTIC LIGHT (candidate) | `0db0:0076` | Pending provenance review / capture decision | Pending owner decision |

## Hardware verification status

The following hardware and service checks from `mvp-03-hardware` have **NOT been run** yet:

- **Service-parity enumeration check** (task 3.5): comparing `hid-inventory` run interactively vs. as `LocalSystem` — *not run*.
- **Windows Dynamic Lighting spike** (group 5): registry key verification, write-stickiness test (`FIX_MODE`), service `HKEY_USERS\<SID>` watch, and 30 fps contention test — *not run*.
- **HID LampArray hardware check** (task 7.7): physical `0x59` device test — *not run* (no `0x59` device present on this machine).
- **WLED hardware check** (task 9.11): physical ESP32 WLED streaming, 5-minute hold, power-pull recovery, and clean stop restore — *not run*.
- **Installed-service end-to-end hardware check** (task 10.4): live service run covering stable ids across restarts, HID replug, WLED power cycle, and sign-out/sign-in session changes — *not run*.
