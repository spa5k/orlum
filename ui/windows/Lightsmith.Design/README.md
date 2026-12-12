# Lightsmith.Design — design reference (mock data)

This project is the **approved visual design** for the Lightsmith Windows app, built as
an interactive sample. It is a reference, not the product:

- Every value on screen is **mock data** held in `State.cs`. Nothing here talks to the
  Lightsmith service or to any hardware.
- It is not shipped, not installed by `lightsmithd install`, and not part of a release.
- Screenshots of all 12 pages, in light and dark, are in `screenshots/`
  (`01-home-…` to `12-settings-…`).

The real app is `ui/windows/Lightsmith.App`. It is rebuilt on this design by the
OpenSpec change `openspec/changes/redesign-windows-ui/`.

## Where this sample differs from the plan, the OpenSpec changes win

| In this sample | In the plan |
| --- | --- |
| Scene tiles on the Home page | Scenes are switched from a control at the bottom of the sidebar; Home has no scene tiles (`add-scenes`, `redesign-windows-ui`) |
| A number box to edit how many lights each strip has | Light counts are read-only in the app and changed with `lightsmith zone resize` from an administrator terminal (`add-zone-resize-cli`) |
| Device illustrations drawn in code (`Art.cs`) with hard-coded callout positions | All art, callouts, light positions and connector positions come from the device catalog in `assets/devices/` (`add-device-catalog-assets`) |
| Made-up readings, batteries and settings for every device | Only real data: sections without data are hidden, and a device Lightsmith cannot control yet says so (`add-device-capabilities`, `redesign-windows-ui`) |
| Automations, fan presets and fan curve editor, per-key colours and key remapping, "Test my mic", noise reduction, updates and diagnostics-sharing settings, a "Temperature" light effect | Not in the redesign; each waits for a later change that provides the data |
| No keyboard or screen-reader support for the custom controls | Keyboard navigation, Narrator support, high contrast, reduced motion and text scaling are required |

What does carry over unchanged: the look. Neutral surfaces, one ink-blue accent
(`#2F6BD9` light, `#7AA7F2` dark), centred grouped lists, monochrome device
illustrations, the sidebar grouping, and plain language for non-technical users.

Owner decisions: `docs/PLAN.md` §18d (2026-12-12).

## Running it

```pwsh
dotnet build ui/windows/Lightsmith.Design -c Release
ui\windows\Lightsmith.Design\bin\Release\net10.0-windows10.0.19041.0\win-x64\Lightsmith.Design.exe
```

`screenshots/capture.ps1` retakes the screenshots from that build.
