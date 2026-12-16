# Design

## Context

An effect is a pure function of time and light positions (`orlum-effects`). The app draws its previews with a copy of
that maths in C#, because it draws pictures of devices and tiles the service knows nothing about.

## Decisions

- **D1: Effects have no state and no random numbers.** "Random" lights come from a hash of the light's position and the
  cycle number (`builtin/pattern.rs`), so the same time gives the same picture in the service, in the app and in tests.
- **D2: One fixture ties both copies together.** `crates/orlum-effects/testdata/frames.json` holds rendered frames of
  every effect. A Rust test and a C# test both check against it, within one step of 255 on the C# side.
- **D3: No effect can flash.** Flashing more than three times a second can trigger seizures. A test renders every effect at
  its fastest setting in black and white and counts the changes of each light. That is why `rain` cannot go below one
  second per drop.
- **D4: Ready-made profiles live in the service** (`persist/ready_made.rs`), as one source and brightness for all lights.
  Adding one writes a profile file for the lights connected now and never applies it. The old `scene starter` applied
  each scene to the hardware to save it, which made the lights jump and could not always put them back.
- **D5: `profiles.add` checks every name before it writes,** and skips profiles the user has, unless told to overwrite.
- **D6: "Profile" for people, old names on the wire.** `scene` stays as a CLI alias, as the capability `scene_meta` and as
  the id of the standard icon. Renaming those would break older apps for no gain.
- **D7: Moving tiles come from `preview.look`.** The service adds the source to a profile's preview when every lit device
  has the same one. Profiles with a different look per device keep their still colours. The pictures stand still when
  Windows animation effects are off.
- **D8: The effect list has groups** (Simple, Nature, Moving), because 18 names in one list are hard to scan. An effect with
  colours of its own (fire, aurora) starts with them instead of the colour used before.

## Risks

- **Two copies of the maths.** D2 catches a difference; an effect the app does not know is drawn as still colours.
- **A light connected later is not in a ready-made profile.** The same holds for saved ones. Adding it again with
  `--force` fixes it.
