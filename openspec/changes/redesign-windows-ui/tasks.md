# Tasks

Prerequisites: `add-windows-ui` archived; `add-zone-resize-cli`, `add-scenes`, `add-device-capabilities` and `add-device-catalog-assets` applied. Develop against `lightsmithd run --virtual` with `LIGHTSMITH_INSTANCE=dev`. Visual reference: `ui/windows/Lightsmith.Design` (its README lists where this change overrides it).

## 1. Foundations

- [x] 1.1 Archive `add-windows-ui` (`openspec archive add-windows-ui`) so `openspec/specs/windows-ui/spec.md` exists, then re-run `openspec validate redesign-windows-ui --strict`. Verify that every MODIFIED and REMOVED requirement name matches the base spec.
- [x] 1.2 Extend `Lightsmith.Client`: DTOs and typed methods for `properties.get/set`, `property.changed`, `profiles.set_meta`, the new device fields (`model`, `firmware_version`, `properties`) and profile summary fields; expose hello capabilities; allow re-subscribing with a different event list. Verify with a console smoke run against the virtual daemon.
- [ ] 1.3 Create `Lightsmith.App.Tests` (plain .NET test project in the solution) and add DTO round-trip tests for the shapes in 1.2. Verify `dotnet test ui/windows/Lightsmith.sln` passes.
- [x] 1.4 Add `SettingsService` (`%LOCALAPPDATA%\Lightsmith\ui\settings.json`: theme, tray, notifications, remembered lighting, user zone names; defaults on parse failure). Verify with unit tests, including a corrupt file. (tests deferred per owner)

## 2. Catalog and art

- [x] 2.1 Spike: render a token-coloured catalog SVG with Win2D (`CanvasSvgDocument`) in the unpackaged .NET 10 app, in light and dark theme, at 100 % and 200 % scale. If it does not work, record the finding in design D7 and switch the plan to PNG-only (and add the PNG requirement to the built-in catalog). Verify with a test page showing every built-in category image.
- [x] 2.2 Implement `CatalogService`: load indexes from the three roots, match and fallback chain, theme/scale variant choice, SVG subset guard, in-memory LRU and the disk cache. Verify with unit tests mirroring `lightsmith dev catalog resolve` cases, a broken pack, and a deleted cache. (tests deferred per owner)
- [x] 2.3 Build the `DeviceArt` control: image, callouts with leader lines bound to values, connectors, and the preview layer over `points`/`path`/`area` layouts. Include its automation peer (group + focusable callouts) and keyboard navigation from the start. Verify with the virtual mouse and the motherboard entry, with Narrator and Accessibility Insights. (UI Automation tree and keyboard checked by script against the developer page; callout values were sample values until `properties.*` reach the client; the Narrator and Accessibility Insights pass is part of 6.1/6.2)
- [ ] 2.4 Port the preview maths for `static`, `breathing`, `spectrum-cycle`, `rainbow-wave`, `gradient` to C#; 30 fps timer that stops when hidden, off-page or reduced motion is on. Verify with unit tests against sample points taken from the Rust effects. (maths and animation predicate done; UI timer in visual pass; tests deferred per owner) (maths done in `EffectPreview`; the 30 fps timer remains)

## 3. Shell

- [x] 3.1 Add the theme resources (light, dark, high contrast; accent `#2F6BD9` / `#7AA7F2`), type ramp and shared controls ported from the sample's `Ui.cs` as XAML controls with peers: card, grouped row, section header, segmented control, status pill. Verify contrast for accent-on-surface in both themes and that high contrast uses system colours. (contrast figures are in `Styles/Theme.xaml`; every high-contrast brush maps to a system colour; not yet checked with a contrast theme switched on, see 6.1)
- [ ] 3.2 Build the new `MainWindow` shell: sidebar with search box, groups, footer; navigation built from `LightingStore` devices per design D2 (fixed order, live add/remove); old pages temporarily reachable under a "Classic" item. Verify by plugging virtual devices in and out (daemon restart with different `--virtual` sets) and with navigation unit tests.
- [ ] 3.3 Build the sidebar scene switcher (design D3): current scene / Custom / No scenes, flyout list, save-current, manage link, collapsed-pane mode, `Ctrl+Shift+S`, automation peer, live-region announcement on switch. Verify each scenario of the "Sidebar scene switcher" requirement and with Narrator.
- [x] 3.4 Implement capability detection from `daemon.hello` and gate features on it. Verify against a daemon built without the phase 2 capabilities (or a stub) that no phase 2 method is called.
- [x] 3.5 Implement `PropertyStore` (descriptors, values, `property.changed`, latest-wins write throttle, revert on rejection) and the visibility-driven subscription (design D8). Verify with the virtual headset and by checking with `lightsmith watch` on a second client that polling stops when the window hides.
- [ ] 3.6 Implement the section decision function (design D5) and the shared "can't control this yet" and status/hint views. Verify with unit tests for: no data, partial data, not-`ok` status. (decision function done; shared XAML views in visual pass; tests deferred per owner) (decision function done in `DeviceSectionPlanner`; the shared views remain)

## 4. Pages

- [ ] 4.1 Home: greeting and status line, master lights switch with remember/restore, device tiles from the catalog. Verify the four Home scenarios.
- [ ] 4.2 Property section views (battery, connection, pointer, buttons, audio incl. EQ, microphone, power, sensors, fans, generic "Other settings") rendering from `PropertySpec`, each with automation peers. Verify every control type against the virtual mouse and headset, including a rejected button change.
- [ ] 4.3 Lighting section (colour, brightness, effect, built-in effects, off; device or zone) reusing `ParamEditor` and the colour throttle. Verify against a virtual device with hardware modes.
- [ ] 4.4 Device pages for Mouse, Keyboard, Headset, Microphone, Graphics card and the generic kind page, composed from 2.3, 4.2 and 4.3, with the device picker for multiple devices of a kind. Verify each against virtual devices and against the owner's real devices (expect the "can't control this yet" state for most; record what each shows).
- [ ] 4.5 Cooling & lights: board picture with connectors, strip list with read-only counts, per-strip on/off, the "Wrong number of lights?" info link with the copyable command, Cooling tab only when readings exist. Verify on the owner's board that no count control exists, that a CLI resize updates the page live, and the copied command runs.
- [ ] 4.6 System health: reading cards with 60 s in-memory charts and text alternatives. Verify with the real `system` and `gpu` devices and that cards appear only for existing readings.
- [ ] 4.7 Lighting page: master switch, sync, brightness, effect gallery, device list with skipped-device notes. Verify the three Lighting scenarios.
- [ ] 4.8 Scenes page: list with previews, switch, save, update with confirmation, rename, icon, reorder (drag and Alt+Up/Down), delete with confirmation, starter scenes on empty. Verify each scenario and that the sidebar and tray follow.
- [ ] 4.9 Add a device / Help: look again, uncontrollable devices with hints, conflicts, "My device isn't listed" with commands when `lightsmith support` exists, else the guide link. Verify with OpenRGB running and with an unsupported HID device present.
- [ ] 4.10 Settings: theme, start with Windows, tray, conditional notifications, Service & diagnostics, About with artwork credits. Verify the Settings scenarios, including that only the app's own `Run` value changes.
- [ ] 4.11 Search: index from live navigation and sections with synonyms, results that scroll and focus, `Ctrl+E`/`Ctrl+F`. Verify with search unit tests and the three Search scenarios.

## 5. Tray and notifications

- [ ] 5.1 Update the tray menu to scenes (display names, current checked) and "Turn all lights off"; honour "Keep running in the tray". Verify each menu item.
- [ ] 5.2 Low-battery and device-disconnected notifications with the hidden-window battery check (10 minutes) and hysteresis. Verify with the virtual mouse's battery property.

## 6. Accessibility pass

- [ ] 6.1 Run Accessibility Insights FastPass on every page in light, dark and one contrast theme; fix all failures. Record the result per page in the PR description.
- [ ] 6.2 Scripted Narrator walkthrough: switch a scene, change a colour, remap a virtual mouse button, read a chart, reorder scenes, all by keyboard only. Fix anything unreadable or unreachable.
- [ ] 6.3 Check 200 % text scaling, the 960×640 minimum size, and "Animation effects" off on every page. Fix clipping and stray animations.

## 7. Cleanup, docs and release

- [ ] 7.1 Remove the "Classic" item and the old Devices, Device detail, Effects, Profiles and Status pages, view models and unused styles. Verify the solution builds with no warnings about unused XAML and the app starts.
- [ ] 7.2 Confirm the upgrade path: same single-instance key, tray identity and `Run` value; first run with an old install shows existing profiles as scenes. Verify by upgrading a published build over the current one.
- [ ] 7.3 Retake the screenshots under `docs/images/` and update the UI section of `README.md` (pages, scene switcher, how light counts are changed). Verify the commands as written.
- [ ] 7.4 Confirm the release workflow still publishes the app with `assets\devices\` beside it and that `dotnet test` runs in CI. Verify by reading the workflow and a local `dotnet publish`.
