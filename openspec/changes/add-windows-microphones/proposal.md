# Proposal

## Why

The owner's Razer Seiren V3 Mini has no lighting, so Orlum didn't list it. It can be muted and has a volume, and both
are standard Windows sound controls that need no protocol work. The same is true for other USB microphones.

## What Changes

- The Windows app lists every USB microphone as a device of kind `microphone`.
- Its page has a switch (on or muted), the volume, and the existing "Test my microphone".
- Changes made elsewhere (Windows Settings, another app) show at once.
- The mute button of the Seiren V3 Mini works inside the microphone, but the microphone reports it over USB. The page
  shows it. For other microphones the page says that Orlum can't see such a mute.

### Out of scope

- The service, the command line and the MCP server: a microphone's volume belongs to the signed-in user's Windows
  session, which the service is not part of.
- Adding microphone controls to the page of a headset that the service lists.
- The microphone's own mute light: only its firmware controls it.

## Impact

- Affected specs: `windows-ui`.
- Affected code: `ui/windows/Orlum.App`, `ui/windows/Orlum.App.Core`, `ui/windows/Orlum.App.Tests`.
- No new dependency: Windows' Core Audio API is called directly.
