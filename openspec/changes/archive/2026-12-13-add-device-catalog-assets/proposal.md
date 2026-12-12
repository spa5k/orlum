# Proposal

## Why

Every illustration in the approved design sample is drawn in C# (`ui/windows/Lightsmith.Design/Art.cs`): the mouse with its button callouts, the motherboard with its four connector dots, the keyboard, headset, microphone and graphics card. That was right for a mock, and wrong for a product: a new device would need new drawing code, and real product art could never be dropped in. The owner decided (docs/PLAN.md §18d #2) that images must be ready for real assets later, with the UI rendering everything from metadata.

## What Changes

- **A device catalog** in the repository at `assets/devices/`: one folder per device model with a `device.json` and its art, matched to live devices by bus, VID, PID and (where needed) a model string.
- **What an entry describes:** display name and short name, vendor, category (device kind), image sets (hero and tile; light and dark variants; SVG and/or PNG at 1x/2x/4x), **callout anchors** for buttons in normalized coordinates, **zone and LED positions** for live previews, **connector positions** for motherboards, friendly zone names, and a licence block.
- **Generic per-category fallbacks** (`assets/devices/categories/<kind>/`) so a device with no entry still gets a clean monochrome illustration and sensible layout. The first set of fallbacks is the sample's drawn-in-code art redrawn as SVG.
- **Entries for the owner's hardware** using category art plus real metadata (names, connector positions for the MAG X870E Tomahawk, zone names), so the redesigned pages show correct labels from day one.
- **A stable `model` field** on device records (driver-supplied, e.g. the board name), because every MSI board shares `0db0:0076`.
- **An asset licensing policy** and a generated `ATTRIBUTION.md`: original art only, under CC0-1.0, CC-BY-4.0, CC-BY-SA-4.0 or GPL-3.0-or-later; no vendor press images, renders, photos, logos or trademarks.
- **A validation tool and CI check:** `lightsmith dev catalog check` (schema, references, coordinates, SVG safety subset, sizes, licence, duplicate matches) and `lightsmith dev catalog index` (builds `catalog.index.json` and `ATTRIBUTION.md`); CI fails when either is stale.
- **Resolution and caching rules for the UI:** lookup order across the built-in catalog and optional asset packs, fallback chain, theme and scale selection, on-disk raster cache.
- **Asset packs** as a folder format now (per-machine and per-user pack directories); downloading packs is a later change.
- **Docs:** `docs/assets.md` — how to add a device, the coordinate system, the art rules and the licence policy.

### Out of scope

- Commissioning or drawing real product art. This change makes it droppable; it ships only generic category art.
- Downloadable or auto-updating asset packs, a pack index or signing (later change; the folder format is defined so nothing has to move).
- Any change to how the daemon detects or names devices beyond the optional `model` field. The catalog is presentation metadata; the daemon stays the source of truth for what a device *is* and *can do*.
- The WinUI controls that draw the art, callouts and previews (`redesign-windows-ui`).
- A canvas/room layout of devices relative to each other.
- 3D models, animation, photos.

## Capabilities

### New Capabilities
- `device-catalog`: the catalog format and matching rules, fallbacks, the `model` device field, asset licensing policy, validation tooling and CI check, asset packs, and the resolution and caching contract UIs follow.

### Modified Capabilities
<!-- None. device-model (mvp-01) gains one optional field through the new capability. -->

## Impact

- **New tree `assets/devices/`** with `catalog.schema.json`, `categories/`, vendor folders, generated `catalog.index.json` and `ATTRIBUTION.md`.
- **`lightsmith-core` / drivers:** optional `model` on `DeviceInfo`; `msi_mysticlight` sets it to the board product string.
- **`lightsmith-cli`:** hidden `dev catalog check|index` commands (pure Rust, portable; JSON Schema validation and a small XML scan; candidate crates `jsonschema`, `roxmltree`, both MIT/Apache-2.0).
- **CI:** a catalog job on Linux; `lightsmithd install` and the release zip gain `ui\assets\devices\`.
- **Docs:** `docs/assets.md`; `README.md` credits line pointing at `ATTRIBUTION.md`.
- **Dependencies:** after `add-device-capabilities` (it adds the `microphone` and `system` kinds that need fallbacks, and the property ids callouts bind to). `redesign-windows-ui` depends on this change.
