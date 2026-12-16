# Proposal

> Status: the owner agreed on 2026-12-16 to packs written by an agent and to keeping the
> administrator step. Built the same day; not tried on a real device yet (task 4.1). What turned out
> different from the plan is in `design.md`, "As built".

## Why

A user installs Orlum, their keyboard does not light up, and they ask their agent to add it. Most
of what that needs exists: a device can be described in one TOML file, a user pack folder is read
at start, and every driver is gated. What is missing is the last step. Today it takes an
administrator to edit `config.toml` by hand, copy a file into `%ProgramData%\Orlum\protocols`
(a folder that does not exist yet), and restart the service, which interrupts every light. If the
pack is wrong, the way back is the same again.

The same steps stand before the far more common case: the driver is built in and only switched
off. That is true of 103 of the 104 built-in packs, which cover 563 device ids.

## What Changes

1. **Switch a driver on or off while Orlum runs.** `orlum driver enable|disable <name>` saves the
   choice and reopens only the devices it affects. No restart.
2. **Add a pack while Orlum runs, on trial first.** `orlum pack try <file>` loads it for ten
   minutes and writes nothing to disk. `orlum pack keep <id>` makes it permanent;
   `orlum pack remove <id>` or doing nothing takes it out again.
3. **Few checks, but firm ones.** A pack may not claim a device a verified driver handles and may
   not match a known bootloader id. A report that the device does not declare gives a warning.
   Experimental drivers are on by default and the app marks their devices (2026-12-17).
4. **Approval in the Windows app.** The app shows what the pack is for and what it sends, with
   Try, Keep and Remove. This comes second; the commands work without it.

`orlum dev pack check|list|show` move to `orlum pack`.

### Out of scope

- Drivers in Rust, WASM or any other code at run time. A pack is data, so it can be checked before
  it runs. Code in a LocalSystem service cannot.
- Downloading packs from the network, and a pack store.
- Writing to flash, firmware or EEPROM, which stays impossible in a pack.
- MCP tools that switch a driver on or load a pack. An agent uses the commands, and the user sees
  the administrator step.
