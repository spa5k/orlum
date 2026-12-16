# Design

## Context

The device pages are drawn from the service's device list and property descriptors. The page for kind `microphone`
already existed, but no driver offers `mic.mute` or `mic.gain` for a plain USB microphone.

## Decisions

- **The app, not the service.** `orlumd` runs as LocalSystem in session 0. Endpoint volume belongs to the user's session
  (`docs/PLAN.md` left this option open). The cost is that agents and the command line can't mute a microphone.
- **Local devices in the existing stores.** `LightingStore.SetLocalDevices` adds devices the service doesn't know, and
  `PropertyStore.Local` takes their writes. Lists, search, pages and the optimistic update with revert work unchanged.
- **Same identity as the service would give.** The id is `hid:<vid4>:<pid4>:<container ID>`, the service's form for a
  device without a serial number, so the catalog picture and name match.
- **Which microphones.** Active capture endpoints of form factor microphone, headset or handset whose device is on USB.
  Left out: the PC's own container (motherboard sockets), and any VID:PID that the service lists already.
- **Windows calls on the thread pool.** The Core Audio objects can't be handed to the UI thread. Our own changes carry a
  context GUID and are not echoed, so a slider doesn't move while it is dragged.
- **The microphone's own button.** Windows isn't told when the Seiren V3 Mini is muted by a tap. Four taps on the real
  device gave the HID input report `05 11 01` (muted) and `05 11 00` (not muted) on its consumer-control collection
  (`000c/0001`), without any command from us. The app reads that collection passively. The microphone doesn't answer
  GET_REPORT for report 5, so the state is unknown until the first tap, and the page says so instead of guessing.
- **Nothing listens.** Reading and setting the volume doesn't open the microphone. Only "Test my microphone" does.

## Risks

- The device behind an endpoint is read from a property key without a public name
  (`{b3f8fa53-0004-438e-9003-51a46e139bfc},2`). If Windows stops filling it, microphones are no longer listed.
