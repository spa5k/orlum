# Proposal

## Why

The owner does not like how the Windows app looks and asked for a copy of the Windows 11 Settings app, with device
pages that don't all look the same and only what is needed on each page. A review of every screen rated them 3 to 7 out
of 10: rows that don't line up, a fixed accent colour, facts shown three times, the same colour and brightness
controls in several places, technical words, and one page layout for every device.

## What Changes

- **Windows Settings look.** One column of cards, each setting its own card, details in expanders, breadcrumb titles,
  the search box at the top of the sidebar, and the user's own Windows accent colour. Rows are the Windows Community
  Toolkit's `SettingsCard` and `SettingsExpander` (MIT).
- **Shorter sidebar.** Home, Devices, Lighting, Scenes, System, and Settings at the bottom. Devices is a list that
  opens each device's page; there is no item per device kind, no "Cooling & lights" page (the motherboard has its own
  device page) and no scene switcher in the sidebar (Home, Scenes, the tray and Ctrl+Shift+S switch scenes).
- **Device pages made for the device.** A mouse leads with its buttons and pointer speed, a keyboard with painting keys,
  a headset and microphone with sound, a graphics card with its readings, a motherboard with its light connectors,
  memory with all sticks together, a light strip with its live colours.
- **One lighting editor** used on every page, with plain words for effects and their settings. A choice applies at once.
- **Each fact once, and no technical details** outside "About this device" and Settings › Service & diagnostics.

### Out of scope

- Changes to the service, its IPC methods or its properties.
- Changing light counts in the app (they stay read-only, see `add-zone-resize-cli`).

## Impact

- Affected specs: `windows-ui` (builds on `redesign-windows-ui`, which is not archived yet).
- Affected code: `ui/windows/Orlum.App`, `ui/windows/Orlum.App.Core`, `ui/windows/Orlum.App.Tests`.
- New dependency: `CommunityToolkit.WinUI.Controls.SettingsControls` (MIT).
