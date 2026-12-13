# Spec Delta

## Purpose

The owner's keyboard: an Aula F75 on the Compx receiver `3554:fa09`.

## ADDED Requirements

### Requirement: The receiver is named as an Aula F75
The hardware inventory, the device catalog and the protocol notes SHALL identify the receiver
`3554:fa09` on the owner's machine as an Aula F75 keyboard, and SHALL record the HID
collections it exposes.

#### Scenario: Catalog lookup
- **WHEN** the catalog is resolved for a keyboard with id `3554:fa09`
- **THEN** the entry's model is "Aula F75"

### Requirement: Battery reading matches the receiver's report layout
The battery pack for the receiver SHALL use the frame that fits the collection the receiver
exposes (20-byte reports with id `0x13` on `ff02:0002`), and SHALL be experimental.

#### Scenario: Collection with another report length
- **WHEN** the vendor collection reports a different output length
- **THEN** the pack does not send its query to it

### Requirement: Lighting is experimental and sends documented frames only
Lighting support for the Aula F75 SHALL be experimental, SHALL send only frames that the
protocol note documents from public sources, and SHALL NOT send reset, factory-default or
firmware commands.

#### Scenario: Driver off
- **WHEN** `[drivers]` does not allow the F75 driver
- **THEN** the keyboard is `unsupported` with a hint and nothing is written to it

#### Scenario: Undocumented function
- **WHEN** the notes do not document a frame for a function
- **THEN** the driver does not offer that function
