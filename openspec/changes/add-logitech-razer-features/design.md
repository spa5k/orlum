# Design

## D1. Settings are properties

No new IPC. A setting is a `PropertySpec` with access `read_write`, so the CLI, MCP and the app
show it without knowing the device.

## D2. Logitech: ask the device

HID++ 2.0 devices list their own features. `settings.rs` has one probe per feature; a device gets
the settings it answers for. No table of models, so devices released later work as well.

## D3. Where a value is kept

`daemon` unless the device's own command stores it. Orlum never writes a device's flash to keep a
setting that the daemon can send again after a reconnect. Razer pointer speed and the Huntsman V2
key response are `device`: that is the only form in which OpenRazer sends them.

## D4. A Logitech mouse on its own memory

It may accept a speed and ignore it. The driver reads the value back and fails with a hint, and
does not switch the source by itself: that would silently replace the user's onboard profile.

## D5. Razer: compare with a recording

Transaction ids and storage arguments differ per model and are easy to copy wrongly. OpenRazer's
functions are compiled with the USB calls replaced by a recorder; the packs are generated from the
recording and the tests compare every write with it.

## D6. Several collections on one interface

A pack that only knows the interface number opens the collection that declares its feature report.
