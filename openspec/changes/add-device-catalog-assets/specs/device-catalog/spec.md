# Spec Delta

## Purpose

Describes how every device looks and is laid out (names, images, button callouts, light
positions, connector positions) as data files, so real product art can be added later
without changing code, and so a device with no entry still renders correctly.

## ADDED Requirements

### Requirement: Catalog location and entry files
The repository SHALL contain a device catalog at `assets/devices/` in which each device
model is one folder `<vendor>/<model>/` holding a `device.json` and the files it
references, and each device kind has a fallback folder `categories/<kind>/`. Every
`device.json` SHALL validate against `assets/devices/catalog.schema.json` and SHALL
state `schema`, `id`, `display_name`, `kind`, and a `license` block.

#### Scenario: Adding a device without code
- **WHEN** a contributor adds `assets/devices/acme/glide-pro/device.json` with art and a `match` for its VID and PID
- **THEN** a UI shows that device with the new name and art after the catalog is reinstalled, with no source code change

#### Scenario: Invalid entry
- **WHEN** a `device.json` lacks `display_name`
- **THEN** `lightsmith dev catalog check` reports the file and the missing field and exits non-zero

### Requirement: Matching devices to entries
An entry SHALL declare one or more `match` keys of `{bus, vid, pid, model?}`. A device
SHALL resolve to the entry with the most specific key that matches it: bus, VID, PID and
model first, then bus, VID and PID, then the category entry for the device's kind, then
`categories/other`. `model` SHALL be compared case-insensitively with the device
record's `model` field. Two entries in one catalog SHALL NOT share the same most
specific key.

#### Scenario: Board distinguished by model
- **WHEN** a device `hid:0db0:0076:…` reports `model` `MAG X870E TOMAHAWK WIFI (MS-7E59)`
- **THEN** it resolves to the MAG X870E Tomahawk entry, and another MSI board with the same VID and PID does not

#### Scenario: Unknown device
- **WHEN** a mouse has no entry
- **THEN** it resolves to `categories/mouse`

#### Scenario: Kind newer than the catalog
- **WHEN** a device reports a kind the installed catalog has no category for
- **THEN** it resolves to `categories/other`

#### Scenario: Duplicate key
- **WHEN** two entries declare the same bus, VID, PID and model
- **THEN** the checker fails and names both entries

### Requirement: Device model field
Device records SHALL be able to carry an optional `model` string supplied by the driver
as a stable product key where bus, VID and PID do not identify the product. The
`msi_mysticlight` driver SHALL set it to the board product string. Clients that do not
know the field SHALL be unaffected.

#### Scenario: Mystic Light board
- **WHEN** a client calls `devices.get` for the MSI Mystic Light controller
- **THEN** the record includes `model` with the board's product string

#### Scenario: Device without a model
- **WHEN** a driver sets no model
- **THEN** the field is absent and matching uses bus, VID and PID only

### Requirement: Image sets
An entry SHALL be able to declare images for the roles `hero` and `tile`, each with a
`light` variant, an optional `dark` variant, an `aspect`, and a `tint` of `theme` or
`none`. A variant SHALL reference an SVG file, PNG files at scales `1x`, `2x` and `4x`,
or both. An entry MAY declare `inherits` to take any omitted images, callouts, zones and
connectors from one other entry.

#### Scenario: Dark variant missing
- **WHEN** an entry has only a `light` hero and the app is in dark theme
- **THEN** the light variant is used

#### Scenario: Metadata-only entry
- **WHEN** an entry declares `inherits: "categories/headset"` and no images
- **THEN** it shows the category headset art under its own display name

#### Scenario: High-DPI display
- **WHEN** an entry has PNGs at `1x` and `2x` and the display scale is 150 %
- **THEN** the `2x` file is used

### Requirement: Normalized coordinates
All positions in an entry (callout anchors, LED positions, layout paths and areas,
connector anchors) SHALL be expressed as `[x, y]` in the range 0 to 1 relative to the
hero image box, with the origin at the top-left. Positions SHALL NOT depend on pixel
size, scale or file format.

#### Scenario: Art redrawn at another size
- **WHEN** a hero image is replaced by one with the same aspect ratio and different pixel dimensions
- **THEN** every callout and light position still lands on the same part of the picture

#### Scenario: Out-of-range coordinate
- **WHEN** an anchor is `[1.2, 0.5]`
- **THEN** the checker fails and names the entry and field

### Requirement: Callouts
An entry SHALL be able to declare callouts `{id, label, anchor, side, binds?}`. `binds`
SHALL name a property id or id prefix, or `zone:<zone-name>`. A UI SHALL draw a callout
only when its binding exists on the live device, or when it has no binding.

#### Scenario: Button callout
- **WHEN** an entry binds a callout to `buttons.4` and the device exposes `buttons.4.action`
- **THEN** the UI draws the label at the anchor and shows the button's current action

#### Scenario: Binding absent
- **WHEN** the live device has no `buttons.4.action` property
- **THEN** that callout is not drawn

### Requirement: Zone and LED layouts
An entry SHALL be able to declare, per lighting zone, a friendly name and a layout of
type `points` (one position per LED), `path` (LEDs spread evenly along a polyline, for
any LED count) or `area` (one region showing the zone's average colour). Zone names
SHALL match the device's zone names case-insensitively. A UI SHALL ignore layouts for
zones the device lacks and SHALL use the category layout for device zones the entry
does not cover.

#### Scenario: Resizable header
- **WHEN** a zone with a `path` layout has 60 LEDs and is later resized to 30
- **THEN** the preview spreads 30 lights along the same path with no catalog change

#### Scenario: Point count mismatch
- **WHEN** a `points` layout lists 87 positions and the device zone has 104 LEDs
- **THEN** the UI spreads the 104 lights along the path through the listed points

#### Scenario: Zone not in the catalog
- **WHEN** the device has a zone the entry does not mention
- **THEN** the UI lays it out with the category's generic layout and uses the daemon's zone name

### Requirement: Connector positions
An entry for a motherboard or hub SHALL be able to declare connectors `{id, zone?,
label, type, anchor, side}` with `type` one of `argb_header`, `rgb_header`,
`fan_header`, `pump_header` or `usb`. A connector with a `zone` SHALL be presented with
that zone's light count and state.

#### Scenario: Owner's board
- **WHEN** the MAG X870E Tomahawk entry is resolved
- **THEN** it provides four connectors bound to the zones `JAF`, `JARGB 1`, `JARGB 2` and `JARGB 3`, each with an anchor on the board picture

### Requirement: Category fallbacks
The catalog SHALL contain a category entry with a hero image, a tile image and a generic
zone layout for every device kind the daemon defines, and one for `other`. Category art
SHALL be monochrome art with `tint: theme`.

#### Scenario: Every kind covered
- **WHEN** the checker runs
- **THEN** it fails if any device kind lacks a category entry

#### Scenario: Unknown keyboard preview
- **WHEN** a keyboard without an entry runs an effect
- **THEN** its page shows the category keyboard with a live preview along the generic layout

### Requirement: SVG and raster safety rules
Catalog SVG files SHALL NOT contain scripts, event attributes, `foreignObject`, embedded
or linked images, external references, style blocks, text elements or animation, and
SHALL be at most 256 KiB. Art with `tint: theme` SHALL use only the documented token
colours. PNG files SHALL be at most 2048 pixels on the long side and 1 MiB. A UI SHALL
NOT render a file that breaks these rules and SHALL fall back instead.

#### Scenario: Script in an SVG
- **WHEN** an SVG contains a `<script>` element
- **THEN** the checker fails, and a UI that meets the file in a pack does not render it

#### Scenario: Theme tint
- **WHEN** a `tint: theme` SVG is shown in dark and then light theme
- **THEN** its token colours are replaced with that theme's outline, surface and detail colours

### Requirement: Asset licensing policy
Entries SHOULD declare `license` with an SPDX id from `CC0-1.0`, `CC-BY-4.0`,
`CC-BY-SA-4.0` or `GPL-3.0-or-later`, an author and a source statement. Until the
owner enables enforcement (before the first public release), licence problems SHALL be
reported as warnings and SHALL NOT fail the checker. Catalog art
SHALL be original work; vendor press images, renders, photos, anything traced from
them, and vendor logos or trademarks SHALL NOT be included. Product and vendor names
SHALL appear only as text. `assets/devices/ATTRIBUTION.md` SHALL be generated from the
licence blocks and shipped with the app.

#### Scenario: Disallowed licence
- **WHEN** an entry declares `CC-BY-NC-4.0` or has no `license` block
- **THEN** the checker prints a warning naming the allowed licences and still passes

#### Scenario: Attribution is current
- **WHEN** an entry's author changes and `ATTRIBUTION.md` is not regenerated
- **THEN** `lightsmith dev catalog index --check` fails in CI

#### Scenario: Removing an entry
- **WHEN** an entry is deleted after a rights complaint
- **THEN** the device falls back to its category art with no code change

### Requirement: Validation tool and CI check
The CLI SHALL provide `lightsmith dev catalog check [<dir>]`, which validates every
rule of this capability that can be checked from files, and `lightsmith dev catalog
index [<dir>] [--check]`, which generates `catalog.index.json` and `ATTRIBUTION.md`.
Both SHALL support `--json` and be run by CI, which SHALL fail on any problem or stale
generated file. `lightsmith dev catalog resolve` SHALL print the entry chosen for a
given bus, VID, PID, model and kind.

#### Scenario: Clean catalog
- **WHEN** `lightsmith dev catalog check` runs on a valid catalog
- **THEN** it exits 0

#### Scenario: Missing image
- **WHEN** a `device.json` references `hero.svg` and the file does not exist
- **THEN** the checker exits 2 and names the entry and the file

#### Scenario: JSON report
- **WHEN** it runs with `--json` on a catalog with two problems
- **THEN** stderr carries a `lightsmith.v1` failure envelope with code `invalid_params` whose `error.problems` lists both

#### Scenario: Resolve for a UI test
- **WHEN** `lightsmith dev catalog resolve --bus hid --vid 0db0 --pid 0076 --kind motherboard` runs without a model
- **THEN** it prints the motherboard category entry as the result

### Requirement: Asset lookup order and packs
A UI SHALL look up entries in this order: per-user packs under
`%LOCALAPPDATA%\Lightsmith\assets\packs\`, per-machine packs under
`%ProgramData%\Lightsmith\assets\packs\`, then the built-in catalog installed with the
app. A pack SHALL be a folder with a `pack.json`, an index and entries in the catalog
layout. A UI SHALL never fetch assets from the network or execute pack content.

#### Scenario: Pack overrides built-in art
- **WHEN** a per-user pack has an entry with the same match key as a built-in entry
- **THEN** the pack's entry is used

#### Scenario: Broken pack
- **WHEN** a pack's index cannot be parsed
- **THEN** the pack is skipped, the built-in catalog is used, and the app shows no error dialog

#### Scenario: Offline machine
- **WHEN** the machine has no network connection
- **THEN** every device still gets its image from local files

### Requirement: Image selection, caching and fallback
A UI SHALL choose an image variant by theme and display scale, SHALL cache rasterized
images in memory and under `%LOCALAPPDATA%\Lightsmith\cache\assets\`, and SHALL fall
back from the entry to its inherited entry, then the category, then `other`, when a
file is missing or unreadable. The cache SHALL be safe to delete at any time.

#### Scenario: Cache deleted
- **WHEN** the cache folder is deleted while the app is closed
- **THEN** the app starts normally and rebuilds what it needs

#### Scenario: Unreadable image
- **WHEN** an entry's hero file is corrupt
- **THEN** the page shows the inherited or category image instead of a broken picture

### Requirement: Catalog is installed with the app
`lightsmithd install` and the release archive SHALL place the built-in catalog under
`ui\assets\devices\` next to the app, including `catalog.index.json` and
`ATTRIBUTION.md`.

#### Scenario: Release archive
- **WHEN** a release zip is built
- **THEN** it contains `ui/assets/devices/catalog.index.json` and at least one entry per device kind
