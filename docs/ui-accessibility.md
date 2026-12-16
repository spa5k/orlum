# Windows app accessibility pass

Results of tasks 6.1–6.3 of `openspec/changes/redesign-windows-ui`, run on 2026-12-13 against a
`orlumd run --virtual` dev daemon (own `ORLUM_INSTANCE` and temporary `ORLUM_HOME`, virtual
devices only), Windows 11 at 100 % display scale, with the theme switched in the app's own **Settings → Theme**.
Windows contrast themes, text scaling, "Animation effects" and Narrator were not touched; they are listed under
[Owner checks still open](#owner-checks-still-open). The pages have changed since; "scene" is what the app now calls
a profile.

## Automated checks (FastPass rules)

FastPass's automated checks are the Axe.Windows rules. They were run with `AxeWindowsCLI` 2.4.2
(`--processid <app>`), once per page and theme, after the fixes below. "960×640" means every page was
resized to the minimum window, screenshotted top to bottom (scrolled at 25/50/75/100 %) in both themes and
checked by eye for clipped, overlapping or unreachable content.

| Page | Light | Dark | 960×640 |
| --- | --- | --- | --- |
| Home | 0 | 0 | OK |
| Mouse | 10 (see note) | 10 (see note) | OK |
| Keyboard | 0 | 0 | OK |
| Headset | 0 | 0 | OK |
| Memory | 0 | 0 | OK |
| Light strip | 0 | 0 | OK |
| Cooling & lights (developer item, virtual strip) | 0 | 0 | OK (top of page only) |
| System health | 0 | 0 | OK |
| Lighting | 0 | 0 | OK |
| Scenes | 0 | 0 | OK |
| Add a device | 0 | 0 | OK |
| Settings | 0 | 0 | OK |
| Scene switcher flyout open | 0 | 0 | n/a |

No virtual microphone or graphics card exists, so those pages were not scanned.

**Note on Mouse (not fixed, heuristic false positive).** The 10 results are the five button callouts on the
mouse picture (`DeviceArtLabel`), each hit by `NameExcludesControlType` and
`NameExcludesLocalizedControlType`: the name is "Left button, Click" and the role is Button. Here "Left button"
is the mouse button's own name from the device, not the role, and the spec asks Narrator to read the button's
label and action ("Back side button, Forward"). Renaming the label, or giving the callout a role other than
Button, would make it worse for screen reader users, so it stays as it is.

## Keyboard and UI Automation walkthrough (6.2, scripted, no Narrator)

A throwaway FlaUI (UIA3) script drove the app by keyboard only and logged every focused element:

- **Switch a scene:** Ctrl+Shift+S opens the list with the current scene focused; arrow keys move; Enter loads
  it, focus returns to the switcher ("Scene, Evening", Button, ExpandCollapse) and one UIA notification
  "Scene Evening is on" is raised.
- **Change a colour:** on Lighting, Tab through the switches, style tiles and effect settings; on the Light
  strip page, Tab to the colour swatches and press Enter on "Red": the strip is set to `#ff0000` (checked with
  `orlum state`).
- **Remap a mouse button:** F6 to the page, Tab to "Back side button" (ComboBox), Alt+Down, Down, Enter: the
  daemon reports `buttons.4.action = Forward`. A rejected change (Left button) reverts and is announced
  ("Couldn't change Left button. …").
- **Read a chart:** charts are tab stops named "Processor load chart" with the Value "Processor load,
  36 percent now, between 7 and 37 percent in the last minute". No announcement was raised while readings
  updated.
- **Reorder scenes:** focus a scene, Alt+Up / Alt+Down: it moves, keeps focus, and "Gaming moved to position
  2 of 4" is announced.

Every element on these paths had a non-empty name, a fitting control type and was reachable by keyboard.

## Fixes made

| Problem | Fix |
| --- | --- |
| Screen reader announcements were never raised: `Announce` used `RootGrid`'s peer, and a Grid has none. Scene switches, reorders, errors and reconnection were silent. | `MainWindow.Announce` raises the notification from the focused element, else the navigation view. |
| Enter on a scene in the switcher fired ItemClick and SelectionChanged: the scene was loaded and announced twice. | `SceneSwitcher` ignores a second switch to the scene that is already loading. |
| The light preview on device pictures was named "Preview: …" with control type "preview" (`NameExcludesLocalizedControlType`, every device page). | `DeviceArt` preview keeps the Image control type. |
| With the app theme different from Windows' app mode, code-built text used the wrong theme's brush: page subtitles, scene descriptions and the switcher's "Scene" caption were near-white on white in Light. | New `ThemeBrushes.Bind` (follows the element's theme live) in `PageScaffold`, `SceneSwitcher`, `LedStripPreview`, `HomePage`, `LightingPage`, `ScenesPage`, `LightingSection`; scene rows and gallery tiles use new XAML styles with ThemeResources (`Styles/Controls.xaml`). |
| On windows wider than about 1260 px, Mouse, Scenes and System health slid right and were clipped (a Stretch column capped by MaxWidth was centred by its smaller desired width). | `PageScaffold` gives the column an explicit width, centred. |
| Page transitions on Back, and the busy spinners in the scene switcher, on Scenes and on the "Connecting" page, ignored Windows "Animation effects". | `NavigationService` uses no transition when animations are off; those spinners are not shown then (the controls are disabled or the title says what is happening). Previews, charts, Add a device and Settings already followed the setting. |

## Owner checks still open

These need Windows settings or Narrator, which this pass did not change. Each takes a few minutes; undo the
setting afterwards.

1. **Contrast theme (6.1).** Settings → Accessibility → Contrast themes → pick "Night sky" → Apply. Open
   Orlum, then Accessibility Insights for Windows → FastPass → select the Orlum window → run the
   automated checks on each page in the table above. Expect only the Mouse note. Also look that text, borders,
   focus rectangles, the scene switcher and the device pictures use the theme's colours. Set Contrast themes
   back to "None".
2. **Narrator listen-through (6.2).** Ctrl+Win+Enter starts Narrator. Repeat the walkthrough above: Ctrl+Shift+S,
   arrows, Enter (expect "Scene … is on"); a colour on Lighting; the Back side button on Mouse; Tab to the
   processor load chart on System health; Alt+Up on Scenes (expect "… moved to position …"). Check nothing is
   read twice and sensor updates stay quiet. Ctrl+Win+Enter stops Narrator.
3. **200 % text (6.3).** Settings → Accessibility → Text size → 200 % → Apply. Open each page at the smallest
   window size: no label cut off, everything reachable by scrolling. Set it back to 100 %.
4. **Animation effects off (6.3).** Settings → Accessibility → Visual effects → Animation effects → Off. Check
   that previews on device pages and Lighting stand still, pages change without sliding in, and no spinner turns
   (Add a device → Look again, Settings → Refresh, switching a scene). Turn it back on.
