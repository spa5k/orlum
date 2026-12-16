# runtime-device-packs

## ADDED Requirements

### Requirement: Switch a driver without a restart
`drivers.set {name, enabled}` and `orlum driver enable|disable <name>` SHALL save the choice in
`[drivers]` of `config.toml` and apply it while the service runs. Only devices whose driver
changes SHALL be closed or opened. A driver that cannot take full effect while Orlum runs SHALL
answer with the warning `restart_required`.

#### Scenario: Turn a driver back on
- **WHEN** an elevated administrator enables the switched-off driver of a connected device
- **THEN** the device is opened without a service restart, and an effect on another device goes on

#### Scenario: Not elevated
- **WHEN** a caller that is not elevated does the same against the service
- **THEN** the call fails with `permission_denied`, reason `not_elevated`, and nothing changes

### Requirement: Packs run on trial first
`packs.try` SHALL load a pack in memory only. The trial SHALL end after ten minutes, when it is
removed, or when the service stops, unless `packs.keep` is called for it.

#### Scenario: Nobody confirms
- **WHEN** ten minutes pass without `packs.keep`
- **THEN** the device is released, the pack is gone, and no file was written

#### Scenario: Kept
- **WHEN** `packs.keep` is called during the trial
- **THEN** the pack is stored in the `protocols` folder, allowed in `config.toml`, and loaded again
  after a restart

### Requirement: Experimental drivers are on and marked
Every experimental driver SHALL be on unless `[drivers]` switches it off. A device with such a
driver SHALL carry `experimental: true` in `devices.list` and `devices.get`, and the app and the
CLI SHALL show it. For a device that several drivers know, a verified driver or one named in
`enable` SHALL come before one that is on only by default.

#### Scenario: Device with an untested driver
- **WHEN** a user plugs in a device that only an experimental driver knows
- **THEN** the app lists it as a working device with the label "Experimental", without any command

#### Scenario: Switched off in the app
- **WHEN** the user switches off "Experimental support" on the device's page and allows it
- **THEN** Orlum releases the device, its page and name stay, and the same switch brings the device
  and its lights back

#### Scenario: Switched off
- **WHEN** `[drivers] experimental` is false or `disable` names the driver
- **THEN** the device is listed as `unsupported` and nothing is sent to it

### Requirement: Checks before a trial
Orlum SHALL refuse a pack, before anything is sent, when its `vid:pid` is a known bootloader or when
a verified driver, or one named in `enable`, drives the device. It SHALL warn, and go on, when a
report of the pack is not declared by the matched interface with the same id and length.

#### Scenario: Undeclared report
- **WHEN** a pack has a 65-byte output report and the interface declares only 33 bytes
- **THEN** `packs.try` succeeds with the warning `undeclared_report`, which names the report

#### Scenario: Device that already works
- **WHEN** a pack names the `vid:pid` of a device that a verified driver drives
- **THEN** `packs.try` fails with `already_exists` and names the driver

#### Scenario: Device with an untested driver
- **WHEN** the device's driver is experimental and on only by default
- **THEN** the pack takes the device over, with the warning `driver_replaced`
