# Spec Delta

## Purpose

Replaces the first Windows app's lighting-panel pages with the approved device-app
design: plain-language pages per device, scenes in the sidebar, art and layouts from the
device catalog, and only real data on screen.

## MODIFIED Requirements

### Requirement: Shell
The main window SHALL use a Mica backdrop and a left navigation pane with, in order: a
search box; Home; a Devices group with one item per connected device kind; a This PC
group (Cooling & lights, System health); Lighting; Scenes; and a footer with the scene
switcher, Add a device and Settings. The window SHALL follow the system theme unless the
user chose one in Settings.

#### Scenario: Device kinds in the sidebar
- **WHEN** devices of kind mouse, keyboard, headset, microphone or gpu are connected
- **THEN** the Devices group shows Mouse, Keyboard, Headset, Microphone and Graphics card items for them, and one generic item for each other connected kind

#### Scenario: Theme switch
- **WHEN** Windows switches between light and dark mode and the app's theme setting is "Use Windows setting"
- **THEN** the app follows without restart

#### Scenario: Sidebar order
- **WHEN** a mouse, a headset, a motherboard and a `system` device are connected
- **THEN** the sidebar lists Home, Mouse, Headset, Cooling & lights, System health, Lighting and Scenes in that order, with the scene switcher, Add a device and Settings in the footer

### Requirement: Tray icon
The app SHALL show a tray icon with a menu offering Open, the list of scenes (each shown
by its display name, the current one checked, loaded on click with `profiles.load`),
Turn all lights off (`state.off` with selector `all`) and Exit. Closing the main window
SHALL hide it to the tray when "Keep running in the tray" is on and quit otherwise. A
second launch SHALL activate the running instance. Started with `--tray`, the app SHALL
start hidden.

#### Scenario: Close to tray
- **WHEN** the user closes the main window with "Keep running in the tray" on
- **THEN** the app keeps running in the tray and Open restores the window

#### Scenario: Quick profile switch
- **WHEN** the user clicks a scene in the tray menu
- **THEN** the app calls `profiles.load` for it and the menu shows it checked afterwards

#### Scenario: Scene with a display name
- **WHEN** the profile `evening` has display name "Evening"
- **THEN** the tray menu shows "Evening"

## REMOVED Requirements

### Requirement: Devices page
**Reason**: Replaced by the Home page's device tiles and the per-kind device pages of the approved design.
**Migration**: Device cards become tiles on Home; selecting one opens that device's page.

### Requirement: Device detail page
**Reason**: Replaced by device pages built from data-driven sections; the colour, brightness, mode and effect controls move into each page's Lighting section.
**Migration**: The same `state.*` calls are made from the Lighting section; hardware modes appear as "Built-in effects".

### Requirement: Effects page
**Reason**: The effect list and parameter editor move to the Lighting page.
**Migration**: Use Lighting to pick an effect for all devices or one device.

### Requirement: Profiles page
**Reason**: Profiles are presented as scenes; managed on the Scenes page and switched from the sidebar.
**Migration**: Existing profiles appear as scenes with no change to their files.

### Requirement: Status and settings page
**Reason**: Split into the Settings page; daemon status moves to its Service & diagnostics section.
**Migration**: Autostart keeps using the same `Run` value; status information is under Settings.

## ADDED Requirements

### Requirement: Navigation follows connected devices
A sidebar item for a device kind SHALL be present only while at least one device of that
kind is known to the daemon; Cooling & lights only while a motherboard, cooler or fan
hub device is known; System health only while a `system` device is known; and Lighting
only while a device with zones is known. A group header SHALL be hidden while its group
is empty, and items SHALL keep a fixed relative order as they appear and disappear.

#### Scenario: No headset connected
- **WHEN** `devices.list` contains no device of kind `headset`
- **THEN** the sidebar has no Headset item

#### Scenario: Device plugged in
- **WHEN** a `device.added` notification arrives for a mouse
- **THEN** a Mouse item appears in the Devices group without restarting the app, and the other items keep their order

#### Scenario: Two devices of one kind
- **WHEN** two mice are connected
- **THEN** there is one Mouse item and its page offers a choice between the two devices

#### Scenario: Lighting-only machine
- **WHEN** the only device is the motherboard lighting controller
- **THEN** the sidebar shows Home, Cooling & lights, Lighting, Scenes, the scene switcher, Add a device and Settings, and no Devices group header

### Requirement: Sidebar scene switcher
The navigation pane footer SHALL contain a scene switcher that shows the current scene's
icon, display name and colour preview, or "Custom" when `active_profile` is null, or "No
scenes yet" when no profile exists. Activating it SHALL open a list of all scenes with
the current one marked, followed by "Save current as scene…" and "Manage scenes…".
Choosing a scene SHALL call `profiles.load`; "Manage scenes…" SHALL open the Scenes
page.

#### Scenario: Switch from the sidebar
- **WHEN** the user opens the switcher and chooses "Evening"
- **THEN** the app calls `profiles.load` for it and the switcher shows "Evening" with its preview

#### Scenario: Lighting changed by hand
- **WHEN** the user changes a colour after loading a scene
- **THEN** the switcher shows "Custom" and no scene is marked current in the list

#### Scenario: A device fails during a switch
- **WHEN** `profiles.load` returns a device with outcome `failed`
- **THEN** the scene is shown as current and an information bar names the device and the message

#### Scenario: Unplugged device in a scene
- **WHEN** `profiles.load` returns a device with outcome `absent`
- **THEN** no error is shown

#### Scenario: No scenes
- **WHEN** no profile exists
- **THEN** the list offers "Create starter scenes" and "Save current as scene…"

### Requirement: Scene switcher placement
Scenes SHALL be switched from the sidebar footer, the tray menu and the Scenes page, and
the Home page SHALL NOT show scene tiles. The switcher SHALL remain usable when the
pane is collapsed to icons and SHALL be disabled while disconnected.

#### Scenario: Home has no scenes
- **WHEN** the user opens Home with four scenes saved
- **THEN** the page shows no scene tiles or scene list

#### Scenario: Collapsed pane
- **WHEN** the pane shows icons only
- **THEN** the switcher shows the current scene's icon, a tooltip with its name, and opens the same list

#### Scenario: Disconnected
- **WHEN** the daemon is unavailable
- **THEN** the switcher is disabled

### Requirement: Only real data is shown
Every value, control and reading the app shows SHALL come from the daemon, the device
catalog or the app's own settings. A page section whose data the device does not provide
SHALL NOT be shown. The shipped app SHALL have no demo or mock-data mode.

#### Scenario: Partial support
- **WHEN** a mouse exposes `battery.level` and nothing else
- **THEN** its page shows the battery and no pointer-speed, button or lighting sections

#### Scenario: Full support on virtual devices
- **WHEN** the app is connected to `lightsmithd run --virtual`
- **THEN** the virtual mouse and headset pages show every section their properties describe

### Requirement: Unsupported and unavailable devices
When a connected device with status `ok` provides no lighting zones and no properties
for its page, the page SHALL show the device's picture and name with the message that
Lightsmith cannot control this device yet and a link to Add a device / Help. When a
device's status is not `ok`, its page SHALL show the status and the daemon's hint.

#### Scenario: Headset without a driver for its settings
- **WHEN** a headset is listed with status `ok`, no zones and no properties
- **THEN** its page shows the picture, the name and the "can't control this device yet" message with the help link, and no battery, equalizer or microphone controls

#### Scenario: Device held by other software
- **WHEN** a device has status `busy` with a hint naming the vendor app
- **THEN** its page shows that hint instead of controls

### Requirement: Feature detection
On connecting, the app SHALL read the `daemon.hello` capabilities and SHALL NOT call a
phase 2 method the daemon did not announce. Without `properties` it SHALL show no
property sections; without `scene_meta` it SHALL offer scene load, save and delete only.

#### Scenario: Older daemon
- **WHEN** the app connects to a daemon whose capabilities lack `properties` and `scene_meta`
- **THEN** lighting, scenes load/save/delete and settings work, and no `properties.*` or `profiles.set_meta` call is sent

### Requirement: Home page
The Home page SHALL show a greeting with a one-line status built from device statuses,
daemon warnings and conflicts; a master lights switch; and one tile per device with its
catalog tile image, name, connection and battery when present, and a lighting summary.
Selecting a tile SHALL open that device's page. Turning the master switch off SHALL
remember each device's source and brightness and call `state.off` for all devices;
turning it on SHALL restore them.

#### Scenario: Everything working
- **WHEN** all devices have status `ok` and there are no warnings or conflicts
- **THEN** the status line says how many devices are connected and that everything is working

#### Scenario: A problem exists
- **WHEN** `diagnostics.conflicts` reports running vendor software
- **THEN** the status line says so and links to Add a device / Help

#### Scenario: Lights off and on again
- **WHEN** the user turns the master switch off and then on
- **THEN** every device returns to the source and brightness it had before

#### Scenario: Tile without battery
- **WHEN** a device has no `battery.level` property
- **THEN** its tile shows no battery indicator

### Requirement: Device pages are built from sections
A device page SHALL be composed of the device's catalog hero image with its callouts and
one section per data group the device provides: lighting (when it has zones), and the
property groups battery, connection, pointer, buttons, audio, microphone, power, fans
and sensors.

#### Scenario: Sections match the device
- **WHEN** the virtual headset exposes battery, audio, microphone and power properties and no zones
- **THEN** its page shows those four sections and no lighting section

#### Scenario: Lighting section
- **WHEN** a device has zones
- **THEN** its page offers colour, brightness, effect, built-in effects (hardware modes) and off, for the whole device or one zone, using `state.*` methods

### Requirement: Property controls render from descriptors
Each property SHALL be rendered from its descriptor: a switch for `bool`, a slider or
segmented choice for a bounded `number`, a segmented choice or drop-down for `enum`, and
read-only text for `read` access. Properties with ids the app does not know SHALL be
rendered generically from their label. A property with persistence `device` SHALL be
captioned as saved on the device.

#### Scenario: Unknown property
- **WHEN** a device exposes a property id the app has no tailored control for
- **THEN** it appears as a generic row with its label and a control matching its type

#### Scenario: Read-only reading
- **WHEN** a property has access `read`
- **THEN** it is shown as text with its unit and offers no control

#### Scenario: Saved on the device
- **WHEN** `pointer.dpi` has persistence `device`
- **THEN** its row says the setting is saved on the mouse

### Requirement: Property changes from the app
Property changes SHALL be sent with `properties.set` at a bounded rate with the final
value always sent. A rejected change SHALL restore the previous value and show the
daemon's message. Callouts bound to a property SHALL show its current value.

#### Scenario: Pointer speed
- **WHEN** the user drags the pointer-speed slider on the Mouse page
- **THEN** `properties.set` calls for `pointer.dpi` are sent at a bounded rate and the last value is always sent

#### Scenario: Button mapping
- **WHEN** the user picks "Forward" for the back side button
- **THEN** the app sets `buttons.<n>.action` and the callout on the picture shows "Forward"

#### Scenario: Rejected change
- **WHEN** the daemon rejects a button change because no click button would remain
- **THEN** the control returns to its previous value and the daemon's hint is shown

### Requirement: Cooling and lights page
The Cooling & lights page SHALL show the board's catalog picture with its connectors and
list each lighting zone with its friendly name, connector label, a live preview, an
on/off switch and its light count. A Cooling tab SHALL be shown only when fan or
temperature properties exist for the board, and SHALL show readings only.

#### Scenario: No cooling data
- **WHEN** no fan or temperature property exists for the board
- **THEN** the page has no Cooling tab

#### Scenario: Turning one strip off
- **WHEN** the user switches off one strip
- **THEN** the app sets that zone to black with a `zone:` selector and the other zones are unchanged

### Requirement: Light counts are read-only in the app
The app SHALL show each zone's light count as read-only text and SHALL NOT offer any
control that changes it. It SHALL offer an information link explaining that light counts
are changed with `lightsmith zone resize` from an administrator terminal, with a
command the user can copy, filled in with the device id and zone name.

#### Scenario: Light counts are read-only
- **WHEN** the page lists the header `JARGB 1` with 60 lights
- **THEN** "60 lights" is plain text and no number box, stepper or slider for the count exists on the page

#### Scenario: Copy the resize command
- **WHEN** the user opens "Wrong number of lights?" and copies the command for `JARGB 1`
- **THEN** the clipboard holds a `lightsmith zone resize` command containing the device id and `"JARGB 1"` with a placeholder for the count

#### Scenario: Count changed from the CLI
- **WHEN** an administrator resizes a zone while the page is open
- **THEN** the count text and the preview update from `device.changed`

### Requirement: System health page
The System health page SHALL show one card per available temperature, load and fan
reading from the `system` and `gpu` devices, updated from `property.changed`, each with
a chart of the last 60 seconds kept in memory only. Readings that do not exist SHALL
have no card.

#### Scenario: Load only
- **WHEN** only `load.cpu` and `load.memory` are available
- **THEN** the page shows exactly those two cards

#### Scenario: Live update
- **WHEN** the page is open
- **THEN** readings refresh about every two seconds without user action

### Requirement: Live readings follow window visibility
The app SHALL subscribe to `property.changed` only while its main window is visible and
SHALL drop that subscription when the window is hidden to the tray. While hidden, it
SHALL read battery levels at most once every ten minutes, and only when low-battery
notifications are enabled.

#### Scenario: Hidden to tray
- **WHEN** the window is hidden
- **THEN** the app re-subscribes without `property.changed` and the daemon stops periodic reads on its behalf

#### Scenario: Low battery while hidden
- **WHEN** notifications are on and a battery level read while hidden is below 15 percent
- **THEN** the app shows one notification for that device until it has charged above 20 percent

### Requirement: Lighting page
The Lighting page SHALL offer the master lights switch, a "Sync all devices" switch, a
brightness control, a gallery of the effects from `effects.list` with a parameter editor
generated from each effect's `ParamSpec`, and the list of all devices with zones and
their current look. With sync on, a choice SHALL be applied with selector `all`; with
sync off, to the selected device. It SHALL list only effects the daemon reports.

#### Scenario: Apply to everything
- **WHEN** sync is on and the user picks `rainbow-wave`
- **THEN** the app calls `state.set_effect` with selector `all`

#### Scenario: One device its own way
- **WHEN** sync is off and the user picks a colour for the keyboard
- **THEN** only the keyboard changes

#### Scenario: Device without Direct mode
- **WHEN** a device is `skipped` for an effect
- **THEN** the device list notes that this device keeps its current look

### Requirement: Scenes page
The Scenes page SHALL list scenes with icon, display name and preview, mark the current
one, and offer: switch, save the current lighting as a new scene, update a scene from
the current lighting (confirming before `overwrite: true`), rename (display name),
change icon, reorder, and delete (after confirmation). When the list is empty it SHALL
offer to create starter scenes. It SHALL NOT show automations.

#### Scenario: Rename
- **WHEN** the user renames a scene to "Movie night"
- **THEN** the app calls `profiles.set_meta` with that display name and the sidebar and tray show it

#### Scenario: Update from current lighting
- **WHEN** the user chooses "Update with current lighting" on an existing scene
- **THEN** the app asks for confirmation and only then calls `profiles.save` with `overwrite: true`

#### Scenario: Reorder
- **WHEN** the user moves a scene up by drag or by keyboard
- **THEN** the app updates `order` with `profiles.set_meta` and the new order appears in the sidebar list

#### Scenario: Starter scenes
- **WHEN** the list is empty and the user chooses "Create starter scenes"
- **THEN** four scenes are created and the lighting on the devices is the same as before

### Requirement: Add a device and help page
The Add a device / Help page SHALL offer "Look again" (calling `devices.rescan`), list
devices the daemon sees but cannot control with their hints, list conflicts from
`diagnostics.conflicts` with what to do, and explain how to ask for support for a device
that is not listed, with the support commands to copy when the installed CLI provides
them and a link to the device-support guide otherwise.

#### Scenario: Look again
- **WHEN** the user chooses "Look again"
- **THEN** the app calls `devices.rescan` and shows what was found

#### Scenario: Vendor app running
- **WHEN** a vendor lighting app is detected
- **THEN** the page names it and explains that it must be closed for Lightsmith to control those devices

#### Scenario: Device not listed
- **WHEN** the user opens "My device isn't listed"
- **THEN** the page explains the steps in plain language and offers the commands or the guide link

### Requirement: Settings page
The Settings page SHALL offer: theme (Use Windows setting, Light, Dark), applied
immediately; Start with Windows, which adds or removes only the app's own
`HKCU\Software\Microsoft\Windows\CurrentVersion\Run` value pointing at the app with
`--tray`; Keep running in the tray; and notification switches for low battery and device
disconnected, each present only when a connected device can trigger it. App settings
SHALL be stored in `%LOCALAPPDATA%\Lightsmith\ui\settings.json`.

#### Scenario: Choose dark theme
- **WHEN** the user picks Dark while Windows is in light mode
- **THEN** the app turns dark immediately and stays dark after a restart

#### Scenario: Autostart toggle
- **WHEN** the user turns "Start with Windows" on and later off
- **THEN** the Run value `Lightsmith` is created pointing at the app with `--tray`, and then removed, and no other registry value is touched

#### Scenario: Corrupt settings file
- **WHEN** `settings.json` cannot be parsed
- **THEN** the app starts with default settings and rewrites the file on the next change

### Requirement: Service diagnostics and About
The Settings page SHALL include a Service & diagnostics section showing `daemon.status`
(version, mode, uptime, data directory, warnings), connected clients and last changes
with their attribution, and an About section with versions, the licence and the
artwork credits from the catalog's attribution file.

#### Scenario: Who changed my lights
- **WHEN** an agent changed the lighting through MCP
- **THEN** Service & diagnostics lists the change with its `mcp:<client>` attribution

#### Scenario: Artwork credits
- **WHEN** the user opens About
- **THEN** the artwork credits for the installed catalog are available

### Requirement: Search
The sidebar search SHALL find pages, page sections, devices and scenes by title and by
plain-language synonyms, using only items that currently exist in the app. Choosing a
result SHALL open the page, scroll to the section and move focus to it. Choosing a scene
SHALL open the Scenes page with that scene selected.

#### Scenario: Synonym
- **WHEN** a mouse with `pointer.dpi` is connected and the user types "dpi"
- **THEN** "Pointer speed" is offered and choosing it opens the Mouse page at that section

#### Scenario: Hidden things are not found
- **WHEN** no headset is connected and the user types "equalizer"
- **THEN** the result list says nothing was found

#### Scenario: Keyboard shortcut
- **WHEN** the user presses Ctrl+E
- **THEN** focus moves to the search box

### Requirement: Device art and previews come from the catalog
The app SHALL obtain every device image, callout position, connector position, zone
layout and friendly name from the device catalog using its resolution order, fallback
chain, theme and scale selection and cache rules, and SHALL contain no drawing code or
layout data for a specific device model.

#### Scenario: Device with a catalog entry
- **WHEN** the motherboard resolves to its catalog entry
- **THEN** Cooling & lights shows that entry's picture and its four connectors at the entry's anchor positions

#### Scenario: Device without an entry
- **WHEN** a keyboard has no entry
- **THEN** its page and tile show the keyboard category illustration and a preview along the category layout

#### Scenario: New art dropped in
- **WHEN** a per-user asset pack adds a hero image for a connected mouse and the app is restarted
- **THEN** the Mouse page shows the new image with callouts at the pack's anchors, with no app update

### Requirement: Lighting previews
Lighting previews SHALL be drawn over the device image at the catalog's zone positions
from the device's current desired state, SHALL be identified as previews, and SHALL stop
animating while the window is hidden.

#### Scenario: Preview follows state
- **WHEN** another client sets a zone to red
- **THEN** that zone's lights in the preview turn red

#### Scenario: Window hidden
- **WHEN** the window is hidden to the tray
- **THEN** no preview animation timer runs

### Requirement: Visual design
The app SHALL follow the approved visual design in `ui/windows/Lightsmith.Design`:
neutral surfaces over Mica, a single ink-blue accent (`#2F6BD9` in light theme,
`#7AA7F2` in dark theme), centred content in grouped lists and cards, monochrome device
illustrations, and plain-language labels without technical terms where a plain word
exists. Where the reference differs from this specification, this specification SHALL
prevail.

#### Scenario: Plain language
- **WHEN** a property is `audio.sidetone`
- **THEN** its section is titled "Hear my voice"

#### Scenario: Reference differs
- **WHEN** the reference shows scene tiles on Home and a number box for light counts
- **THEN** the app shows neither

### Requirement: Keyboard access
Every action in the app SHALL be available from the keyboard. Tab order SHALL follow the
visual order, composite controls (segmented choices, the scene list, device callouts,
sliders, reorderable lists) SHALL support arrow keys, focus SHALL always be visible,
F6 SHALL move between the navigation pane and the page, and no flyout or dialog SHALL
trap focus.

#### Scenario: Switch scene without a mouse
- **WHEN** the user presses Ctrl+Shift+S, moves with the arrow keys and presses Enter
- **THEN** the chosen scene is loaded and focus returns to the switcher

#### Scenario: Remap a button without a mouse
- **WHEN** the user tabs to the buttons section, selects a button and chooses an action with the keyboard
- **THEN** the mapping is changed

#### Scenario: Reorder scenes with the keyboard
- **WHEN** a scene is focused and the user presses Alt+Up
- **THEN** the scene moves up one position

### Requirement: Screen reader support
Every control, including custom-drawn ones, SHALL expose a name, role and state or value
through UI Automation: segmented choices as selection items, the scene switcher as an
expandable button naming the current scene, device illustrations as a named group whose
callouts are individually focusable with their label and value, light previews and
charts with a text alternative describing what they show, and equalizer bands as named
range values.

#### Scenario: Narrator on the scene switcher
- **WHEN** Narrator focus lands on the scene switcher
- **THEN** it reads the control type, the current scene name and that it can be expanded

#### Scenario: Narrator on a callout
- **WHEN** Narrator focus lands on a mouse button callout
- **THEN** it reads the button's label and its current action

#### Scenario: Chart alternative
- **WHEN** Narrator focus lands on the processor load chart
- **THEN** it reads the current value and the range over the last minute

### Requirement: Screen reader announcements
Scene switches, errors and connection changes SHALL be announced to assistive
technology. Periodic sensor updates SHALL NOT be announced.

#### Scenario: Scene switch announced
- **WHEN** a scene is loaded from the sidebar
- **THEN** Narrator announces the new scene's name

#### Scenario: Sensor ticks are quiet
- **WHEN** readings update every two seconds
- **THEN** Narrator does not announce each update

### Requirement: Contrast, scaling and motion
Text and essential icons SHALL have a contrast ratio of at least 4.5:1 in both themes;
no state SHALL be conveyed by colour alone; the app SHALL fully support Windows high
contrast themes using system colours; pages SHALL remain usable at 200 percent text
scaling and at the minimum window size of 960 by 640; and animations, including page
transitions and lighting previews, SHALL stop when Windows animation effects are turned
off.

#### Scenario: High contrast
- **WHEN** a Windows contrast theme is active
- **THEN** all text, borders, focus indicators and custom controls use that theme's colours and remain distinguishable

#### Scenario: Animation effects off
- **WHEN** Windows "Animation effects" is off
- **THEN** previews show a still frame and pages change without transitions

#### Scenario: Large text
- **WHEN** Windows text size is 200 percent
- **THEN** no label is clipped and every control remains reachable by scrolling

#### Scenario: Status without colour
- **WHEN** a device is offline
- **THEN** its tile shows the word "Offline" in addition to any coloured indicator
