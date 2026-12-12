# Design

## Context

- **Visual reference:** `ui/windows/Lightsmith.Design` (code-built WinUI 3 pages over the mock `State.cs`; `screenshots/01-home-*.png` … `12-settings-*.png`). Where it differs from this change — scenes on Home, editable light counts, art drawn in code, mock readings, automations, fan curves — **this change wins** (see its README).
- **Existing app:** `ui/windows/Lightsmith.App` (WinUI 3, .NET 10, unpackaged, MVVM with CommunityToolkit, `ConnectionService`, `LightingStore`, `TrayService`, `ParamEditor`) and `Lightsmith.Client` (`add-windows-ui` design D3, D6).
- **Data sources:** MVP IPC (`openspec/config.yaml`), `profiles.set_meta` + previews (`add-scenes`), `properties.*` (`add-device-capabilities`), the catalog (`add-device-catalog-assets`), `devices.resize_zone` is CLI-only (`add-zone-resize-cli`).
- Owner decisions: docs/PLAN.md §18d #1–#3.

## Goals / Non-Goals

**Goals:** the approved look with real data; nothing on screen that is not true; usable by keyboard and screen reader; no per-device code in the app.

**Non-Goals:** new daemon capability; feature parity with the sample's mock features; pixel-identical reproduction of the sample.

## Decisions

### D1. Rebuild in place, keep the plumbing
Same project, assembly (`Lightsmith.UI`), single-instance key, tray GUID derivation and `Run` value, so installs and autostart survive the upgrade. Kept: `Lightsmith.Client`, `ConnectionService`, `LightingStore`, `TrayService`, `ParamEditor`, the Disconnected page, the 50 ms latest-wins colour throttle. Replaced: every page and the shell. The sample's layout helpers (`Ui.cs`: cards, grouped rows, segmented control) are ported as proper XAML controls with styles and automation peers; its `Art.cs` is **not** ported (art comes from the catalog) and its `State.cs` is not used at all.
*Alternative:* promote `Lightsmith.Design` to be the app. Rejected: it has no MVVM, no data layer, no accessibility, and is built around mock state.

### D2. Navigation is built from what is connected
| Sidebar item | Shown when | Notes |
| --- | --- | --- |
| Search box | always | D9 |
| Home | always | |
| **Devices** group: Mouse, Keyboard, Headset, Microphone, Graphics card, and one generic item per other connected kind ("Light strip", "Memory", …) | at least one device of that kind is in `devices.list` | Two devices of one kind → one item, with a device picker at the top of the page |
| **This PC** group: Cooling & lights | a `motherboard`, `cooler` or `fan_hub` device exists | |
| System health | a `system` device exists | |
| Lighting | at least one device with zones | |
| Scenes | always | |
| Footer: scene switcher | always (disabled while disconnected) | D3 |
| Footer: Add a device | always | also the Help page |
| Footer: Settings | always | |

The group headers disappear when their group is empty. A device that goes offline keeps its item (the page shows the offline state) until the daemon removes the device.
*Alternative:* always show all twelve pages with empty states. Rejected: a headset page on a PC with no headset is noise, and "hidden rather than mock" is the brief.

### D3. Scene switcher (sidebar footer)
A full-width button above "Add a device":
```
[icon]  Work                 ⌄
        ● ● ● ● ● ●   (preview dots)
```
- Shows the current scene (`active_profile`): icon, `display_name`, up to 8 preview dots. With no current scene: "Custom" and the live colours. With no scenes at all: "No scenes yet" and the flyout offers "Create starter scenes" and "Save current lighting as a scene…".
- Click, Enter or Space opens a flyout listing every scene (icon, name, dots, check mark on the current one), then a separator, "Save current as scene…" and "Manage scenes…" (navigates to the Scenes page). Choosing a scene calls `profiles.load`; the control shows progress and then the new scene; a `failed` device outcome shows an `InfoBar` on the current page.
- When the pane is collapsed to icons, the control shows only the scene icon with a tooltip; the flyout is the same.
- Keyboard: it is a tab stop in the footer; arrow keys move in the flyout; `Ctrl+Shift+S` opens it from anywhere. Narrator: "Scene, Work, button, collapsed. Press to switch scene."
- The tray menu lists the same scenes with the same names (it already loads profiles).
*Alternative:* a ComboBox. Rejected: cannot show icon + dots + actions, and clips in the compact pane.

### D4. Page-by-page data mapping

| Page (sample screenshot) | Section | Data source | When data is missing |
| --- | --- | --- | --- |
| **Home** (01) | Greeting and status line ("6 devices connected. Everything is working.") | `devices.list` statuses, `daemon.status.warnings`, `diagnostics.conflicts` | Problems are listed with a link to Add a device / Help |
| | Lights on/off switch | Off: `state.off` selector `all` after remembering each device's source and brightness from `state.get` in UI settings. On: reapply the remembered sources (`state.set_*`), or load the last scene | Switch disabled when no lighting device |
| | Your devices: one tile per device | Tile image and name from the catalog; connection and battery from `connection.*`, `battery.*`; lighting summary from `state.get` | No battery property → no battery pill. Status not `ok` → the daemon's hint |
| | ~~Scene tiles~~ | removed (owner change 1) | — |
| **Mouse** (02, 02b) | Picture with button callouts | Catalog hero + callouts bound to `buttons.<n>.action` | Callouts without a property are not drawn |
| | Buttons | `buttons.*` enum properties | Section hidden |
| | Pointer speed, smoothness | `pointer.dpi`, `pointer.polling_rate_hz` | Row hidden |
| | Battery, sleep | `battery.*`, `power.auto_off_minutes` | Row hidden |
| | Lighting | zones + `state.*` | Section hidden when the device has no zones |
| **Keyboard** (03) | Picture with live light preview | Catalog layout + `state.get` (D7) | Category layout |
| | Lighting (whole keyboard or a zone) | `state.*`, `zone:` selectors | — |
| | ~~Per-key colours, key remap, typing feedback~~ | no data source | Not shown (out of scope) |
| **Headset** (04, 04b) | Battery, connection | `battery.*`, `connection.*` | Hidden |
| | Hear my voice (sidetone) | `audio.sidetone`, `audio.sidetone_level` | Hidden |
| | Equalizer and presets | `audio.eq_preset`, `audio.eq.band<n>` | Hidden |
| | Microphone | `mic.gain`, `mic.mute` | Hidden |
| | Auto power-off | `power.auto_off_minutes` | Hidden |
| **Microphone** (05, 05b) | Volume, mute, monitoring | `mic.gain`, `mic.mute`, `mic.monitor` | Hidden |
| | ~~Test my mic, noise reduction~~ | no data source | Not shown |
| | Lighting | zones | Hidden |
| **Graphics card** (06, 06b) | Temperature, load, fans | `temp.gpu`, `load.gpu`, `fan.<n>.*` | Hidden |
| | Lighting | zones | Hidden ("Lightsmith can't control this card's lights yet") |
| | ~~"Rest when cool" fan stop~~ | no data source | Not shown |
| **Cooling & lights** (07, 07b, 07c) | Board picture with connectors | Catalog connectors bound to zones | Category board without connectors |
| | Light strips: name, connector, live preview, **count as text**, on/off | zones (`led_count`), `state.*` per `zone:` selector; friendly names from the catalog or UI settings | — |
| | "Wrong number of lights?" info link | static text + copy button for `lightsmith zone resize "<id>" "<zone>" <count>` | — |
| | Cooling tab: temperatures and fan readings | `temp.*`, `fan.<n>.rpm` on the board/system devices | **Tab hidden** when no such property exists (today's reality) |
| | ~~Fan presets and curve editor~~ | no fan control | Not shown |
| **System health** (08, 08b) | Temperatures, load, fans, 60 s charts | volatile `temp.*`, `load.*`, `fan.*` from `system` and `gpu` devices via `property.changed` | Each card appears only for a reading that exists; charts keep history in memory only |
| **Lighting** (09, 09b) | Master switch, sync, brightness | as Home switch; sync on = apply to selector `all`, off = per device | — |
| | Effect gallery | `effects.list` + `ParamEditor` from `ParamSpec`; hardware modes listed per device under "Built-in effects" | — |
| | All devices list | devices with zones + `state.get` | — |
| | ~~"Temperature" effect~~ | no such effect id | Not shown |
| **Scenes** (10) | Scene list: load, rename, icon, reorder, delete, save current | `profiles.*`, `profiles.set_meta`, previews | Without `scene_meta` capability: load/save/delete only |
| | Starter scenes | same sequence as `lightsmith scene starter` | Offered only when the list is empty |
| | ~~Automations~~ | later change | Not shown |
| **Add a device / Help** (11, 11b) | Look again | `devices.rescan` | — |
| | Connected but not controllable | devices with status `unsupported`/`access_denied`/`busy` and their hints | — |
| | Conflicts | `diagnostics.conflicts` | — |
| | "My device isn't listed" | steps and copyable `lightsmith support …` commands; link to `docs/device-support/README.md` | Docs link only if the support kit is not installed |
| **Settings** (12, 12b) | Theme, start with Windows, start minimised, close to tray | UI settings file; HKCU `Run` value | — |
| | Notifications: low battery, device disconnected | `battery.level`, `device.removed` | A toggle appears only if some device can trigger it |
| | Service & diagnostics | `daemon.status`, clients, last changes with attribution, warnings | — |
| | About | versions, licence, artwork credits (`ATTRIBUTION.md`) | — |
| | ~~Updates, share diagnostics~~ | no such feature | Not shown |

### D5. The "can't control this yet" rule
One shared decision function, unit-tested: for a device and a page, list the sections whose data exists. Then:
- some sections → show them, nothing else;
- none, device status `ok` → the page shows the picture, the name and a single card: "Lightsmith can see this device but can't control it yet." with "How to help add support" (Add a device / Help);
- device status not `ok` → the status and the daemon's hint.
There is no demo mode in the shipped app. `lightsmithd run --virtual` is how to see every section filled.

### D6. Generic section renderers, tailored where the design asks
Each property group has one section view (`BatterySection`, `PointerSection`, `ButtonsSection`, `AudioSection`, `MicrophoneSection`, `PowerSection`, `SensorsSection`, `FansSection`) that binds to `PropertySpec` + value: `bool` → `ToggleSwitch`, bounded `number` → `Slider` (or a segmented choice when `(max-min)/step ≤ 8`), `enum` → segmented control or `ComboBox`. Properties with unknown ids inside a known group render as generic rows; properties in an unknown group render in an "Other settings" section. Writes go through `properties.set` with the same latest-wins throttle as colour; rejected values snap back and show the daemon's hint. `persistence: device` rows carry the caption "Saved on the device".
*Alternative:* hand-built pages per device. Rejected: that is the per-device code this phase removes.

### D7. Art and live previews
`CatalogService` implements the resolution and caching contract of `add-device-catalog-assets` D9 (index load, match, fallback chain, theme/scale choice, disk cache). SVGs are token-substituted for the theme and rasterized with Win2D (`CanvasSvgDocument`); if Win2D proves unusable from an unpackaged .NET 10 app (spike, task 2.1), the fallback is PNG-only rendering with the catalog's PNG variants made mandatory for built-in entries.
*Spike result (task 2.1, 2026-12-13):* Win2D works. `Microsoft.Graphics.Win2D` 1.4.0 with Windows App SDK 2.7.2 in the unpackaged, self-contained .NET 10 app loads `CanvasSvgDocument`, draws token-substituted category SVGs into a `CanvasRenderTarget` and saves PNGs (first render about 80 ms, then a few ms; disk-cache hits about 3 ms). Every built-in category hero and tile renders in the light, dark and contrast palettes at 100 % and 200 % scale (checked on the developer page). The PNG-only fallback stays in `CatalogService` (`SvgEnabled = false`, used automatically if the SVG renderer throws) but is not needed, so PNG variants stay optional.
Previews are **approximations drawn by the app** from desired state: static colours directly; the five built-in effects by a small C# port of their maths driven by a 30 fps timer that stops when the window is hidden, the page is not visible, or reduced motion is on (then a still frame). Hardware modes show the mode's colours as a still. The preview is labelled "Preview" in its tooltip; it is not a read-back of the device.
*Alternative:* stream frames from the daemon. Rejected: no such notification exists; it would be a new IPC feature.

### D8. Live readings without draining batteries
The app names `property.changed` in `events.subscribe` only while the main window is visible, and re-subscribes without it when the window hides to the tray (the daemon stops polling when no subscriber asks; `add-device-capabilities` D5). While hidden, if low-battery notifications are on, the tray process does one `properties.get` for `battery.level` every 10 minutes.

### D9. Search
The index is built from the pages and sections that currently exist (D2, D5), each with a title, plain-language synonyms ("DPI" → Pointer speed, "sidetone" → Hear my voice, "RGB" → Lighting) and a target (page + section to scroll to and focus). Scenes and device names are included. Typing filters (substring, case-insensitive, max 7 results); Enter opens the first; "Nothing found" is not selectable. `Ctrl+E` or `Ctrl+F` focuses the box.

### D10. Theme and visual tokens
One resource dictionary with light, dark and high-contrast variants: accent `#2F6BD9` (light) / `#7AA7F2` (dark), neutral surfaces over Mica, card radius 8, page content centred with a 1000 px maximum width, type ramp from the sample. In high contrast every custom brush maps to a system colour and the accent is ignored. Theme setting: follow Windows (default), light, dark; applied without restart; stored in `%LOCALAPPDATA%\Lightsmith\ui\settings.json` with the other UI settings (close-to-tray, notifications, remembered lighting for the master switch, user zone names).

### D11. Accessibility (the sample has none of this)
- **Keyboard:** every action reachable without a mouse; logical tab order per page (title, tabs, sections top to bottom); arrow keys inside composite controls; visible focus rectangles on all custom controls; `F6` cycles sidebar / content; access keys on primary actions; no keyboard traps in flyouts.
- **Narrator / UI Automation:** custom controls get automation peers with the right pattern — segmented control: `SelectionItem` in a `Selection` container; scene switcher: `ExpandCollapse` + `Invoke`; device illustration: a group named after the device whose callouts are focusable `Invoke`/`Value` items ("Back side button, Forward"); light strip preview: image with a text alternative ("60 lights, soft white"); charts: a `Value` text alternative ("Processor 23 percent, last minute between 12 and 41"); EQ: ten named sliders with `RangeValue`. Live regions announce scene switches, errors and reconnection, not every sensor tick.
- **Visual:** text and essential icons meet 4.5:1 (accent on surfaces checked in both themes); state is never colour-only (status dots have text; the current scene has a check mark); 200 % text scaling and 960×640 minimum window without clipped controls; high contrast themes fully supported.
- **Motion:** page transitions, previews and chart animations stop when Windows "Animation effects" is off.
- **Verification:** Accessibility Insights FastPass on every page, plus a scripted Narrator walkthrough (tasks).

### D12. Feature detection and older daemons
On connect the app reads `daemon.hello` capabilities: without `properties` all property sections are absent (pages fall to D5); without `scene_meta` scene editing is limited; without `zone_resize` the info link text drops the command. The app never calls a method the daemon did not announce.

### D13. Tests
Owner deferred UI tests for `add-windows-ui`. This change adds a plain `Lightsmith.App.Tests` project for logic that is cheap to test and expensive to get wrong: catalog resolution (against the reference resolver's cases), the section decision function (D5), navigation building (D2), search, and DTO round-trips for the new wire shapes. No UI automation tests.

## Migration

| Today | After |
| --- | --- |
| Devices page (cards) | Home tiles + sidebar device pages |
| Device detail (zones, colour, modes, effect) | The device's page, Lighting section; hardware modes under "Built-in effects" |
| Effects page | Lighting page (effect gallery) |
| Profiles page | Scenes page + sidebar scene switcher |
| Status/Settings page | Settings (Service & diagnostics, About) |
| Disconnected page | unchanged (restyled) |
| Tray: profiles list | Tray: scenes list (same calls, display names) |

Order of work keeps the app runnable: new shell first with the old pages mounted behind a temporary "Classic" item, then pages replaced one by one, then the Classic item and old views deleted (last task group).

## Risks / Trade-offs

- **Most device pages will say "can't control this yet" on the owner's hardware** until drivers land → that is the honest state; virtual devices demonstrate the full pages; the Help page turns it into a call to action.
- **Win2D / SVG in an unpackaged app** → spike first; PNG fallback defined.
- **Approximate previews can disagree with the device** → labelled as previews; effect maths ported with tests against sample points from the Rust implementation.
- **Dynamic navigation moves items when devices come and go** → groups keep a fixed order (kind order from D2) so items do not reorder, only appear/disappear.
- **Accessibility of custom-drawn controls is easy to get wrong** → peers designed up front (D11), FastPass per page in the task list, not at the end.
- **Scope** → twelve pages; the task list is ordered so each group ends in a runnable app, and anything without a data source is cut rather than mocked.
