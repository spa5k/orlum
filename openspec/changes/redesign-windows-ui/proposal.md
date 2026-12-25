# Proposal

## Why

The first Windows app (`add-windows-ui`) is a lighting control panel for people who know what a selector and a hardware mode are: Devices, Effects, Profiles, Status. The owner has since approved a different product: a calm, plain-language device app in the spirit of Windows 11 Settings, built as the mock-data sample `ui/windows/Orlum.Design` (12 pages; screenshots in its `screenshots/` folder). This change rebuilds `ui/windows/Orlum.App` on that design, wired to real data, with the owner's three corrections (docs/PLAN.md §18d): scenes move from Home to the sidebar, art comes from the device catalog, and light counts are read-only.

## What Changes

- **New shell.** Sidebar with search, Home, a **Devices** group that lists only device kinds that are actually connected (Mouse, Keyboard, Headset, Microphone, Graphics card), a **This PC** group (Cooling & lights, System health), Lighting, Scenes, and a footer with **the scene switcher**, Add a device and Settings.
- **Scene switcher in the sidebar footer** (owner change 1): a compact control showing the current scene's icon, name and colour dots; it opens a flyout to switch scenes and a "Manage scenes…" link to the Scenes page. Home no longer has scene tiles.
- **Pages render from data, never from mock values.** Each page section maps to a data source (lighting state, `properties`, catalog metadata). A section whose data the device does not provide is hidden; a device page with nothing to show says **"Orlum can't control this device yet"** and points to the device-support flow. A page for a device kind that is not connected does not appear in the sidebar at all.
- **Catalog-driven art** (owner change 2): hero and tile images, button callouts, connector positions and live light previews all come from `add-device-catalog-assets`; the app contains no per-device drawing code.
- **Read-only light counts** (owner change 3): Cooling & lights lists each header with its count as text and an info link: *"Wrong number of lights? Run `orlum zone resize` from an administrator terminal"* with a copy button. No number box.
- **Lighting page**: all devices in one place, sync on/off, the effect gallery generated from `effects.list`, brightness.
- **Scenes page**: manage scenes (rename, icon, reorder, save current, delete, starter scenes). No automations section until `add-scene-automations`.
- **Add a device / Help**: rescan, what is connected but unsupported, conflicts (vendor software, Dynamic Lighting), troubleshooting, and how to request support for a device (links into `add-device-support-kit`).
- **Settings**: theme (Windows / light / dark), start with Windows, close to tray, notifications, About with artwork credits, and a **Service & diagnostics** section holding what the old Status page showed.
- **Visual system**: neutral surfaces, one ink-blue accent (`#2F6BD9` light, `#7AA7F2` dark), centred grouped lists, monochrome device illustrations.
- **Accessibility built in**, which the sample lacks: full keyboard navigation, Narrator names/roles/values for every custom control (segmented control, device illustration with callouts, key grid, EQ, scene switcher, charts), high contrast, reduced motion, text scaling.
- **Migration** from the current pages, keeping the pipe client, trust check, reconnect logic, tray, single instance and autostart behaviour.
- **`ui/windows/Orlum.Design`**, the sample the design was approved on, is deleted once the app has replaced it (2026-12-25).

### Out of scope

- New daemon features. Everything shown comes from `add-zone-resize-cli`, `add-scenes`, `add-device-capabilities`, `add-device-catalog-assets` or the MVP contract.
- Per-key colour painting and per-key remapping on the Keyboard page (needs a per-LED IPC method that does not exist; later change).
- Fan curves and fan presets (no fan control in the daemon yet). Cooling shows readings only, and only when they exist.
- Scene automations; microphone "Test my mic" recording and noise reduction (no data source; revisit after the audio-endpoint spike in `add-device-capabilities`).
- Editing light counts, zone friendly-name editing beyond what the catalog marks editable (stored locally in UI settings).
- MSIX packaging, signing, auto-update, the Dynamic Lighting ambient provider, localisation (strings are resource-based and English only), Linux/macOS UIs.
- Changes to `Lightsmith.Samples` and `Lightsmith.SamplesPro`.

## Capabilities

### New Capabilities
<!-- None. -->

### Modified Capabilities
- `windows-ui`: the shell, navigation and tray requirements change; the Devices, Device detail, Effects, Profiles and Status/Settings page requirements are removed and replaced by the pages of the approved design; requirements for the scene switcher, data-driven sections, catalog art, search, theme and accessibility are added. The pipe client, trust check and reconnect requirements are unchanged.

## Impact

- **`ui/windows/Orlum.App`:** new `Views/`, `ViewModels/`, `Controls/`; services for the catalog (`CatalogService`), properties (`PropertyStore`), search and settings; old pages deleted. Assembly name, single-instance key, tray identity and the `Run` value stay the same.
- **`ui/windows/Orlum.Client`:** typed methods and DTOs for `properties.*`, `profiles.set_meta`, the new device fields and `property.changed`; hello-capability checks.
- **New `ui/windows/Orlum.App.Tests`** (plain .NET test project) for non-visual logic.
- **Docs:** `README.md` screenshots and UI section; `docs/images/`.
- **Prerequisite:** `add-windows-ui` is archived first (its specs become the base this change modifies).
- **Dependencies:** `add-zone-resize-cli`, `add-scenes`, `add-device-capabilities`, `add-device-catalog-assets`. `add-device-support-kit` is optional: without it the Help page links to the docs instead of naming commands.
