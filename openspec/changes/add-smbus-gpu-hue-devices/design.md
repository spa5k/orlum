# Design

## Context

See the proposal and `docs/PLAN.md` §18h. The owner is not available for questions. Nobody
writing this change may touch real hardware: no SMBus or I2C access (not even reads), no HID
writes, no installs. Correctness comes from protocol notes, golden bytes on fakes, struct
layout tests and independent review. Real-hardware checks are written down as probe examples
and steps for the owner's agent.

## Decisions

### D1. One bus trait for SMBus hosts and GPU I2C masters, with a read-only view

`lightsmith_drivers::i2c::I2cBus` has the SMBus byte, word and block calls and plain I2C
read/write. Backends implement what their hardware can do. Protocol drivers are written
against `&mut dyn I2cBus`, so `gigabyte_gpu` runs unchanged over NVAPI and over ADLX.

- There is **no quick-write** in the trait. Presence is tested with a read.
- `i2c::ReadOnly` wraps a bus and refuses every write with an `internal` error before it
  reaches the backend. All detection code receives the bus only through it, so "detection
  never writes" holds by construction and is tested once.
- `i2c::FakeI2c` records every transaction; every driver has golden-byte tests on it.

Alternative considered: one trait per backend (as OpenRGB's `i2c_smbus_interface` subclasses).
Rejected: the GPU protocols are shared between vendors' cards.

### D2. SMBus needs two switches, and the scan is reads only

1. `[smbus] enabled = true` (default false) creates the bus. Without it PawnIO is not loaded
   and nothing is sent.
2. Each driver is experimental, so `[drivers]` must allow it before a device is opened.

With only the first switch on, devices appear as `unsupported` with the usual hint. That step
sends reads only, and only to an allow-list of addresses per family.

The published OpenRGB procedure writes during detection (quick-write presence tests, SPD page
selects, ENE register-pointer writes, slot remaps). Lightsmith moves every one of those out of
the scan: the scan uses plain byte reads; anything that needs a write happens in `open()`,
which only runs for a driver the user enabled. SPD addresses (`0x50`-`0x57`) and the page
select addresses (`0x30`-`0x37`) are never written, enforced by a guard every driver goes
through. Save and commit-to-flash values are forbidden constants with a test that scans every
packet a driver can produce.

ENE slot remapping moves controllers to other addresses until power-off. It is off unless
`[smbus] allow_remap = true`. Without it, Lightsmith drives what answers at the shared address
(all modules in step) and any controller already remapped by the firmware.

Alternative considered: gate the scan itself behind `[drivers]` only. Rejected: a user who
enables one driver would then trigger probes for every family, and there would be no way to
see what was found without allowing writes.

### D3. PawnIO is found, never installed; module blobs are not in the repository

`PawnIOLib.dll` is loaded by absolute path from PawnIO's install folder. Module blobs
(`SmbusPIIX4.bin`, `SmbusI801.bin`) are LGPL binaries from the PawnIO.Modules release; they
are looked for in `<exe dir>\pawnio\` and `<data_root>\pawnio\`. The repository holds neither.
Missing pieces give an `unsupported` error with reason `pawnio_missing` or
`pawnio_modules_missing` and a hint, and no bus traffic. Every transfer holds the
`Global\Access_SMBUS.HTP.Method` mutex that other hardware tools use.

Shipping the blobs in the release zip is allowed by their licence and is left to the release
packaging; it is not part of this change.

### D4. GPU I2C lighting merges into the GPU device and never probes blindly

A graphics card is matched by PCI subsystem vendor first. Only then, and only with the driver
allowed by `[drivers]`, is its I2C bus touched: at most one plain read at the documented
address as detection. The Blackwell handshake starts with a write, so it belongs to `open()`.
A card whose subsystem id is in no table (the owner's `1458:4183`) gets a conservative default
layout that can be corrected in `config.toml`.

AMD: ADLX is loaded from System32 when `[sensors] adlx = true`. Vtable layouts are taken from
the public MIT-licensed SDK headers, recorded by SDK tag, and covered by layout tests.

### D5. Hue: pairing is a daemon method, keys stay in the data root

The service owns the data folder, so the CLI cannot store the key itself. `hue.pair` makes one
attempt; the CLI repeats it while the reason is `link_button_not_pressed`. Keys are stored
under `<data_root>\hue\`, one file per bridge, and are redacted from `Debug`, logs, errors and
every wire shape. `hue.pair` refuses hosts that are not private or link-local, because the
service must not be a way to send requests to arbitrary hosts.

Entertainment streaming needs DTLS 1.2 with a PSK suite, which `rustls` lacks. The choice is a
small in-tree client for the single suite `TLS_PSK_WITH_AES_128_GCM_SHA256`, built on
RustCrypto primitives.

Alternative considered: the `openssl` crate, vendored. Rejected: it needs Perl and NASM to
build on Windows and adds a large C dependency for one socket. Alternative: `webrtc-dtls`.
Rejected: it pulls an async stack into a crate that is otherwise blocking.

Each entertainment configuration is one device with one LED per channel. Lights outside any
entertainment configuration are single-LED devices driven over REST, at most one frame per
second.

### D6. Aula F75: follow the receiver the owner has

A passive descriptor read of the owner's receiver shows `ff02:0002` with 20-byte reports (id
`0x13`) and `ff04:0002` with one 8-byte feature report (id 6). The earlier notes assumed
17-byte reports and 520-byte feature reports, which this unit does not have. The battery pack
and the lighting support follow what the receiver exposes and what public sources document
for that layout; anything undocumented stays out and gets a capture plan instead.

## Risks

- **A wrong SMBus write can corrupt SPD data.** Mitigation: D2, an independent review of the
  SMBus and PawnIO code, and owner checks that start with the read-only probe.
- **FFI layouts written without hardware** (PawnIO, NVAPI I2C, ADLX). Mitigation: layouts from
  headers, layout tests, probes that print before anything writes.
- **An in-tree DTLS client** is security-relevant code. Mitigation: one suite, send-only,
  tested against an independent implementation; the peer is a device on the user's LAN that
  already holds the shared key.
