# Spec Delta

## Purpose

Gives the Windows app the look and structure of the Windows 11 Settings app, with device pages made for each kind of
device. It replaces the matching requirements of `redesign-windows-ui`, which is not archived yet.

## ADDED Requirements

### Requirement: Windows Settings layout
Pages SHALL be one column of cards: each setting is its own card with an icon, a title, an optional line of
description and its control on the right. Settings that belong to another setting SHALL be inside that setting's
expander. A card that opens a page SHALL show a chevron and be clickable as a whole. The app SHALL use the Windows
accent colour and follow light, dark and contrast themes.

#### Scenario: Accent colour
- **WHEN** the user has chosen orange as the accent colour in Windows
- **THEN** switches, sliders and selections in the app are orange

#### Scenario: Narrow window
- **WHEN** the window is 640 pixels wide
- **THEN** controls move under their titles and nothing is cut off

### Requirement: Short sidebar
The sidebar SHALL hold the search box, Home, Devices, Lighting, Scenes and System, with Settings at the bottom.
Lighting SHALL be present only while a device with lights is known. While a device's page is open, Devices SHALL be
selected.

#### Scenario: Opening a device
- **WHEN** the user opens a keyboard from the Devices list
- **THEN** the title reads "Devices > " and the keyboard's name, and Devices stays selected in the sidebar

### Requirement: Devices list
The Devices page SHALL offer "Add a device" and list every connected device once with its name, kind and state, and its
battery level when it reports one. Memory sticks SHALL be one entry. A device that needs attention SHALL say so in its
entry.

#### Scenario: Two memory sticks
- **WHEN** two memory sticks are connected
- **THEN** the list has one Memory entry that says there are two sticks

### Requirement: Device pages fit the device
Each kind of device SHALL have its own page layout that leads with what that device is for. Every page SHALL have the
breadcrumb title, a header with the connection, battery and lights facts the device has, and "About this device" at the
end. Each fact SHALL appear once per page. A section with no data SHALL be absent.

#### Scenario: Mouse without lights
- **WHEN** a mouse reports only a battery and a read-only polling rate
- **THEN** its page shows those and has no lighting or button section

#### Scenario: Motherboard
- **WHEN** a motherboard has four light connectors
- **THEN** its page lists each connector as a row that opens to its colour and effect, with its light count as text

### Requirement: One lighting editor
Every page that changes lighting SHALL use the same editor: a Lights switch, Brightness, and Effect with the chosen
effect's settings inside. Choices SHALL apply at once. Effects and settings the app knows SHALL use plain words.

#### Scenario: Choosing an effect
- **WHEN** the user picks "Breathing" in the Effect list
- **THEN** the lights change at once and the settings under it are Colour and Speed, not "Period"

### Requirement: Only what is needed
Pages SHALL NOT show technical details such as device ids, driver or bus names, permissions or error codes, except in
"About this device" and in Settings under Service & diagnostics.

#### Scenario: Service not running
- **WHEN** the app cannot reach the service
- **THEN** the page says in plain words what is wrong and what to press, with the technical text only under "Details"
