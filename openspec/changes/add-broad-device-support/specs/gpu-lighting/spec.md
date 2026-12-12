# Spec Delta

## Purpose

Lights on graphics cards, reached through the GPU vendor's own driver library.

## ADDED Requirements

### Requirement: NVIDIA illumination zones
When `[sensors] nvapi = true` (default `true`) and the driver gate allows the experimental
driver `nvapi_illum`, the `os` bus SHALL load `nvapi64.dll` from the Windows system directory
at run time. For each NVIDIA GPU that reports illumination zones it SHALL add one single-LED
lighting zone per RGB, RGBW or single-colour zone to that GPU's `os:10de:<pid4>:gpu<n>` device.

#### Scenario: Card without controllable zones
- **WHEN** the zone query reports zero zones or fails
- **THEN** the GPU device has no zones and no error status

#### Scenario: Driver off
- **WHEN** the gate does not allow `nvapi_illum`
- **THEN** `nvapi64.dll` is not loaded

### Requirement: NVIDIA illumination writes are volatile
Illumination frames SHALL be written with the manual control mode and SHALL NOT be stored as
the card's power-on default.

#### Scenario: Frame
- **WHEN** a frame is written to a GPU with one RGB zone
- **THEN** one set-control call is made with the manual mode and the non-default (active) setting

### Requirement: Board partner is reported
The GPU device SHALL publish the board partner name and PCI subsystem id as its `model` when
the vendor library reports them, so that the catalog and partner-specific lighting can match
on it.

#### Scenario: Partner card
- **WHEN** the subsystem vendor id is `0x1458`
- **THEN** the device `model` starts with `Gigabyte`
