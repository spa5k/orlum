# Design

## Context

The sample draws devices with `Path`/`Rectangle` code in `Art.cs` and hard-codes callout positions per screen (`Screens/MouseScreen.cs`, `Screens/PcScreen.cs`; see `screenshots/02-mouse-dark.png` and `07-pc-lights-dark.png`). The look is monochrome line/fill art that takes its colours from the theme, with lit areas overlaid in colour. Device ids are `<bus>:<vid4>:<pid4>:<discriminator>` (`openspec/config.yaml`). The app is installed under `%ProgramFiles%\Lightsmith\ui\` by `lightsmithd install` (`add-windows-ui` D7). Owner decision: docs/PLAN.md §18d #2.

## Goals / Non-Goals

**Goals:** add or improve a device's look by adding files, with no code change and no rebuild of the app; one fallback path that always renders something correct; art that is legally clean; a check that catches broken entries before release.

**Non-Goals:** shipping real product art now; online distribution; using the catalog to decide device behaviour.

## Decisions

### D1. Location and layout
```
assets/devices/
  catalog.schema.json            JSON Schema (draft 2020-12) for device.json
  catalog.index.json             GENERATED: flat match table -> entry path
  ATTRIBUTION.md                 GENERATED from every entry's licence block
  categories/
    mouse/device.json  hero.svg  tile.svg
    keyboard/ headset/ microphone/ gpu/ motherboard/ system/ led_strip/ ... one per device kind
  msi/mag-x870e-tomahawk-wifi/device.json  (+ art, or "inherits" the category art)
  hyperx/cloud-alpha-wireless/device.json
  ...
```
At the repository root rather than under `ui/windows/`, because the catalog is not Windows-specific: GTK and SwiftUI clients will read the same files. Folder names are lower-case `a-z0-9-`. The entry id is `<vendor>/<model>`.
*Alternative:* embed in the app as resources. Rejected: defeats "drop in without code changes".
*Alternative:* serve assets from the daemon over IPC. Rejected: megabytes of art over a 1 MiB-framed JSON pipe, and the daemon has no use for pictures.

### D2. JSON, not TOML
`device.json` validated by a JSON Schema. The consumers are C#, Swift and Rust; JSON needs no extra parser anywhere, and a schema gives editor completion and one validation source. (`config.toml` and profiles stay TOML; they are hand-edited settings, this is structured data.)

### D3. Entry format
```json
{
  "schema": 1,
  "id": "msi/mag-x870e-tomahawk-wifi",
  "display_name": "MSI MAG X870E Tomahawk WiFi",
  "short_name": "Motherboard",
  "vendor": "MSI",
  "kind": "motherboard",
  "match": [{"bus": "hid", "vid": "0db0", "pid": "0076", "model": "MAG X870E TOMAHAWK WIFI (MS-7E59)"}],
  "inherits": "categories/motherboard",
  "images": {
    "hero": {"aspect": 1.0, "tint": "theme",
             "light": {"svg": "hero.svg"},
             "dark":  {"svg": "hero.svg"}},
    "tile": {"aspect": 1.0, "tint": "theme", "light": {"svg": "tile.svg", "png": {"1x": "tile.png", "2x": "tile@2x.png"}}}
  },
  "connectors": [
    {"id": "jargb3", "zone": "JARGB 3", "label": "JARGB 3 connector", "type": "argb_header", "anchor": [0.93, 0.07], "side": "right"}
  ],
  "zones": [
    {"zone": "JARGB 3", "friendly_name": "Processor cooler", "editable_name": true,
     "layout": {"type": "path", "points": [[0.40, 0.30], [0.60, 0.30], [0.60, 0.50], [0.40, 0.50]], "closed": true}}
  ],
  "callouts": [],
  "license": {"spdx": "CC0-1.0", "author": "Lightsmith contributors", "source": "original", "notes": ""}
}
```
Field rules:
- **`match`**: one or more of `{bus, vid, pid, model?}`. `vid`/`pid` are 4 lower-case hex digits; `model` is compared case-insensitively to the device record's `model`. Specificity order: bus+vid+pid+model > bus+vid+pid > category by `kind`. Two entries with the same most-specific key are a validation error.
- **`kind`** must be a device kind. It is used for navigation only when the daemon reports `other`; otherwise the daemon's kind wins.
- **`inherits`**: another entry (normally a category) whose images, callouts, zones and connectors are used for anything this entry omits. One level only; categories cannot inherit.
- **`images`**: roles `hero` (device page, about 480 px tall) and `tile` (Home/device lists, about 160 px). Each role has `light` and optional `dark` (dark falls back to light). Each variant has `svg` and/or `png` with scale keys `1x`, `2x`, `4x`. `aspect` is width/height. `tint`: `theme` (the SVG uses the token colours of D5 and is recoloured to the theme) or `none` (full-colour art, drawn as is).
- **Coordinates** everywhere are normalized to the hero image box: `[x, y]` with `0,0` top-left and `1,1` bottom-right. They are independent of pixel size, scale and the file format.
- **`callouts`**: `{id, label, anchor: [x, y], side: left|right|top|bottom, binds?}` — a labelled leader line from a point on the art. `binds` names what the callout represents: a property id or prefix (`buttons.4`) or `zone:<zone-name>`. The UI shows the bound value next to the label and hides callouts whose binding the live device lacks.
- **`zones`**: per lighting zone, `{zone, friendly_name?, editable_name?, layout}`. `layout` is one of:
  - `{"type":"points","leds":[[x,y],...]}` — one position per LED (keyboards, fixed layouts). The count should equal the zone's LED count; when it does not, the UI falls back to `path` through the given points.
  - `{"type":"path","points":[[x,y],...],"closed":bool}` — LEDs are spread evenly along the polyline, whatever the count (strips, rings, resizable headers).
  - `{"type":"area","rect":[x,y,w,h]}` — the whole area takes the zone's average colour (single-colour zones, glow behind a logo).
  `zone` matches the daemon's zone name case-insensitively.
- **`connectors`** (motherboards and hubs): `{id, zone?, label, type, anchor, side}`, `type` ∈ `argb_header | rgb_header | fan_header | pump_header | usb`. A connector with a `zone` gets that zone's read-only light count and state in the UI.
- **`license`**: `{spdx, author, source, notes?}` — see D7. Required on every entry that ships its own art; an entry that only inherits art still needs it for its metadata (`CC0-1.0` by default).
*Alternative:* pixel coordinates. Rejected: break as soon as art is redrawn at another size.

### D4. Fallback chain
Resolve a live device to: (1) most specific matching entry in any pack or the built-in catalog, (2) `categories/<daemon kind>`, (3) `categories/other`. Every kind in `DeviceKind` MUST have a category entry, enforced by the checker, so step 3 is only for kinds added by a newer daemon than the installed catalog. A category entry has a hero and tile image, default callouts for the well-known property groups where they make sense (mouse buttons 1–5), and a generic zone layout (`path` along the device outline) so previews work for unknown devices too.

### D5. SVG subset and theme tokens
The monochrome look needs art that follows the theme. Art with `tint: theme` uses only these paint values, which the renderer substitutes at load:

| Token in the file | Meaning |
| --- | --- |
| `#010101` | outline / primary stroke |
| `#020202` | surface fill |
| `#030303` | raised or secondary fill |
| `#040404` | detail (keys, vents, screws) |
| `#050505` | lit area placeholder (covered by the live preview) |

Fixed grey codes rather than `currentColor`/CSS variables because WinUI's `SvgImageSource` and Direct2D's SVG support, GTK's librsvg and Apple's renderers disagree on CSS; a string substitution before parsing works on all of them. The checker rejects, in every SVG: `<script>`, event attributes, `<foreignObject>`, `<image>`/embedded rasters, external references (`href` to anything but `#local`), `<style>` blocks, `<text>` (convert to paths), animation elements, and files over 256 KiB. PNGs: sRGB, with alpha, at most 2048 px on the long side, at most 1 MiB each.

### D6. The `model` field
Drivers set an optional stable `model` string when VID/PID is not enough to tell products apart. `msi_mysticlight` uses the registry `BaseBoardProduct` value it already reads (`MAG X870E TOMAHAWK WIFI (MS-7E59)`). Absent for most devices. It is identification data only, redacted like nothing else (it is not personal), and additive on the wire.
*Alternative:* glob-match the catalog against `name`. Rejected: names are presentation strings and already embed the model in driver-specific ways.

### D7. Asset licensing policy
> **Owner decision 2026-12-12 (PLAN §18e): enforcement is deferred.** Until before the first public release the checker only *warns* on licence problems, and a missing `license` block is allowed. The policy below is the target and is not a blocker now.

- **Allowed:** original artwork by the contributor (or with the author's written permission), under `CC0-1.0`, `CC-BY-4.0`, `CC-BY-SA-4.0` or `GPL-3.0-or-later`. Photos or measurements the contributor took themselves may be used as a drawing reference.
- **Not allowed:** vendor press images, renders, marketing photos, manual scans or anything traced from them; vendor logos, wordmarks and other trademarks drawn in the art; anything under a NonCommercial or NoDerivatives licence; AI output whose source material cannot be stated.
- **Names:** product and vendor names appear as plain text in `display_name` (nominative use), never as a logo.
- **Record:** every entry's `license` block; `ATTRIBUTION.md` is generated from the blocks and shipped with the app; the About page links to it.
- **Review:** PRs that add art are labelled `legal-review` until a maintainer has checked the source statement.
- **Takedown:** an entry can be removed in a patch release without code changes; the device falls back to category art.
This is a project rule, not legal advice; when in doubt the answer is the category illustration.

### D8. Validation tool and CI
`lightsmith dev catalog check [<dir>]` (default `assets/devices`): schema validation of every `device.json`; referenced files exist and no unreferenced files remain; coordinates within 0–1; `match` uniqueness; every device kind has a category entry; `inherits` targets exist; image `aspect` matches the SVG viewBox / PNG size within 2 %; the SVG and PNG rules of D5; licence `spdx` in the allowed list; a soft word-list scan of SVG ids/titles for vendor names (warning). Exit 0, or 2 (`invalid_params`) with one line per problem; with `--json` the failure envelope's `error.problems` lists them (`[{entry, file?, field?, rule, message}]`).
`lightsmith dev catalog resolve --bus --vid --pid [--model] [--kind]` prints the chosen entry and the fallback chain; it is the reference UI resolvers are tested against.
`lightsmith dev catalog index [<dir>] [--check]` writes `catalog.index.json` (schema version, entries sorted by id with their match keys and relative paths) and `ATTRIBUTION.md`; `--check` fails if the files on disk differ.
CI runs both on Linux in the existing workflow. The commands live in the hidden `dev` group of the CLI so pack authors can validate with an installed `lightsmith`, and no new crate is needed.
*Alternative:* a PowerShell script like `check-spdx.ps1`. Rejected: needs to run on Linux CI and parse JSON Schema and XML properly.

### D9. Resolution, packs and caching in a UI
Lookup roots, highest priority first:
1. `%LOCALAPPDATA%\Lightsmith\assets\packs\<pack>\` (per user)
2. `%ProgramData%\Lightsmith\assets\packs\<pack>\` (per machine)
3. `<app dir>\assets\devices\` (built-in, installed by `lightsmithd install` under `%ProgramFiles%\Lightsmith\ui\assets\devices\`)

A pack is a folder with the same layout as `assets/devices/` plus `pack.json` (`{schema, id, name, version, license, homepage?}`) and its own `catalog.index.json`. Packs within a root are ordered by `id`. A pack entry overrides a built-in entry with the same match key; a pack that fails to load is skipped with a log line, never an error dialog.
UI behaviour (binding for `redesign-windows-ui`, and the model for other UIs):
- Read the index files once at start and when a pack directory changes; no network.
- Resolve per device on `device.added`/`device.changed`; resolution is pure (same inputs → same entry).
- Pick the variant by theme (dark → `dark` else `light`) and scale (the smallest PNG at or above the display scale; SVG preferred when present).
- Rasterized results are cached in memory (LRU) and on disk under `%LOCALAPPDATA%\Lightsmith\cache\assets\`, keyed by entry id, role, theme, pixel size and the source file's hash; the cache can be deleted at any time.
- A missing or unreadable image falls back down the chain (entry → inherited → category → `other`); the page never shows a broken image.
- Pack files are data. They are parsed with the same subset rules (anything outside the SVG subset is not rendered) and are never executed.

### D10. First content
- Category art for every device kind: the sample's drawn shapes redrawn as token-coloured SVG (the sample is GPL-3.0-or-later project code, so this is the project's own art, re-licensed by its author as `CC0-1.0` for the catalog).
- Metadata-only entries (inheriting category art) for the owner's devices: MSI MAG X870E Tomahawk WiFi (four connectors with positions and the zone names `JAF`, `JARGB 1–3`), HyperX Cloud Alpha Wireless, SC900 Pro, Razer Seiren V3 Mini, and the graphics card matched on its `os` bus id (`os:10de:<pid>`). That id identifies the NVIDIA GPU model, not the board maker, so the entry is named for the GPU model unless the `os` GPU device can supply the board partner as `model` (checked in task 4.2). Display names are text; no vendor artwork.

## Risks / Trade-offs

- **SVG renderer differences** → the subset in D5 plus a render test of every built-in file in the WinUI app (task in `redesign-windows-ui`); PNG variants are the escape hatch.
- **Catalog and daemon disagree about zone names** → the UI ignores layout entries for zones the device does not have and uses the category layout for zones the entry does not cover; the checker cannot see drivers, so `docs/assets.md` says to copy zone names from `lightsmith info`.
- **Someone submits vendor art** → policy, `legal-review` label, soft word-list scan, easy removal.
- **Per-user packs are an untrusted-input surface** → strict parser limits (file sizes, counts, subset), no code, no network.
- **`model` strings vary by BIOS version** → matching is case-insensitive exact for now; `match` may list several strings.

## Implementation notes (decisions where the plan was silent)

- **Generic layout key:** a zone entry named `*` is the generic layout. It is used for every device zone the entry does not name. Every category must have one.
- **Category folder names** are the device kind wire names, including `fan_hub` and `led_strip`. Vendor and model folders stay `a-z0-9-`.
- **Validation:** typed serde structs with `deny_unknown_fields` and field paths from `serde_path_to_error`, rather than a JSON Schema engine (`jsonschema` pulls in about 70 crates, including an MIT-0 crate that `deny.toml` does not allow). `catalog.schema.json` remains the editor and documentation schema, and both forms reject unknown fields.
- **SVG subset additions:** `style="..."` attributes, `url(...)` to anything but `#id`, and DOCTYPE or entity declarations are rejected. Under `tint: theme`, a shape with no fill on itself or an ancestor is an error, because it would paint black.
- **Optional `$schema`** key in `device.json` and `pack.json`, for editor completion.
- **Index shape:** `{schema, generated_by, pack?, categories: {kind: id}, matches: [{bus, vid, pid, model?, entry}] (sorted), entries: [{id, path, kind, display_name, short_name?, vendor?, inherits?, match}] (sorted)}`.
- **Packs:** a folder with `pack.json` is checked as a pack. It needs no categories, and its entries may inherit built-in `categories/<kind>`.
- **Device entries** need at least one `match` key. Categories take none.
