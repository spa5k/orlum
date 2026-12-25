# Tasks

## 1. CI and research

- [x] 1.1 Give the `sensors-probe` and `nvapi-probe` examples `required-features = ["os-sensors"]`. Verify with `cargo test -p orlum-drivers --no-default-features --features virtual`.
- [ ] 1.2 Research notes for brands without one (Alienware, Lenovo Legion, HP Omen, ITE 829x, Sony controllers, LIFX, WiZ, Yeelight, TP-Link Kasa, Twinkly, EK, Aqua Computer) and the SDK note; add them to the index in `docs/protocols/README.md`. Verify that each has the sections the README requires.

## 2. Packs

- [x] 2.1 Corsair legacy peripherals and Hydro Platinum coolers. Verify with `orlum dev pack check`. Outcome: only the ST100 fits a pack; the keyboards, mice and coolers are the code drivers of tasks 3.5 and 3.6.
- [x] 2.2 Lian Li UNI FAN hubs and GA II Trinity; Thermaltake, Deepcool and Cooler Master ARGB controllers. Verify with `orlum dev pack check`.
- [x] 2.3 Gigabyte RGB Fusion 2 USB, ASRock Polychrome USB, ASUS Aura USB keyboards and AIO coolers. Verify with `orlum dev pack check`.
- [x] 2.4 Wooting, Glorious, Ducky and Cooler Master keyboards and mice. Verify with `orlum dev pack check`. Outcome: `wooting_rgb_frame` (per-key Direct, V2 and V3 boards), `wooting_rgb` (command channel), `ducky_one_series` (paint path, per-key Direct), `ducky_one2_rgb` and five Cooler Master packs. Left out: Wooting V1 (`03eb`) and V2 ARM per-key frames (CRC-16 planar frames, small split packets), every Glorious device (modes saved by the device, configuration read-modify-write), Ducky hardware effects (edit the active profile) and the One 3 (no public protocol), Cooler Master CK/SK/MK V2 and V3 keyboards (need engine support).
- [x] 2.5 SteelSeries Apex, Roccat, HyperX Alloy and QuadCast. Verify with `orlum dev pack check`. Outcome: seven Roccat packs (Burst Core / Pro / Kone Pro, Kone Pro Air, Kone XTD, Horde Aimo, Kone Aimo, Kone XP, Burst Pro Air). Left out: Roccat Sense Aimo (direct report needs the stored mode set by a profile write), Kova (profile write only), Vulcan (two HID interfaces); Roccat Elo headsets, SteelSeries Apex beyond the existing Apex 3 / Apex 3 TKL packs, HyperX Alloy keyboards and QuadCast microphones were not attempted in round 3.
- [x] 2.6 Laptop keyboards (Alienware, Legion, ITE 829x) and Sony controller light bars over USB. Verify with `orlum dev pack check`. Outcome: Legion 4-zone keyboards, two Alienware monitors and the Omen 30L landed; the Sony, ITE 8291/829x, Clevo light bar, Legion Go, Legion per-key, AW410K/AW510K and Fifine packs were written but held back (see `docs/PLAN.md` §18i).
- [x] 2.7 Pack format additions the packs above needed (design D2), each with a validator rule, a unit test and a section in `docs/protocol-packs.md`. Verify with `cargo test -p orlum-drivers pack`. Outcome: `max_sum`, RGB565 tokens, per-LED entries, zone `wire` tables, `first_chunk`/`first_packet` and `color_bytes` windows. Not added: CRC-16 checksums, scattered planar memory maps and gamma tables (Wooting V1), and packets split mid-colour across fixed-size writes (Wooting ARM small packets).
- [x] 2.8 Interface filter on a declared report (`output_report`, `feature_report`; design D2), and with it the packs held back in 2.6 whose only open question was the interface or the report length. Verify with `orlum dev pack check` and `cargo test -p orlum-drivers pack`. Outcome: `sony_dualsense` (light bar, battery), `sony_dualshock4`, `ite_829x`, `ite_8291`, `ite_lightbar`, `clevo_lightbar` and `alienware_aw410k_aw510k` (no hardware modes). Still held back: Legion Go, Legion per-key, Fifine, BM88 Pro and the ITE 8297 light bar (see `docs/PLAN.md` §18i).

## 3. Code drivers

- [x] 3.1 `corsair_bragi`: device table, open (software mode, endpoints), frame, close. Verify with golden tests on `RecordingTransport`.
- [x] 3.2 `corsair_commander_core`: device table, port LED detection, frame, close. Verify with golden tests on `RecordingTransport`.
- [x] 3.3 `corsair_icue_link`: child enumeration, endpoint sessions, chunked colour writes, close. Verify with golden tests on `RecordingTransport`.
- [x] 3.4 `msi_mysticlight_legacy` for the 162, 185 and 112 byte variants, leaving the 761 path unchanged. Verify with golden tests and that the existing `msi_mysticlight` tests pass unmodified.
- [x] 3.5 `corsair_legacy`: legacy peripheral keyboards and mice plus the K55 RGB PRO XT; firmware info, software mode, colour planes, mouse tuples, hardware mode on close. Verify with golden tests on `RecordingTransport`.
- [x] 3.6 `corsair_hydro_platinum`: lighting only, rolling sequence number and CRC-8, set-up tables on open, hardware tables on close, no cooling command. Verify with golden tests on `RecordingTransport`.

## 4. Network lights

- [x] 4.1 `lifx`. Verify with golden datagrams and a loopback UDP fake.
- [x] 4.2 `wiz`. Verify with golden JSON and a loopback UDP fake.
- [x] 4.3 `yeelight`. Verify with golden JSON lines and a loopback TCP fake.
- [x] 4.4 `kasa`. Verify the cipher and golden JSON, and a loopback TCP fake.
- [x] 4.5 `twinkly`. Verify golden frames and a fake HTTP and UDP server.

## 5. Docs and merge

- [x] 5.1 Regenerate `docs/supported-devices-packs.md`; update `docs/supported-devices.md`, `README.md` and `docs/PLAN.md` §18i (decisions, what is deferred and why).
- [x] 5.2 Run the full CI list from `AGENTS.md` and the Linux portable builds. Verify all pass before each merge to main.

## 6. Owner verification (needs the owner)

- [ ] 6.1 Owner enables one experimental driver at a time for a device they own and reports the result.
