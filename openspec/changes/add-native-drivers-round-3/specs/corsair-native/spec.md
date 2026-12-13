# Spec Delta

## Purpose

Corsair devices whose protocol negotiates at run time, driven without iCUE.

## ADDED Requirements

### Requirement: Corsair code drivers
Lightsmith SHALL provide the experimental HID drivers `corsair_bragi`, `corsair_commander_core`,
`corsair_icue_link`, `corsair_legacy` and `corsair_hydro_platinum`. Each SHALL claim only the VID:PIDs in its device table and only the
interface the table names.

#### Scenario: Unknown Corsair device
- **WHEN** a `1b1c` device that is in no table is connected
- **THEN** none of the Corsair code drivers claims it

### Requirement: Legacy Corsair peripherals
Lightsmith SHALL provide the experimental HID driver `corsair_legacy` for the legacy Corsair
keyboards and wired mice on interface 1, usage page `FFC2`, and the K55 RGB PRO XT. It SHALL
read the firmware info reply on open and refuse a device whose reported type does not match its
table row. Keyboards SHALL publish one linear zone `Keys` of colour-plane slots.

#### Scenario: Mouse reports a keyboard type
- **WHEN** a table mouse answers the firmware info query with the keyboard type `C0`
- **THEN** the device is not opened and the hardware-mode report is sent

### Requirement: Hydro Platinum coolers are lighting only
Lightsmith SHALL provide the experimental HID driver `corsair_hydro_platinum` for the Hydro
Platinum, Pro XT and Elite RGB coolers. Every report SHALL carry the rolling 1..31 sequence
number and the CRC-8 of bytes 2..64. The driver MUST NOT send the cooling command or any pump
or fan field.

#### Scenario: Frame on an H100i Platinum
- **WHEN** a 24-LED frame is written to a recorded transport
- **THEN** two colour reports with consecutive sequence numbers and valid CRCs are recorded, and no report is a cooling command

### Requirement: Software mode is entered on open and left on close
A Corsair code driver SHALL switch the device to software lighting control when it opens it and
SHALL switch it back to hardware control when the device is closed, including when the daemon
shuts down.

#### Scenario: Close
- **WHEN** a Bragi keyboard is closed after frames were sent
- **THEN** the last report sent sets the device back to hardware mode

### Requirement: Layout comes from the device where the protocol provides it
`corsair_commander_core` SHALL read the connected LED count of each port from the device and
publish one fixed-size zone per populated port. `corsair_icue_link` SHALL enumerate the child
devices the hub reports and publish one zone per child with the LED count of its type. A port or
child the driver does not know SHALL be left out, not guessed.

#### Scenario: Empty port
- **WHEN** a Commander Core reports no LEDs on port 3
- **THEN** the device has no zone for port 3

#### Scenario: Unknown child type
- **WHEN** an iCUE LINK hub reports a child type that is not in the driver's table
- **THEN** that child and the children after it on the chain get no zone (their LED offsets are unknown), and a debug log line names the type

### Requirement: Corsair traffic is serialised
Reports to Corsair HID devices from Corsair code drivers SHALL be sent under one process-wide lock.

#### Scenario: Two devices
- **WHEN** frames for two Corsair devices are due at the same time
- **THEN** their reports are not interleaved on the wire

### Requirement: No persistent or cooling command
The Corsair code drivers SHALL NOT send profile, onboard-memory, fan-speed, pump-speed or firmware
commands.

#### Scenario: Golden frame
- **WHEN** a frame is written to a recorded transport
- **THEN** the recorded reports equal the golden reports, which contain only mode-switch, endpoint and colour commands
