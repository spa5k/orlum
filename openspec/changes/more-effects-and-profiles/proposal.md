# Proposal

## Why

Orlum has five effects and four starter scenes, so there is little to choose from. "Scene" is also the wrong word: it
is a saved setup you switch to, which other lighting apps, and Orlum's own files and protocol, call a profile.

## What Changes

- Thirteen new effects: colour fade, heartbeat, candle, fire, aurora, rain, twinkle, ripple, comet, scanner, stripes,
  colour wipe and confetti.
- Twenty ready-made profiles that use them. The app shows them as moving pictures; one click adds and switches.
- `orlum profile add` lists and adds them without touching a light.
- The app, the command line and the docs say "profile" everywhere. `orlum scene ...` keeps working.
- Five more icons: fire, water, star, leaf and cloud.

### Out of scope

- Effects that react to sound, the screen or key presses.
- Effects written by users.
- Renaming anything on the wire: the capability `scene_meta` and the icon id `scene` stay.

## Impact

- Affected specs: `effects`, `scenes`, `windows-ui`.
- Affected code: `orlum-effects`, `orlum-proto`, `orlum-client`, `orlum-engine`, `orlum-cli`, `orlum-mcp`,
  `ui/windows`, `skills/orlum`.
- Old clients keep working: every new field and method is an addition. An older app shows the standard icon for an
  icon it does not know.
