# Design

> Changed on 2026-12-17, after the first build: see "More devices first" below. It replaces
> what D3, D4 and the table say about failed writes, declared reports and drivers that are off.

## What happened before

"Add support for my keyboard", on an installed Orlum:

| Case | Today | Agent can do alone | User must do |
| --- | --- | --- | --- |
| Driver built in, switched off | `orlum devices` shows `unsupported` and the line to add | Find it, explain it | Edit `config.toml` as administrator, restart the service |
| No driver, known protocol | A user pack works | Write and check the pack | Create the folder, copy the file, edit `config.toml`, restart |
| No driver, unknown protocol | Support kit: record the vendor app, analyze, bundle | Guide, mark, analyze, draft the issue | Install USBPcap, record as administrator, review, send |
| Needs a handshake or encryption | Rust driver and a release | Draft it in a checkout | Wait for a release |

So the answer to "can an agent add a device at run time" is: yes for a fixed byte layout, with a
restart and three administrator steps; no for anything that needs code.

## D1. Reload without a restart

`HidBus` held `&'static [&'static dyn Detector]`, built once, and `GatedBus` a fixed
`DriverGate`. Both move behind an `RwLock` and gain one method that replaces them. The table is
leaked today, and a reload leaks one more small table; that is bounded by what a person does by
hand. Only packs that changed are rebuilt.

After the swap the engine compares, for every candidate, which detector claims it now with the one
that did before. Where that differs it calls the existing `remove_device` and lets the normal scan
open it again. Every other device keeps running, effects included.

## D2. Who may do it

`drivers.set`, `packs.try`, `packs.keep` and `packs.remove` follow `devices.resize_zone`: in
service mode the caller must be an elevated administrator, otherwise `permission_denied` with
reason `not_elevated`. The service writes `config.toml` and the pack file itself, so nobody edits
them by hand and the folder stays administrator-only. `packs.try` sends the pack's text over the
pipe, never a path, so the service does not read files a normal user controls.

The Windows administrator prompt is not proof of consent: it can be switched off, and then an
agent's elevated command runs without a question. This is why the checks in D4 do not depend on
it, and why the app's approval (D6) is worth having.

## D3. Trial first

Like a new screen resolution: it goes away unless someone says it works. A trial lives in memory
only. It ends after ten minutes, on `pack remove`, when the service stops, or when the device
reports three write errors in a row. A service that crashes during a trial starts without the
pack.

## D4. Checks before the first byte

In addition to today's rules (one matched interface, size and rate limits, test vectors):

- Every report the pack can send must be declared by the matched interface, with that id and that
  length. `HidInterface` already carries both. This stops most mistakes, and with them most harm.
- Refuse a `vid:pid` on the bootloader list of `orlum-support` (the list moves to
  `orlum-drivers`).
- Refuse a device that a verified driver claims. `packs.try` says which driver.
- Orlum logs the pack's id, its hash and who added it.

A device can still misread a well-formed report. No check in software removes that, so the words
the user sees say it: not tested on this device.

## D5. Sharing

A pack that was kept is already the file a maintainer needs. `orlum pack share <id>` drafts the
Driver report or pull request text with the file and its notes. It sends nothing by itself.

## D6. The app

"Add a device" gains a card for a pack on trial: the device, what will be sent in words, where the
bytes come from, the time left, Keep and Remove. The app is not elevated, so Keep starts the
command with the administrator prompt.

## Order

| Step | Gives | Size |
| --- | --- | --- |
| 1. `orlum driver enable\|disable` without a restart (D1, D2) | Every built-in experimental driver is one command away | Small: the engine has the parts |
| 2. `orlum pack try\|keep\|remove` (D3, D4) | An agent can add a device while Orlum runs | Medium |
| 3. `pack share` and the app's card (D5, D6) | Approval without a terminal, and packs that find their way back | Medium |

Recommendation: build step 1 and 2 together, then 3.

## Decisions

Made by the owner on 2026-12-16:

1. **An agent-written pack may run on a user's device**, with a trial and the checks in D4. The
   playbook forbade sending anything but recorded reports; a pack goes beyond that, because it
   sends the recorded layout with other colors.
2. **The administrator step stays.** It is the only barrier between any program the user runs and
   bytes sent to a device by LocalSystem.

Still a recommendation: a pack must name its source in `notes`. The text cannot be checked, so
Orlum shows it to the user without pretending to verify it.

## More devices first

Decided by the owner on 2026-12-17: support for many devices comes before caution, and nobody
should need a command line to see a device that Orlum knows.

- **Every experimental driver is on by default.** `[drivers] experimental` defaults to true, and so
  does `user_packs`. This includes graphics card, memory and motherboard bus, Corsair cooling
  controller and SDK bridge drivers. Sources that search the network or need another program (network
  lights, Hue, OpenRGB, SMBus) keep their own section in `config.toml`.
- **One exception: AMD's ADLX in the Windows service.** It crashed the service on real hardware
  (docs/protocols/amd-adlx.md), so there it needs `orlum driver enable adlx`.
- **The app and the CLI say so.** `DeviceSummary.experimental` marks such a device; the app shows
  "Experimental" on it and a note on its page.
- **The app can switch such a driver off and on** ("Experimental support" on the device's page), with
  the administrator prompt. A switched-off device keeps its name and its page, or nobody could
  switch it on again. Switching off a pack on trial ends the trial.
- **A verified driver comes first** for a device that several know, then one named in `enable`, then
  the untested ones. A driver named by a person is preferred over one that is on only by default.
- **An undeclared report is a warning**, not a refusal. Windows rejects most of them anyway, and
  the descriptor is not always right.
- **A pack takes over from an untested driver** that is on only by default.
- **A trial does not end after failed writes.** Ten minutes are enough.
- **A sister model's layout may be tried unchanged**, with the user's word.

What stays: no firmware, bootloader or save command, no invented bytes, the ten-minute trial, and
the administrator step.

## As built

Where the code differs from the plan above, and why:

- **The bootloader list is in `orlum-core`**, not `orlum-drivers`: `orlum-support` uses the drivers
  only on Windows, and it needs the list everywhere.
- **`drivers.list` and `packs.list` were added.** Without them neither an agent nor the app can
  show what is on.
- **Built-in packs come before user packs** in the table, so a kept pack cannot take over a device
  when a later version of Orlum supports it.
- **Some drivers still need a restart** for full effect: Hue, Govee, Elgato, Nanoleaf and the SDK
  bridges start background work from the configuration. `drivers.set` saves the choice and answers with the
  warning `restart_required`.
- **The app runs only the `orlum.exe` of its own installation** as administrator, never one from
  `PATH`, where any program could have put it. Without one it shows the command to copy.
- **Standalone mode has no trial** (`unsupported`): the process ends right after the command.

## Risks

- **A bad pack or an untested driver upsets a device.** A trial that ends by itself, no flash
  writes, `orlum driver disable`. Unplugging ends it in nearly every case.
- **A keyboard stops typing during a trial.** The trial ends without any input.
- **Reload races with a scan.** The swap happens under the existing `rescan_lock`.
