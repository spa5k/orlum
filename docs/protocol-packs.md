# Protocol packs

A protocol pack is a TOML file that describes how to light a simple HID device: which
devices it covers, how its LEDs are laid out, which reports carry a frame of colours, which
reports select a hardware mode and how to read a few read-only values (battery, DPI and so
on). Orlum turns each pack into a HID driver without any Rust code.

Packs suit devices whose protocol is "fixed byte layout + colours + maybe a checksum". A
device that needs a handshake with state, encryption, firmware-dependent layouts or
anything the format below cannot say needs a code driver instead.

- Repository packs live in `assets/protocols/<vendor>/<id>.toml` and are built into the
  binaries.
- User packs are added while Orlum runs, with `orlum pack try` and `orlum pack keep` (see
  [Try a pack](#try-a-pack)). Kept packs live in `<data_root>\protocols\*.toml`
  (`%ProgramData%\Orlum\protocols\` for the service). You can also put a file there yourself;
  the folder is read at start, unless `config.toml` has `user_packs = false` under `[drivers]`.

  A user pack is always experimental, whatever its `status`. A user pack that fails to
  load is skipped and shows up as a `pack_rejected` warning (`orlum status`); the other
  packs still load. A user pack may not reuse the id of a built-in pack or of another user
  pack.
- Packs are switched on and off like any other driver; the pack id is the driver name. Experimental
  packs are on by default, and their devices are marked as experimental.

Check a pack with:

```pwsh
orlum pack check                       # every *.toml under assets/protocols
orlum pack check path\to\my_pack.toml  # one file
orlum pack check path\to\folder        # every *.toml under a folder
orlum pack list --built-in             # the packs built into this version
orlum pack show corsair_mm800          # one of them, as a starting point for yours
```

It prints one line per pack (id, status, device count, example count, file) or one
`problem:` line per problem, naming the file and the field, and exits 0 or 2. `--json` gives
the usual `orlum.v1` envelope; on failure `error.problems` lists
`{file, field?, message}`. (`orlum dev pack check|list|show` is the older name and still works.)

## Try a pack

```pwsh
orlum pack try my_pack.toml    # run it on the connected device for ten minutes
orlum pack list                # your packs: the one on trial and the ones you kept
orlum pack keep my_pack        # store it and load it at every start
orlum pack remove my_pack      # end the trial, or delete a kept pack
orlum pack share my_pack       # write the text of an issue or pull request; sends nothing
```

`try`, `keep` and `remove` need an administrator terminal when Orlum runs as a service. Nothing
is restarted, and other devices keep running. In the Windows app, **Devices > Add a device** shows a
pack on trial with its source, the time left, and Keep and Remove, so you can decide there as well;
Windows asks for administrator permission then.

A trial lives in memory only. It ends after ten minutes, on `pack remove`, or when Orlum stops.
One pack can be on trial at a time; trying another one replaces it.

`pack try` refuses a pack, before anything is sent, when:

- the file does not pass `pack check`;
- no connected device matches it;
- a verified driver, or one that you switched on by name, drives the device (`orlum driver disable
  <driver>` first if you want to compare). From an untested driver that is only on by default, the
  pack takes the device over, with a `driver_replaced` warning;
- it names the USB id of a known bootloader. Such a file is not loaded from the folder either.

A report that the matched interface does not declare, with the same id and length, gives an
`undeclared_report` warning that names it and the ones that are declared. The pack runs all the
same. Windows often rejects such a report, so look there first when the lights do not change.

## Safety rules

The format is deliberately small, and the validator enforces these rules:

- A pack can only write output or feature reports and read input or feature reports on the
  one interface it matched. Nothing else.
- There is no key for saving to flash, EEPROM, firmware update or bootloader commands, and
  pack authors must not encode such commands as ordinary packets. Orlum never calls
  `save_to_flash` on a pack device (it answers `unsupported`).
- Delays are capped at 100 ms, read timeouts at 1000 ms, reports at 4096 bytes and zones at
  2048 LEDs. Frames are sent at most every `min_frame_interval_ms`.
- A pack you load from a file can only read properties. Changing a setting on a device
  (`write` in `[[property]]`) is reserved for the packs that ship with Orlum.
- Unknown keys are errors, so a typo cannot silently change what is sent.
- Every pack with `[direct]` or `[[mode]]` must carry `[[example]]` vectors that
  `orlum pack check` (and the test suite, for repository packs) compares byte for byte. A
  user pack goes through the same check when it loads and is rejected if it fails.
- New packs start as `status = "experimental"`. Only a maintainer who has tested the pack on
  the hardware changes it to `verified`.

## File layout

```toml
schema = 1
id = "acme_glow"                 # [a-z][a-z0-9_]*, at most 40 characters; file name is <id>.toml
name = "Acme Glow keyboards"
vendor = "Acme"
status = "experimental"          # experimental | verified
notes = "docs/protocols/acme.md" # where the protocol is described (required, non-empty)
min_frame_interval_ms = 33       # 10..=10000, default 33
keepalive_ms = 1000              # optional: resend the last frame this often (>= min frame interval, <= 60000)

[interface]                      # optional default interface filter for every device
usage_page = 0xff00
usage = 0x01
number = 2

[params]                         # optional pack-wide integer variables (0..=65535)
tid = 0x3f

[[device]]                       # one or more
name = "Acme Glow K1"
kind = "keyboard"
vid = 0x1234
pid = 0x5678
vendor = "Acme"                  # optional, defaults to the pack vendor
model = "K1"                     # optional model string
interface = { number = 1 }       # optional, replaces the pack-level filter for this device
params = { tid = 0x1f }          # optional, overrides pack params for this device

[[device.zones]]                 # optional; otherwise the pack-level [[zone]] list is used
name = "Keys"
rows = 6
cols = 22

[[zone]]                         # pack-level zones, used by devices without their own
name = "Strip"
leds = 40
resizable = [1, 40]              # optional: [min, max]; leds is the default length
params = { channel = 1 }         # optional zone variables

[direct]                         # optional: per-LED frames
# ...

[[mode]]                         # optional: hardware modes
# ...

[[property]]                     # optional: read-only values
# ...

[[example]]                      # one or more test vectors
# ...
```

A pack needs at least one of `[direct]`, `[[mode]]` or `[[property]]`.

### Top-level keys

| Key | Type | Required | Notes |
| --- | --- | --- | --- |
| `schema` | int | yes | Must be `1`. |
| `id` | string | yes | Driver name; `[a-z][a-z0-9_]*`, at most 40 characters. |
| `name`, `vendor`, `notes` | string | yes | Non-empty. `notes` names the protocol notes file; in a user pack, any pointer to the source (a link, a capture session id). |
| `status` | string | yes | `experimental` or `verified`. User packs are always experimental. |
| `min_frame_interval_ms` | int | no | 10..=10000, default 33. |
| `keepalive_ms` | int | no | Between `min_frame_interval_ms` and 60000. Resends the last frame even if unchanged. |
| `interface` | table | no | Default interface filter (below). |
| `params` | table | no | Integer variables, 0..=65535. Names must not shadow built-in variables. |
| `device` | array | yes | At least one. |
| `zone` | array | see below | Zones for devices that list none. |
| `direct`, `mode`, `property`, `example` | | | Below. |

### Devices and interfaces

| Key | Type | Required | Notes |
| --- | --- | --- | --- |
| `name` | string | yes | Shown to the user. |
| `kind` | string | yes | `motherboard`, `dram`, `gpu`, `keyboard`, `mouse`, `mousepad`, `headset`, `cooler`, `fan_hub`, `led_strip`, `light`, `speaker`, `microphone`, `system`, `other`. |
| `vid`, `pid` | int | yes | USB ids. |
| `vendor`, `model` | string | no | `vendor` defaults to the pack vendor; `model` is optional. |
| `interface` | table | no | Replaces the pack-level filter. |
| `params` | table | no | Override or add variables for this device. |
| `zones` | array | no | Replaces the pack-level `[[zone]]` list. |

The interface filter has five optional keys. Each key that is set must match; an empty filter
matches any interface of the device. The pack opens the first matching interface only. The same
`vid`/`pid` and filter may appear only once in a pack.

| Key | Matches |
| --- | --- |
| `usage_page`, `usage` | The usage of the HID collection. |
| `number` | The USB interface number (-1 over Bluetooth). |
| `output_report`, `feature_report` | A report the interface must declare: `{ id = 0x02 }`, or `{ id = 0x00, len = 9 }` to ask for a length too. `id` is 0 for a device without report ids; `len` (2..=4096) counts the id byte. |

Use the report keys when the sources do not agree on the interface, or to leave out a connection
that needs other packets. The reports are read from what Windows already knows, so nothing is
sent to find out. An interface whose reports are not known does not match:

```toml
[interface]                      # a DualSense on USB; over Bluetooth it has report 0x31 instead
usage_page = 0x0001
usage = 0x0005
output_report = { id = 0x02 }
```

### Zones

| Key | Type | Notes |
| --- | --- | --- |
| `name` | string | Unique within the device. |
| `leds` | int | A linear zone, 1..=2048 LEDs. |
| `rows`, `cols` | int | A matrix zone (instead of `leds`), at most 2048 LEDs in all. |
| `led_names` | array | Optional, matrix zones only: the name of each LED, in LED order (default `<zone> R1C1` and so on). |
| `resizable` | `[min, max]` | Linear zones only, `1 <= min <= leds <= max <= 2048`. The user can set the length (`orlum zone resize`). |
| `params` | table | Zone variables, visible to templates when `direct.scope = "zone"`. |
| `wire` | array | Optional wire id of each LED, in LED order (see [Wire tables](#wire-tables)). Integers and `"a..=b"` ranges, ids 0..=4095, each used once; as many ids as the zone has LEDs; not on resizable zones. |

Every device of a pack with `[direct]` or `[[mode]]` needs at least one zone, or `zones = []`
when the pack has `[[property]]` entries and this device has settings but no lights. A pack with only
`[[property]]` entries may have none: its devices have no lights and show readings only. LEDs are numbered from 0 across the zones of a device,
in order; matrix zones are row-major.

## Templates

`init`, `packet`, `commit` and `release` in `[direct]`, `packets` in `[[mode]]` and `request`
in `[[property]]` are templates: one HID report each.

```toml
{ write = "feature", len = 91, pad = 0x00, data = [0x00, 0x00, "tid", "colors"],
  checksum = { algo = "xor", from = 3, to = 88, at = 89 },
  reply = { read = "feature", len = 91 }, delay_ms = 2, when = "last" }
```

| Key | Type | Notes |
| --- | --- | --- |
| `write` | string | `output` (default, an output report) or `feature` (a feature report). |
| `len` | int | Total report length **including the report id in byte 0**, 1..=4096. |
| `pad` | int | Fill byte for everything `data` does not cover (default 0). |
| `data` | array | Tokens, written from byte 0. Byte 0 is the report id (0 if the device uses none). |
| `checksum` | table | Optional, below. |
| `reply` | table | Optional: read and discard one report after sending (`read = "input" \| "feature"`, `len`, `timeout_ms` default 100, at most 1000, `report_id` for a feature read, default byte 0 of the packet). A missing reply is not an error. |
| `delay_ms` | int | Optional pause after the report, at most 100. |
| `when` | string | Optional expression; the report is sent only when it is not 0. |

### Tokens

| Token | Bytes | Meaning |
| --- | --- | --- |
| `0x22`, `34` | 1 | A literal byte (0..=255). |
| `"expr"` | 1 | An expression, low 8 bits. |
| `"u16le(expr)"`, `"u16be(expr)"` | 2 | An expression as a 16-bit little or big endian value. |
| `"colors"` | 3 × count | The chunk's LED colours, 3 bytes each in `direct.order`. |
| `"colors:N"` | 3 × N | The same, padded with zeros to N LEDs (N is 1..=1365). |
| `"reds:N"`, `"greens:N"`, `"blues:N"` | N | One channel of each LED of the chunk, padded with zeros to N. |
| `"rgb565le"`, `"rgb565be"` | 2 × count | The chunk's LED colours as 16-bit RGB565 (below), little or big endian. |
| `"rgb565le:N"`, `"rgb565be:N"` | 2 × N | The same, padded with zeros to N LEDs (N is 1..=2048). |
| `"entries"` | entry × count | One `direct.entry` per LED of the chunk (see [Entries](#entries)). |
| `"entries:N"` | entry × N | The same, with N slots; unused slots are filled with `direct.entry_pad`. |
| `"color_bytes:OFF:LEN"` | LEN | LEN bytes of the chunk's colour bytes (3 per LED in `direct.order`, as `"colors"` writes them) from byte OFF; bytes past the chunk's colours are zero (see [Colour byte windows](#colour-byte-windows)). |

Colour tokens are allowed only in `direct.packet` and `direct.first_packet`. A chunk must fit
its colour tokens and the whole report must fit `len`; the validator checks this for the
largest chunk of every device.

RGB565 packs a colour into 16 bits, `(R & 0xF8) << 8 | (G & 0xFC) << 3 | (B & 0xF8) >> 3`
(5 bits red, 6 green, 5 blue); `direct.order` does not apply to it.

### Expressions

Expressions are integers, variables and the operators `+ - * | & ^ << >>`, evaluated **left to
right with no precedence and no parentheses**: `"0x10 + chunk"`, `"count * 3 + 4"`,
`"start >> 8"`. Integers may be decimal or `0x` hex. A variable may be written `name` or
`$name`. Arithmetic wraps; a shift by 64 or more gives 0. Unknown variables are errors.

### Variables

| Variable | Available in | Meaning |
| --- | --- | --- |
| pack / device params | everywhere | From `[params]` and `device.params`. |
| zone params | `direct.packet`/`commit` with `scope = "zone"` | From `zone.params`. |
| `start` | direct | Index of the chunk's first LED (in the zone with `scope = "zone"`, in the device otherwise). |
| `count` | direct | LEDs in the chunk. |
| `end` | direct | `start + count`. |
| `chunk` | direct | Chunk number within its scope, from 0. |
| `chunks` | direct | Number of chunks in the scope. |
| `last` | direct | 1 for the scope's last chunk, else 0. |
| `row` | direct | Matrix row of the chunk (with `by_row`), else 0. |
| `zone` | direct | Zone index. |
| `zone_leds` | direct | LEDs in the zone (with `scope = "zone"`) or in the device. |
| `total` | direct | LEDs in the device. |
| `r`, `g`, `b` | direct | The chunk's first LED colour; in `direct.entry`, the entry's own LED. |
| `index` | `direct.entry` | The entry's LED index in the scope. |
| `wire` | `direct.entry` | The entry's wire id: its zone's `wire` table value, else `index`. |
| `slot` | `direct.entry` | The entry's slot in the token, from 0. |
| `speed`, `brightness` | mode | The chosen values (unset speed = range minimum, unset brightness = range maximum, 0 when the mode has no range). |
| `direction` | mode | Index of the chosen direction in the mode's `directions` (0 when unset). |
| `c0.r`, `c0.g`, `c0.b`, `c1.r` … | mode | The mode's colours, from 0. Missing colours are black. |

`init`, `commit` and `release` see the direct variables for the whole device (`start = 0`,
`count = total`, `chunk = 0`, `last = 1`), except a zone-scoped commit (below).

### Checksums

`checksum = { algo, from, to, at }` computes over bytes `from..=to` of the finished report
(the report id is byte 0) and writes the result at `at`. The range must lie inside `len` and
must not include `at`.

| `algo` | Result | Extra keys |
| --- | --- | --- |
| `xor` | XOR of the bytes. | |
| `sum8` | Sum mod 256. | |
| `neg_sum8` | `(0 - sum) mod 256`. | |
| `const_minus_sum8` | `(value - sum) mod 256`. | `value` (required) |
| `crc8` | CRC-8, MSB first, no reflection, no final XOR. | `poly` (required), `init` (default 0) |
| `sum16_le`, `sum16_be` | Sum mod 65536, two bytes at `at`, `at + 1`. | |

## `[direct]`: per-LED frames

```toml
[direct]
order = "grb"            # colour byte order: any permutation of r, g, b (default "rgb")
scope = "zone"           # "device" (default): LEDs counted across the device; "zone": per zone
chunk = 20               # LEDs per packet (default: the whole scope in one packet)
by_row = false           # split matrix zones into one chunk per row (row variable set)
skip_unchanged = true    # default: do not resend a frame (or zone) that did not change
commit_scope = "zone"    # "frame" (default): commit once per frame; "zone": after each zone
max_sum = 460            # optional LED limiter: see below
first_chunk = 13         # optional: LEDs in the first chunk of each scope (see below)
entry = ["wire", "r", "g", "b"]  # optional: layout of one `entries` entry (see below)
entry_pad = 0x00         # fill byte of unused entry slots (default 0)
init = [ ... ]           # sent before the first frame, and again after a hardware mode
first_packet = [ ... ]   # optional: sent for the first chunk of each scope instead of packet
packet = [ ... ]         # sent for every chunk
commit = [ ... ]         # sent after the chunks
release = [ ... ]        # sent when the device closes, if anything was sent before
```

Frames are split into chunks: with `by_row`, each matrix row is its own chunk; otherwise runs
of LEDs are cut every `chunk` LEDs. With `scope = "zone"` chunking restarts in every zone and
unchanged zones are skipped; with `commit_scope = "zone"` the commit follows each changed zone
and sees that zone's variables (`last` is 1 for the last zone sent in the frame).

`packet` needs at least one template; `init`, `commit` and `release` may be empty.

`max_sum` (1 to 764) is a limiter for hardware whose LEDs must not run at full white. A colour
whose `r + g + b` is above it has all three channels scaled by `max_sum / (r + g + b)`, rounded
down, before the packets are built, so the hue is kept. Examples show the bytes after scaling.

### First chunk

For a frame whose first packet has a longer header and so holds fewer LEDs, `first_chunk`
(1..=2048) sets the LED count of the first chunk of every scope; the following chunks take
`chunk` (or the rest of the scope when `chunk` is not set). `first_packet` lists the templates
sent for that first chunk instead of `packet`; without it, `packet` is sent for every chunk
(the `chunk` variable is 0 for the first). The validator checks `first_packet` against the
largest first chunk and `packet` against the largest other chunk. Neither combines with
`by_row`.

```toml
[direct]
chunk = 20
first_chunk = 13
first_packet = [{ len = 65, data = [0x00, 0x56, 0x83, "chunk", 0x00, "colors:13"] }]
packet = [{ len = 65, data = [0x00, 0x56, 0x83, "chunk", 0x00, "colors:20"] }]
```

### Entries

Some devices want each LED as a fixed-size entry with extra bytes: `<id, R, G, B>`,
`<R, G, B, 0xFF>`, `<R, G, B, pad>` and so on. `entry` is the layout of one entry, a list of
tokens rendered once per LED of the chunk: literal bytes, expressions, `"u16le(...)"` /
`"u16be(...)"`, and the LED's own colour as `"colors"` (3 bytes in `direct.order`),
`"rgb565le"` or `"rgb565be"`. In an entry, `r`, `g` and `b` are the entry's LED, and `index`,
`wire` and `slot` are set (see [Variables](#variables)); the chunk variables and parameters
are visible too. The packet template places the entries with `"entries:N"` (N slots, the
unused ones filled with `entry_pad`) or `"entries"` (one per LED). An entries token needs
`entry`, and `entry` needs an entries token.

```toml
[direct]
chunk = 15
entry = ["wire", "r", "g", "b"]
packet = [{ len = 65, data = [0x00, 0xc0, 0x01, "count", 0x00, "entries:15"] }]
```

### Wire tables

A zone's `wire` table gives each LED a wire id (an LED index remap). With `direct.entry` the
id is only the `wire` variable of the LED's entry. Without it, the table places the LEDs in a
wire frame: LED *i* of the zone is sent at slot `wire[i]` of the scope's frame, and slots no
LED is listed at are sent black. The frame is as long as the highest slot plus one, and the
chunks cut that frame instead of the LEDs: `start`, `count` and `chunks` count slots. This is
how a keyboard whose firmware addresses a fixed grid (for example 6 × 21 cells) is described
with a zone of its real size. With `scope = "device"`, either every zone of the device has a
table or none has; ids are unique within a scope; `by_row` is not allowed with wire frames.

```toml
# 6 x 17 keys in the firmware's 6 x 21 cell grid (row r, column c at r * 21 + c).
zones = [{ name = "Keyboard", rows = 6, cols = 17,
           wire = ["0..=16", "21..=37", "42..=58", "63..=79", "84..=100", "105..=121"] }]
```

### Colour byte windows

A few devices cut the colour byte stream at fixed byte offsets that are not LED boundaries
(for example 40 colour bytes in the first report and 60 in each of the others).
`"color_bytes:OFF:LEN"` writes bytes OFF to OFF + LEN - 1 of the chunk's colour bytes (3 per
LED, in `direct.order`), zeros past the end. Without `chunk` the whole device is one chunk,
so one template per report can take its own window:

```toml
packet = [
  { len = 65, data = [0x00, 0x10, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
                      0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
                      0x00, "color_bytes:0:40"] },
  { len = 65, data = [0x00, 0x11, 0x01, 0x00, 0x00, "color_bytes:40:60"] },
  { len = 65, data = [0x00, 0x11, 0x02, 0x00, 0x00, "color_bytes:100:60"] },
]
```

## `[[mode]]`: hardware modes

```toml
[[mode]]
name = "Static"
colors = 1                 # colour slots the user sets (0..=255)
speed = [0, 255]           # optional range
brightness = [0, 100]      # optional range
directions = ["left", "right"]   # optional
packets = [ { write = "feature", len = 91, data = [0x00, "c0.r", "c0.g", "c0.b"] } ]
```

Names are unique, and with `[direct]` a mode may not be called `Direct` (that mode is added
for you, first). Directions are `left`, `right`, `up`, `down`, `horizontal`, `vertical`,
`clockwise`, `counter_clockwise`, `inward`, `outward`. Selecting a hardware mode sends its
packets once; returning to Direct sends `init` again before the next frame.

## `[[property]]`: readings and settings

```toml
[[property]]
id = "battery.level"         # group comes from the first segment, or set `group`
label = "Battery"
unit = "percent"             # percent, celsius, rpm, hz, dpi, db, minutes
type = "number"              # number (default) | bool | enum
request = { write = "feature", len = 91, data = [0x00, 0x00, 0x1f, 0, 0, 0, 0x02, 0x07, 0x80],
            checksum = { algo = "xor", from = 3, to = 88, at = 89 } }
reply = { read = "feature", len = 91, match = [[7, 0x07], [8, 0x80]], skip = 4 }
value = { offset = 10, len = 1, mul = 0.392157, min = 0, max = 100 }
```

| Key | Notes |
| --- | --- |
| `id` | Unique. The group is taken from the first segment when it is one of `battery`, `connection`, `pointer`, `buttons`, `audio`, `microphone`/`mic`, `power`, `fans`/`fan`, `sensors`/`temp`/`load`, `keys`, `lighting`; otherwise set `group` (`battery`, `connection`, `pointer`, `buttons`, `audio`, `microphone`, `power`, `fans`, `sensors`, `keys`, `lighting`). |
| `label` | Default: the id. |
| `when` | Optional expression over the parameters. The property exists only on devices where it is not 0. Several `[[property]]` tables may share an id when `when` picks at most one of them per device. |
| `step` | Numbers: the step a written value must follow. A number or a parameter name. |
| `request` | Optional template sent before reading (no colour tokens). |
| `reply.read`, `reply.len`, `reply.timeout_ms` | How to read the answer (`input` or `feature`; timeout default 100, at most 1000). `report_id` sets byte 0 of a feature read (default: byte 0 of the request). |
| `reply.match` | `[offset, byte]` pairs the reply must have. Replies that do not match are skipped. |
| `reply.skip` | How many non-matching replies to skip before giving up (default 4, at most 16). |
| `reply.wait_ms` | Pause before each further read after a reply that did not match (default 0, at most 50). A number or a parameter name. |
| `value.offset`, `value.len` | 1 or 2 bytes of the reply; `endian = "le"` (default) or `"be"`. |
| `value.mask`, `value.shift` | Applied to the raw value: `(raw & mask) >> shift` (mask at most 0xffff, shift at most 15). |
| `value.mul`, `value.add` | Numbers: `raw * mul + add` (mul non-zero). |
| `value.min`, `value.max` | Numbers: clamp, and the advertised range (default: the range the raw value can give). A number or a parameter name, so each device can have its own. |
| `true_values` | Bool: raw values that mean true (default: any non-zero value). |
| `map` | Enum: `{ "0" = "Wired", "1" = "Wireless" }`; unknown raw values make the property unavailable. |
| `labels` | Enum: display text of a value, `{ "1000" = "1000 Hz" }` (default: the value). |
| `write` | Repository packs only: how a new value is sent, below. |

Properties with the same `request` and reply settings share one exchange. A property whose
reply never matches is left out of the result (unavailable), not an error. After three
requests in a row without an answer the rest are not sent (the device is asleep). Pack properties
are polled every 5 seconds while someone watches them.

### `write`

```toml
write = { persistence = "device",
          packets = [ { write = "feature", len = 91, data = [0x00, 0x00, "tid", 0, 0, 0, 0x07, 0x04, 0x05, 1, "u16be(value)", "u16be(value)"],
                        checksum = { algo = "xor", from = 3, to = 88, at = 89 }, delay_ms = 2 } ],
          reply = { read = "feature", len = 91, match = [[1, 0x02]], skip = 8, wait_ms = 10 } }
```

| Key | Notes |
| --- | --- |
| `persistence` | `device`: the device keeps the value. `daemon`: the device forgets it, so Orlum keeps it and sets it again after a reconnect. |
| `packets` | Templates with one more variable, `value`: the raw value (`(shown - add) / mul`, the `map` key of the option, or for a bool the first of `true_values`, else 1, and 0 for off). |
| `reply` | Optional, the same keys as the property's `reply`: read after each packet. When nothing matches, the write fails with a hint that the device may be asleep. |

A property with `mask` or `shift` cannot be written. Every writable property needs an example.

## `[[example]]`: test vectors

```toml
[[example]]
device = 0                 # index into [[device]] (default 0)
what = "frame"             # "frame", "mode" or "property"
fill = "#000000"           # frame: colour for every LED (default black)
colors = ["#ff0000", "00ff00"]   # frame: first LEDs; mode: the mode colours
expect = [
  "22 10 01 00 00 ff 00 ..",     # one hex string per report, spaces optional
]

[[example]]
what = "mode"
mode = "Static"
colors = ["#ff8000"]
speed = 10                 # optional
brightness = 50            # optional
direction = "left"         # optional
expect = ["..."]

[[example]]
what = "property"          # the packets that write one value
property = "pointer.dpi"
value = 1600
expect = ["..."]
```

A frame example renders `init` plus one frame (all chunks and commits), with the device's
default zone lengths; a mode example renders the mode's packets. Each `expect` entry is the
full report including byte 0. Ending an entry with `..` means "the rest of the report is the
padding byte". Colours use any form `orlum` accepts (`#rrggbb`, `rrggbb`, names).

Write the expected bytes from the protocol notes or a capture, **not** by copying what the
renderer produces; the point of an example is to catch a pack that says something other than
what the device expects.
