# Owner Hardware Inventory

Snapshot of the owner's development machine captured with the `hid-inventory` example on **2026-12-12**.

## How to regenerate

```pwsh
cargo run -p orlum-drivers --example hid-inventory
```

## HID enumeration (2026-12-12)

| id | device | interfaces (iface:usage page/usage) | serial | 0x59 |
| --- | --- | --- | --- | --- |
| `hid:03f0:098d:<redacted>` | HP, Inc / HyperX Cloud Alpha Wireless | 3:000c/0001, 3:ff43/0202 | yes | no |
| `hid:093a:522c:<redacted>` | Pixart / SC900PRO (mouse) | 0:0001/0006, 1:0001/0002, 2:0001/0006, 2:0001/0080, 2:000c/0001, 2:ff00/0001, 2:ff01/0001, 3:ff05/0001 | yes (hashed) | no |
| `hid:0db0:0076:<redacted>` | MSI / MYSTIC LIGHT (motherboard RGB) | 0:ff00/0001 | yes | no |
| `hid:0db0:cd0e:<redacted>` | Generic / USB Audio | 7:ffc0/0001 | no (port chain hashed) | no |
| `hid:1532:056a:<redacted>` | Razer Seiren V3 Mini | 2:000c/0001 | no (container ID) | no |
| `hid:3554:fa09:<redacted>` | Compx / 2.4G Wireless Receiver: the owner's **Aula F75** keyboard (confirmed by the owner, 2026-12-13) | 0:0001/0006, 1:0001/0002, 1:0001/0006, 1:0001/0080, 1:000c/0001, 1:ff02/0002, 1:ff04/0002 | no (container ID) | no |

## Machine environment notes

- **HID LampArray (`0x59`):** None of the connected devices exposes HID usage page `0x59` (Lighting and Illumination / LampArray).
- **Competing RGB software:** `OpenRGB` was running on this machine and is detected by Orlum's conflict detection (`diagnostics.conflicts` / `vendor_software_running` warning in `orlum devices`).
- **Windows Dynamic Lighting:** Disabled for the current user account during this capture.

## Vendor driver selection

The first vendor HID driver is **MSI Mystic Light** (`msi_mysticlight`, openspec change `add-msi-mysticlight-driver`). Further vendor drivers are still pending the owner's decision.

| Device | VID:PID | Source & license provenance | Status |
| --- | --- | --- | --- |
| MSI / MYSTIC LIGHT (MAG X870E TOMAHAWK WIFI) | `0db0:0076` | Ported from OpenRGB `Controllers/MSIMotherboardController/` @ `efb0857028a05ed28ad186a5c0ca322935bc89e9`, all ported files `GPL-2.0-or-later` (see below) | Driver implemented (761 variant); read-only probe done; **live smoke test passed** 2026-12-12 (see below) |

## MSI Mystic Light provenance (add-msi-mysticlight-driver task 1.1)

Upstream: OpenRGB, pinned commit `efb0857028a05ed28ad186a5c0ca322935bc89e9`. Each file below was checked for its SPDX tag before porting; all carry `SPDX-License-Identifier: GPL-2.0-or-later`.

| Upstream file | SPDX tag | Ported into |
| --- | --- | --- |
| `Controllers/MSIMotherboardController/MSIMotherboardControllerDetect.cpp` | `GPL-2.0-or-later` | `crates/orlum-drivers/src/hid/msi_mysticlight/mod.rs` (VID/PID, collections, variant probe idea) |
| `Controllers/MSIMotherboardController/MSIMotherboardCommon.h` | `GPL-2.0-or-later` | `.../msi_mysticlight/protocol.rs` (per-LED report layout, zone ids) |
| `Controllers/MSIMotherboardController/MSIMotherboard761Controller/MSIMotherboard761Controller.cpp` | `GPL-2.0-or-later` | `.../msi_mysticlight/protocol.rs`, `boards.rs`, `device.rs` (setup rows, direct template, board table, update flow) |
| `Controllers/MSIMotherboardController/MSIMotherboard761Controller/RGBController_MSIMotherboard761.cpp` | `GPL-2.0-or-later` | `.../msi_mysticlight/device.rs` (zone names, sizes, Direct mode) |
| `MSIMotherboard{112,162,185}Controller/*` | `GPL-2.0-or-later` | not ported (only recognised by report id `0x52` and published as `unsupported`) |

**Variant and board config on this machine:** the 761 variant. Board `MAG X870E TOMAHAWK WIFI (MS-7E59)` (registry `BaseBoardProduct`), upstream key `MSI MAG X870E TOMAHAWK WIFI (MS-7E59)` → `zone_set1` (JAF, JARGB 1, JARGB 2, JARGB 3; no onboard LEDs, no JRGB, no JPIPE).

## MSI Mystic Light read-only probe (task 1.2, 2026-12-12)

```pwsh
cargo run -p orlum-drivers --example mystic-probe
```

Run on the owner's machine with OpenRGB and the Orlum service running (HID opens are shared). The probe sends **no** feature or output report; it only reads the report descriptor and GET_FEATURE reports.

- Device: `MSI` / `MYSTIC LIGHT`, one collection `0:ff00/0001` (serial redacted).
- Report descriptor feature reports (total bytes incl. id): `0x50` 290, `0x51` 727, `0x90`–`0x93` 302, `0xb0`–`0xb3` 761, `0xf0` 64. Input/output `0x01` and `0xfa`, 64 bytes. **No report `0x52`**, so the legacy 112/162/185 variants do not apply.
- `GET 0x52` (upstream's length probe): fails with Win32 error 87 → upstream would fall through to the 761 path.
- `GET 0x50`: 290 bytes. Parse → serialize is byte-identical.
- `GET 0x51` answers with the 290-byte `0x50` report, so the per-LED report cannot be read back.
- Note: the 761-byte `0x51` "probe" upstream's detector sends does not match the descriptor (`0x51` is 727 bytes); Orlum never sends it.

Decoded `0x50` setup report (state left by OpenRGB, which was running):

| Row | Header | Bytes 1–15 | LED count (byte 16) |
| --- | --- | --- | --- |
| 0 | JARGB 1 | `09 ff 00 00 00 ff 00 00 00 ff ff ff ff 03 15` | 0 |
| 1 | JARGB 2 | same | 0 |
| 2 | JARGB 3 | same | 0 |
| 3 | JAF | same | 0 |
| 4–16 | JPIPE 1–5, JRGB 1–2, Onboard 1–6 | all `00` | 0 |
| 17 | "Select all" | `09 ff 00 00 00 ff 00 00 00 ff ff ff ff 03 95` | 0 |
| trailing byte 289 | presumed save flag | `00` | |

Driver open (read-only path, same run): `MSI Mystic Light (MAG X870E TOMAHAWK WIFI (MS-7E59))`, kind `motherboard`, vendor `MSI`; zones `JAF`, `JARGB 1`, `JARGB 2`, `JARGB 3`, each linear, 0 LEDs (from the report), resizable `0..=240`; modes `["Direct"]`; caps `direct`, `per_led`, `resizable_zones`; no hardware modes, no save to flash; min frame interval 50 ms.

## MSI Mystic Light live smoke test (task 3.x, 2026-12-12)

Run with the owner watching, OpenRGB ended and the `Orlum` service stopped, using `orlum --standalone` (debug build) with `[hid.msi_mysticlight]` set to 60 LEDs on each of JAF and JARGB 1-3.

| Step | Command | Result |
| --- | --- | --- |
| Open | `devices` | `ok`, 240 LEDs, 4 zones; nothing written |
| All red | `color <id> red` | `applied`; setup report `0x50` sent once (LED counts 0 -> 60) and read back with the new counts, save byte `00`; owner confirmed everything on the board's ARGB headers turned red |
| Zone walk | `color zone:<id>/<zone> <colour>` for JAF, JARGB 1, JARGB 2, JARGB 3 | all `applied`; only the CPU cooler is connected, and it lit on the **JARGB 3** step (magenta) and was dark on the others, so zone addressing is correct |
| Mode | `mode <id> Direct` | `applied` (the 761 variant has no hardware modes) |
| Off | `off <id>` | `applied`; cooler dark |
| Leave | `color <id> white` | `applied`; owner chose solid white as the end state |

Notes: the lighting OpenRGB showed before the test cannot be read back, so it was not restored; LED counts were left at 60 (volatile, nothing saved to flash). Not checked: behaviour across a power cycle, 240-LED frames, sustained effect frame rates, and the service (LocalSystem) path, because the installed service is still the previous build.
## Device `model` field (add-device-catalog-assets task 2.2)

`msi_mysticlight` now publishes the registry `BaseBoardProduct` value, trimmed, as the
device record's `model`. On this machine it is expected to be
`MAG X870E TOMAHAWK WIFI (MS-7E59)`; the catalog entry
`assets/devices/msi/mag-x870e-tomahawk-wifi` matches that string case-insensitively.
**Confirmed 2026-12-15** with the installed service (build `5d144b5`):
`orlum --json info kind:motherboard` reports `"model":"MAG X870E TOMAHAWK WIFI (MS-7E59)"`,
which matches the catalog entry.

The graphics card is `os:10de:2c05` (NVIDIA GeForce RTX 5070 Ti, from the Windows display
adapter list). Its PCI subsystem vendor identifies the board partner, but the NVML device
does not report a `model` yet, so the catalog entry is named for the GPU model.

## Hardware verification status

The following hardware and service checks from `mvp-03-hardware` have **NOT been run** yet:

- **Service-parity enumeration check** (task 3.5): comparing `hid-inventory` run interactively vs. as `LocalSystem` — *not run*.
- **Windows Dynamic Lighting spike** (group 5): registry key verification, write-stickiness test (`FIX_MODE`), service `HKEY_USERS\<SID>` watch, and 30 fps contention test — *not run*.
- **HID LampArray hardware check** (task 7.7): physical `0x59` device test — *not run* (no `0x59` device present on this machine).
- **WLED hardware check** (task 9.11): physical ESP32 WLED streaming, 5-minute hold, power-pull recovery, and clean stop restore — *not run*.
- **Installed-service end-to-end hardware check** (task 10.4): live service run covering stable ids across restarts, HID replug, WLED power cycle, and sign-out/sign-in session changes — *not run*.

## Broad device support: what applies to the owner's devices (2026-12-13)

From the change `add-broad-device-support`. Nothing below has been run on this machine: no
device was opened or written to while building it. Every driver named here is
`experimental`, so it does nothing until it is listed under `[drivers] enable` in
`config.toml` (see `docs/supported-devices.md`).

| Device | What was found | Driver | What it gives |
| --- | --- | --- | --- |
| HyperX Cloud Alpha Wireless `03f0:098d` | No lights. Battery, charging and link state are simple reads on `ff43:0202` (HeadsetControl, GPL-3.0). | pack `hyperx_cloud_alpha_wireless` | `battery.level`, `battery.charging`, `connection.link` |
| Aula SC900 Pro `093a:522c` | **No RGB lighting command exists** (only a DPI indicator LED and the dongle LED mode). Battery arrives as an unsolicited input report; polling rate is a feature-report query on `ff05:0001`. Verified on an SC900 Pro by the AulaToolkit project. | pack `aula_sc900` | `battery.level`, `battery.charging`, `pointer.polling_rate_hz` |
| Compx receiver `3554:fa09` (keyboard) | The owner's keyboard is an **Aula F75**. Its receiver declares the 20-byte report 0x13 on `ff02:0002` and answers the `13 4a 01` battery read (100 % on 2026-12-13); the 17-byte `08 04` frame of other F75 receivers does not fit it. Lighting runs over a per-model protocol and is not implemented. | pack `compx_keyboard_battery` | `battery.level`, `battery.charging` (while the keyboard is awake) |
| Razer Seiren V3 Mini `1532:056a` | **No addressable lighting** (mute LED only). No open project drives it. | none | nothing to add |
| NVIDIA RTX 5070 Ti `10de:2c05` | Board partner is **Gigabyte** (PCI subsystem `1458:4183`, from the Windows display adapter list). Gigabyte cards drive their LEDs through an on-board I2C controller (address `0x75` on recent cards), reached with `NvAPI_I2CWriteEx`. Subsystem `4183` is in no published detection table. Not implemented; see `docs/protocols/gigabyte.md` and `gpu-lighting.md`. | `nvapi_illum` (will most likely find no zones) | partner name as `model`; lighting only if the card exposes NVIDIA illumination zones |
| MSI Mystic Light `0db0:0076` | Unchanged; already verified. | `msi_mysticlight` | as before |

### Owner verification steps (safe order)

1. **Read-only, no driver change.** `orlum support enumerate` and `orlum devices`
   after upgrading: the headset, mouse and keyboard receiver should now be listed as
   `unsupported` with a hint naming their pack. Nothing is sent to them.
2. **Headset battery.** Add `enable = ["hyperx_cloud_alpha_wireless"]` under `[drivers]`,
   restart, then `orlum prop get <headset id>`. Expect a battery percentage. This sends
   three 31-byte query reports (`21 bb 03`, `21 bb 0b`, `21 bb 0c`) and nothing else.
3. **Mouse.** Enable `aula_sc900`, then `orlum prop get <mouse id>`. The battery value
   appears only when the mouse has sent a report during the read (move it while reading). The
   polling-rate read sends one 9-byte feature report `09 8d`.
4. **Keyboard battery.** Enable `compx_keyboard_battery`, then `orlum prop get <receiver
   id>`. One 20-byte report `13 4a 01 … 5e` is sent (confirmed on the owner's F75: 100 %).
   The query may wake an idle keyboard; a sleeping one does not answer.
5. **GPU, read-only.** `cargo run -p orlum-drivers --example nvapi-probe` prints what
   NVAPI reports (GPU name, PCI ids, illumination zones). It makes no set call.
6. **OpenRGB bridge (optional).** With OpenRGB running and its SDK server started: set
   `[openrgb] enabled = true` and `[drivers] enable = ["openrgb"]`. OpenRGB's devices appear
   as `openrgb:` devices; the motherboard controller is skipped because Orlum drives it
   itself.

Report what happened for each step; a driver confirmed here is promoted to `verified`.

## Device support round 2: what applies to the owner's devices (2026-12-13)

From the change `add-smbus-gpu-hue-devices`. None of it has been run against the owner's
hardware: no SMBus, I2C or HID device was opened while building it. Every driver named here
is `experimental` and off until `config.toml` allows it.

| Device | What was built | Driver | Needs |
| --- | --- | --- | --- |
| Aula F75 on the Compx receiver `3554:fa09` | Battery (already checked on this keyboard) and per-key live lighting over the 20-byte report `0x13` on `ff02:0002`. Frames are held in the keyboard's RAM only and repeated every 500 ms; nothing is stored. | pack `compx_keyboard_battery`, driver `by_relay_keyboard` | keyboard awake on 2.4 GHz |
| Gigabyte RTX 5070 Ti (`1458:4183`) | RGB Fusion 2 lighting at I2C address `0x75` through `nvapi64.dll`. The subsystem id is in no published table, so the card gets the generic all-zones layout. | `gigabyte_gpu` | NVIDIA driver; `[sensors] nvapi` (default on) |
| Memory modules and motherboard SMBus lighting | SMBus through PawnIO with ENE / Aura, T-Force Xtreem, Kingston FURY and Corsair Vengeance drivers. This board is AMD with DDR5: on a DDR5 machine only Kingston FURY DDR5 and the Aura address `0x40` are probed. | `ene_smbus`, `kingston_fury_dram`, `tforce_xtreem_dram`, `corsair_vengeance_dram` | PawnIO installed by the owner, the two module files, Administrator or the service |
| AMD integrated GPU (`1002:13c0`) | Listed through ADLX with its name. It has no lighting. | `adlx` | AMD driver |
| Philips Hue bridge | Discovery, link-button pairing, lights over the local REST API and entertainment areas over the Entertainment API. | `hue` | a bridge on the local network |

### Owner verification steps, round 2 (safe order)

Run one step at a time, with vendor lighting software closed. Each step says what it sends.

1. **Keyboard battery (already confirmed).** `[drivers] enable = ["compx_keyboard_battery"]`,
   then `orlum prop get <receiver id>`. Sends the 20-byte output report
   `13 4a 01 00 … 5e`; expect `battery.level`.
2. **Keyboard model, read-only.** Replace the entry with `"by_relay_keyboard"` and restart.
   Opening sends one model query `13 05 01 00 … 19`. `orlum info <receiver id>` should
   show name "Aula F75", model `0xcd` and an 80-key zone. If the model differs, stop and
   report the byte: no lighting frame is sent to an unknown model.
3. **Keyboard lighting.** `orlum color <receiver id> red`. Sends the live frame
   `13 88 01 00 23 ff 00 00 … be` every 500 ms. Expect the whole board red; the keyboard's own
   effect returns shortly after the frames stop (disable the driver or stop Orlum).
   Then try per-key colours with an effect (`orlum effect apply rainbow-wave
   <receiver id>`). Nothing is written to the keyboard's memory.
4. **Gigabyte card, one read.** `cargo run -p orlum-drivers --example gigabyte-gpu-probe`.
   Sends exactly one 4-byte I2C read at `0x75` on GPU port 1 and no write. Expect the card
   listed with subsystem `1458:4183` and either four bytes or "no answer".
5. **Gigabyte card, handshake.** The same with `-- --handshake`. Sends one 64-byte write
   `10 01 00 …` and reads 4 bytes; it changes no lighting. Expect `01 01 01 xx`. If the reply
   differs, stop and report it.
6. **Gigabyte lighting.** `[drivers] enable = ["gigabyte_gpu"]`, restart, then
   `orlum color kind:gpu red`. Sends 64-byte colour packets to register `0x16`; the save
   command is never sent. If only some zones light, set the layout:
   `[gigabyte_gpu.layout] "1458:4183" = "gaming"` (see `docs/protocols/gigabyte.md`).
7. **SMBus, stage 1 (needs PawnIO).** Install PawnIO yourself from pawnio.eu and put
   `SmbusPIIX4.bin` and `SmbusI801.bin` from PawnIO.Modules release 0.2.12 into
   `<data root>\pawnio\`. Close every other lighting and monitoring tool. From an elevated
   prompt: `cargo run -p orlum-drivers --example smbus-probe -- --spd-only`. It reads
   SPD bytes 0 to 2 at `0x50`-`0x57` and nothing else. Expect "DDR5" for the machine and
   "no SMBus writes were sent". Without PawnIO it prints the `pawnio_missing` hint and exits.
8. **SMBus, stage 2.** The same without `--spd-only`. On this DDR5 machine it additionally
   reads the Kingston FURY registers at `0x60`+slot and the Aura address `0x40`. Reads only.
   Send the output before enabling any SMBus driver.
9. **SMBus lighting.** Only if stage 2 found a controller: `[smbus] enabled = true` and the
   one matching driver by name under `[drivers] enable` (`experimental = true` does not
   switch SMBus drivers on).
10. **AMD, read-only.** `cargo run -p orlum-drivers --example adlx-probe`. ADLX queries
    only; expect the integrated GPU listed and "Sent on I2C: nothing".
11. **Hue.** `[hue] enabled = true`, `[drivers] enable = ["hue"]`, restart. `orlum hue
    discover` sends an mDNS query on the local network and reads `/api/config` from each
    bridge that answers; no cloud service is contacted.
    `orlum hue pair` asks you to press the bridge's link button and stores the key under
    `<data root>\hue\` (readable by SYSTEM and Administrators only; never logged).
    `orlum devices` then lists the lights and entertainment areas.

### Verified results (2026-12-13)

- `by_relay_keyboard` on the Aula F75 (`3554:fa09`): the keyboard answered the model query (`0xcd`, F75), battery read 100 %, and `orlum color kind:keyboard red` turned the whole board red. Promoted to **verified** (on by default). A keyboard asleep at start-up comes online about a minute after a key press.
- `aula_sc900` (SC900 Pro): battery and 1000 Hz polling rate read correctly; still marked experimental.
- `hyperx_cloud_alpha_wireless`: after unplugging and replugging the dongle it read battery 88 %, not charging, link connected. Before the replug the dongle answered no query at all, even with the headset on: the dongle can get stuck, and a replug fixes it. Promoted to **verified**.
- `gigabyte_gpu` probe: NVAPI rejects both the read and the handshake at `0x75` with status -1. The owner's card is a Gigabyte RTX 5070 Ti **WINDFORCE SFF OC**, which has no RGB lighting, so there is no lighting controller to answer. Debugging stopped; the driver stays experimental until someone tests it on a Gigabyte card with RGB (AORUS / GAMING / EAGLE).

## Service (LocalSystem) property readings (add-device-capabilities task 7.2, 2026-12-15)

Run from a non-elevated prompt against the installed `Orlum` service (build `5d144b5`, mode
`service`), with all six devices `ok`:

| Device | Property readings |
| --- | --- |
| `os:0000:0000:host` (This PC) | `load.cpu` 56.9 %, `load.memory` 51 % |
| `os:10de:2c05:gpu0` (RTX 5070 Ti, NVML) | `temp.gpu` 46 °C, `load.gpu` 48 %, `load.gpu_memory` 26.1 %, fans 1–3 at 30 % duty, 999–1000 rpm |

NVML and the host readings work as LocalSystem, the same as in the user context.
