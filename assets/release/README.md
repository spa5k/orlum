# Release pictures

Pictures for the release page, link previews and posts. The app shown is the real one, running on
demo devices; the device art and the logo are Orlum's own.
Each picture has its own colour, set at the top of `src/cards.html`.

| File | Size | Use |
| --- | --- | --- |
| `github-social-preview.png` | 1280×640 | GitHub: Settings → General → Social preview (upload by hand, there is no API for it) |
| `og-image.png` | 1200×630 | `og:image` of a website or post |
| `release-hero.png` | 1600×900 | Top of the README and the release notes |
| `card-keyboard.png`, `card-profiles.png`, `card-devices.png`, `card-themes.png`, `card-agents.png` | 1600×900 | One feature each, for posts and the release page |
| `shots/` | 1264 wide | Plain screenshots, dark and light |

## Make them again

With Orlum installed, from this folder:

```pwsh
$d = "$env:TEMP\orlum-shots"
.\demo.ps1 -DataDir $d                    # an isolated Orlum on demo devices; add -Theme light for the light set
.\capture.ps1 -DataDir $d                 # shots\*.png; add -Suffix '-light' for the light set
.\demo.ps1 -DataDir $d -Stop
.\render.ps1                              # the pictures, from src\cards.html
```

- Wait two minutes between `demo.ps1` and `capture.ps1`, so the chart on System has something to show.
- Home, Devices and the headset page list the microphones of the PC you run this on. Check the shots for
  names that should not be public.
- The font is Bricolage Grotesque (SIL Open Font License, `../brand/orlum/LICENSES/`).
