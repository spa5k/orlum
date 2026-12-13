# OEM keyboard protocol families

Budget keyboard brands ship a small number of chipsets, firmwares and configurator programs
under many names. This note is the index: which protocol families exist, which brands and
USB ids each one covers, and which Lightsmith driver or pack speaks it. The frame layouts
live in the notes each row links to.

Everything here comes from static reading of official vendor downloads (unpacked, never run
or installed), public open-source projects and the passive descriptor listing of the owner's
own receiver. Only the rows marked **hardware** were checked on a real device.

## How the families were found

- Installers of one family are the same program with another skin: the same executable
  name, folder layout and device-table format (`OemDrv.exe` + `Cfg.ini` + `Dev\kb\*\KB.ini`
  with `Appdir=BYCOMBO4`; `DeviceDriver.exe` + `config.xml` + `device\` + `layouts\`; an
  Electron shell around one shared web bundle).
- The device tables in those programs name the USB ids. A receiver id names a receiver, not
  a keyboard: many models share one dongle id and are told apart by a model query.
- Web configurators (WebHID pages) deliver their protocol code as plain JavaScript, which
  gives opcode tables and frame layouts directly.

## Families

| Family | OEM / chip | Transport | Brands | Lightsmith | Notes |
| --- | --- | --- | --- | --- | --- |
| **by-relay** (20-byte report `0x13`) | SinoWealth "BY" firmware behind a Compx 2.4 GHz receiver | `ff02:0002`, output and input report id `0x13`, 20 bytes, sum8 checksum | Aula, MCHOSE, Redragon, LEOBOG, Kreo and other BYCOMBO4 boards on the dongle | driver `by_relay_keyboard` (lighting, experimental); pack `compx_keyboard_battery` (battery, **hardware**: owner's F75) | [`aula.md`](aula.md), [`compx.md`](compx.md) |
| **g5kb** (BYCOMBO4 cable protocol) | SinoWealth SH68F9x, vendor program `OemDrv.exe` (`Appdir=BYCOMBO4`, `Fw=24`) | `258a:010c`, `ff00:0001`, 520-byte feature reports, id 6 | Aula F-series, MCHOSE G75 Pro / GX87 / K87, Redragon K673 Pro class, Machenike | not implemented: the wired id is shared by many boards and every setting write is flash-backed | [`aula.md`](aula.md), [`oem-keyboards-redragon-machenike-compx.md`](oem-keyboards-redragon-machenike-compx.md) |
| **by-fw26** (newer BYCOMBO generation) | SinoWealth, `OemDrv.exe` with `Fw=26` | cable `258a:019d`, dongle `258a:0150` | Weikav WK68 / WK75 (model ids `0038`, `003a`) | not implemented: same data schema as the `Fw=24` boards, frames not established | [`oem-keyboards-epomaker-rk-ajazz-weikav.md`](oem-keyboards-epomaker-rk-ajazz-weikav.md) |
| **rk** | SinoWealth, RK's program with one `Dev\<pid>\KB.ini` per model | VID `258a`, 195 product ids (`002a` to `024a`), three firmware generations | Royal Kludge (model names per id in the group note) | not implemented: the data files hold no frame bytes; a capture is needed | [`oem-keyboards-epomaker-rk-ajazz-weikav.md`](oem-keyboards-epomaker-rk-ajazz-weikav.md), [`oem-chipsets.md`](oem-chipsets.md) section 11 |
| **weikav-strike** | Electron program of the Weikav Sugar65 | `05ac:024f`, feature reports on `ff01:0001` / `ff00:0001` | Weikav Sugar65 | not implemented: Apple's id, profile writes only | same note |
| **k916** | SinoWealth, vendor program `KeyboardDrv` ("K916 RGB") | `258a:0049`, direct stream plus 21 onboard effects | Redragon K629 / K556 Pro / K618, Machenike K500 | not implemented (see the group note for the capture that is still needed) | [`oem-keyboards-redragon-machenike-compx.md`](oem-keyboards-redragon-machenike-compx.md) |
| **byk901** | SinoWealth, older BYK901 engine | `258a:013b` | Machenike K500B-B87 | not implemented | same note |
| **sonix04** (HFD / Huafenda `DeviceDriver.exe`) | Sonix SN32F24x | `0c45:800a`, `0c45:8030`, `05ac:024f` | Aula F75 Max / F108 Pro / S75 Pro / FNB98 / F98X, Aula F87 wired (`1a2c:6a80`, protocol not read), Ajazz AK820 Pro (`0c45:8009`), Machenike KT68, Attack Shark X85 (Sonix revision) | not implemented | [`aula.md`](aula.md), [`oem-chipsets.md`](oem-chipsets.md) |
| **hfd-aa** (Huafenda web stack, Electron "AULA DRIVER" and the AULA HUB web driver) | Huafenda firmware on Sonix and other chips | vendor collection per id, output and input reports id 0, 32 or 64 bytes, `aa` request / `55` reply; 2.4 GHz dongles wrap it in a summed 32-byte frame | Aula F87 Pro (`38a6:2710`-`2713`), F99 Max (`0c45:800a`, dongle `0c45:fefe`), Nova99 (`38a6:2741`), further Aula ids on `38a6` | not implemented: which set commands store to flash is not established | [`oem-keyboards-aula-software.md`](oem-keyboards-aula-software.md) |
| **rongyuan** (YZW web driver) | Rongyuan firmware on Yichip yc300/yc500/yc3121, Rongyuan ry5088, Panchip pan108x | `ffff:0002`, 64-byte feature reports, id 0 | Akko, MonsGeek, Attack Shark, Epomaker and the other brands of the shared driver | driver `rongyuan_keyboard` (hardware modes, experimental) | [`rongyuan.md`](rongyuan.md), [`oem-keyboards-mchose-akko-attackshark.md`](oem-keyboards-mchose-akko-attackshark.md) |
| **mchose-cizhou** | MCHOSE "cizhou" SDK (hall-effect boards) | `ff00:0001`, report id `0x4d`, XOR checksum | MCHOSE Ace / Jet / GT, G87 V2, G98 V2, UT98, K99 | not implemented: one vendor source only, offsets need a capture | [`oem-keyboards-mchose-akko-attackshark.md`](oem-keyboards-mchose-akko-attackshark.md) |
| **compx17** | Compx receiver, 17-byte report `0x08` | `ff02:0002`, 17 bytes | ATK / VXE mice and some keyboards on other Compx receivers | existing Compx packs | [`compx.md`](compx.md) |
| VIA / QMK | open firmware | raw HID `ff60:0061` | Akko 5075B (VIA build), MonsGeek M1W VIA, Attack Shark X75, many others | driver `qmk_via` | [`qmk-via.md`](qmk-via.md) |

## The by-relay family: one dongle id, many keyboards

The receiver `3554:fa09` ("Compx 2.4G Wireless Receiver") is shared by every BYCOMBO4
keyboard. The vendor program tells models apart by a six-byte identity whose last two bytes
are the model id; the receiver returns the low byte in the model query (`13 05`, reply
byte 10). The ids below are read from the `KB.ini` device tables of the official Aula
installers (`Psd=3,0,0,0,<hi>,<lo>`), from the MCHOSE M HUB model map and from sanshoku
(MIT).

| Model | Model id | Cable id | Dongle id | Source |
| --- | --- | --- | --- | --- |
| Aula F75 | `00cd` (cable-only build `00e1`) | `258a:010c` | `3554:fa09` | Aula F75 installer; **hardware** (owner's receiver answers the battery query) |
| Aula F75 KR | `0191` | `258a:010c` | `3554:fa09` | Aula F75 installer |
| Aula F65 | `01aa` | `258a:010c` | `3554:fa09` | Aula F65 installer |
| Aula F65 Pro | `0315` | `258a:010c` | `3554:fa09` | Aula F65 Pro installer |
| Aula F99 | `00a4` (cable-only build `009a`) | `258a:010c` | `3554:fa09` | Aula F99 installers; sanshoku |
| Aula F99 Pro | `0158` | `258a:010c` | `3554:fa09` | Aula F99 Pro installer |
| Aula F108 | `01ba` | `258a:010c` | `3554:fa09` | Aula F108 installer |
| Aula H108 | `037c` | `258a:010c` or `38a6:2718` | `3554:fa09` | Aula H108 installer |
| LEOBOG L65 | low byte `ca` | `258a:010c` | `3554:fa09` | sanshoku |
| Kreo G75 | low byte `15` | `258a:010c` | `3554:fa09` | sanshoku |
| MCHOSE G75 Pro, GX87, K87, K99 V2, X75, G98 | by product string | `258a:010c` (K87: `05ac:024f`) | `3554:fa09` | M HUB model map |
| MCHOSE G75 V2, G87, G87 V2, G98 V2 | by product string | `3837:3016` (G75 V2) | `41e4:2001` | M HUB model map |
| Redragon K673 Pro class | not read | `258a:010c` | `3554:fa09` | Redragon installer device table |
| Weikav K75 | `0061` | `258a:010c` | `3554:fa09` | Weikav WK75 installer |
| Weikav "65" | `01ca` | `258a:010c` | `3554:fa09` | Weikav WK68 installer |

What a driver may rely on:

- The 20-byte frame, its checksum and the battery query are **hardware**-checked on the
  owner's F75 and reported independently for MCHOSE boards.
- Live lighting (`13 88`) is implemented from sanshoku's description and key table for the
  F75 (model byte `cd`) only. The driver asks the model first; every other model of the
  family opens with battery readings and its model byte, and receives no lighting frame
  until its key table is known.
- The flash-backed commands (`13 44`/`13 04` settings, `13 49`/`13 09` palette) and the
  8-byte feature report 6 on `ff04:0002` are never sent.

## The rongyuan family: shared ids, identity by query

`3151:4011` and `3151:4015` alone carry dozens of Akko, MonsGeek and Attack Shark models, and
two command generations reuse opcodes for different settings. The driver therefore sends
only the identify query (`8f`) and the lighting parameter command (`07`), which are the same
in both generations, and nothing else. Coverage by USB id (vendor collection `ffff:0002`
only; boards that expose the protocol on the boot-keyboard collection cannot be opened by an
application on Windows):

| USB id | Models read from the vendor bundle |
| --- | --- |
| `3151:4010` | MonsGeek MG108 (newer wired build), Epomaker TH80 Pro wired (wrapper variant, not covered) |
| `3151:4011`, `3151:4015` | Akko MOD007B HE; MonsGeek M1W, M1W HE, MG108B; Attack Shark K86, X65, X85 Pro (yc3121 build); Epomaker TH80 Pro dongle (wrapper variant, not covered) |
| `3151:4035` | Akko MOD007B HE, MonsGeek M1W HE (8K builds) |
| `3151:5026`, `3151:502f` | MonsGeek FUN60 Pro / Ultra / Max; Attack Shark X65 Pro, X85 Pro (pan1086 build) |
| `3151:502d` | Attack Shark X65 HE, X85 (Rongyuan revision); MonsGeek FUN60 class |
| `3151:5030` | MonsGeek M1 V5 HE, FUN60 class |
| `3151:4018` | Epomaker x Aula F75 (in the shared table below; named in the Epomaker driver's model list) |
| 118 further ids under `3151`, `342d`, `374a`, `3794`, `347a`, `25aa`, `25a7`, `046a`, `2717`, `331a` | Not named per id: read from the device table of Epomaker's official driver, which is the same program. Listed in `SHARED_TABLE_IDS` of the driver |

## Never sent by any driver in this note

Bootloader and firmware-update entries, factory reset, flash erase, calibration of magnetic
switches, key-matrix and macro writes, and any setting command that the vendor program
stores in the keyboard's flash on every change. Bootloader USB identities (`41e4:21xx`,
`3837:20xx`/`30xx`, `19f5:ff0f`/`ff1b`) are not matched by any driver. `05ac:024f` is
Apple's id reused by several OEM boards and is not matched either.

## Read-only checks for an owner

Run these before enabling a lighting driver for a keyboard of one of these families. None
of them writes a setting.

1. `lightsmith support enumerate --vid <vid> --pid <pid> --json` reads descriptors that
   Windows has cached; it sends nothing to the device. Compare the vendor collection with the
   family row above (usage page, report id, report length).
2. by-relay: enable only the battery pack (`[drivers] enable = ["compx_keyboard_battery"]`)
   and run `lightsmith prop get <device-id>`. This sends the 20-byte battery query
   `13 4a 01 00 … 5e` and reads the answer. A sleeping keyboard does not answer.
3. by-relay lighting: enable `by_relay_keyboard`. Opening the device sends the model query
   `13 05` once; `lightsmith info <device-id>` then shows the model byte. A model other
   than the F75 gets battery readings only and no lighting frame.
4. rongyuan: enable `rongyuan_keyboard`. Opening the device sends the identify query `8f`
   once; `lightsmith devices` then shows the model id. Send the id with a device request so
   it can be added to the table.
