# Proposal

## Why

The owner asked (2026-12-13) for the next round of device support: vendor SDK bridges
(`add-sdk-bridges`) and, "if possible as well", native Rust support that works without the vendor
application. Round 1 (`add-broad-device-support`) gave the mechanisms: driver gating, protocol
packs, generic HID drivers and network lights. This round fills the biggest gaps left in the brand
notes with those mechanisms, and adds code drivers only where a protocol negotiates at run time.

## What Changes

- **Protocol packs** for the families the notes rate as fixed-packet protocols: Corsair legacy
  keyboards, mice and Hydro Platinum coolers; Lian Li UNI FAN hubs and GA II Trinity; Gigabyte
  RGB Fusion 2 USB; ASRock Polychrome USB; ASUS Aura USB keyboards and AIO coolers; Wooting,
  Glorious, Ducky, Cooler Master, Roccat, SteelSeries Apex and HyperX Alloy keyboards and mice;
  Thermaltake, Deepcool and Cooler Master ARGB controllers; laptop keyboards (Alienware AW-ELC,
  Lenovo Legion 4-zone, ITE 8291/829x); Sony DualSense and DualShock 4 light bars over USB;
  HyperX QuadCast S. Every VID:PID a primary source lists for a protocol variant is covered from
  the pack's device table.
- **Pack format additions** that these families need, each small and validated (listed in
  design D2 as they are added).
- **Corsair code drivers** for the protocols that negotiate: `corsair_bragi` (Bragi keyboards,
  mice, mousepads and wireless receivers), `corsair_commander_core` (Commander Core, Core XT, ST)
  and `corsair_icue_link` (iCUE LINK System Hub).
- **MSI Mystic Light legacy variants** (162 and 185 byte report `0x52` controllers) in the
  existing `msi_mysticlight` driver, as a separate experimental detector so the verified 761
  path does not change.
- **Network lights:** `lifx`, `wiz`, `yeelight`, `kasa` and `twinkly` on the `net` bus, each with
  its own config section, off by default.
- **Research notes** for brands that had none: Alienware, Lenovo Legion, HP Omen, ITE 829x, Sony
  controllers, LIFX, WiZ, Yeelight, TP-Link Kasa, Twinkly, EK, Aqua Computer, and the SDK note.
- **CI fix:** the `sensors-probe` and `nvapi-probe` examples need the `os-sensors` feature.
- **Docs:** `docs/supported-devices.md`, the generated `docs/supported-devices-packs.md`,
  `docs/PLAN.md` §18i.

Capabilities added: `native-device-families`, `corsair-native`, `network-lights-lan`.

### Out of scope

- Writing to any real device while developing this change. Everything new is `experimental`.
- GPU board-partner lighting over I2C, DRAM and motherboard SMBus: they need the I2C and SMBus
  layers of `add-smbus-gpu-hue-devices` (round 2, in progress on another branch). Recorded in
  `docs/PLAN.md` §18i as the next step once that change is on main.
- Devices that need USB control or bulk transfers (older Lian Li hubs, Corsair H100i v2 and PRO
  coolers), a serial port, or WMI/ACPI (HP Omen and ASUS TUF laptops): no transport exists yet.
- TP-Link Tapo and KLAP devices, which need the user's cloud account credentials.
- Fan and pump control, firmware, save-to-flash, key remapping.
- Device catalog art for the new devices.
