# Design

## D1. Selector shape

`led:<device-id>/<zone>/<led-name>`. The device id never contains `/`. The zone and the
light name are selector values: unquoted they run to the next `/` (zone) or to the end
(light); quoted they follow the usual rules (`\"` and `\\` escapes). Names such as
`Numpad /` or `,` must be quoted: `led:<id>/Keys/"Numpad /"`. Lights match by name,
case-insensitively, within the named zone. Light names are the device's own (`devices.get`
lists them); there is no key-name normalisation in the daemon.

## D2. Engine semantics

`Target` gains a set of device-wide light indices beside its zone set. A `led:` term
makes the target partial (like `zone:`), so `set_mode`, `set_effect`, `off` and
`profiles.save` reject it with the existing "whole devices" error, reworded to mention
lights. `state.set_color` starts from the current static colours (black when the device
is not showing static colours, as for zones), fills the named zones, then the named
lights. An earlier whole-device term in the same request wins, as it does for zones.

## D3. Painting from the UI

When the keyboard is not showing static colours, the first paint first sets the whole
keyboard to its current base colour (the effect's `color` parameter, else warm white) so
the other keys do not go dark, then sets the selected lights. Each paint is one
`state.set_color` with one `led:` term per selected key.

## D4. Form factor from key names

The app normalises light names (`Key: Left Control` → `left ctrl`, `Number Pad 7` →
`numpad 7`, …) and picks: numpad and Print Screen → full; numpad only → 96 %;
Insert → TKL; F1 → 75 %; arrows → 65 %; otherwise 60 %. Fewer than 30 recognised keys →
the catalog picture as before. Keys the layout draws but the device does not report are
shown unlit and cannot be selected.
