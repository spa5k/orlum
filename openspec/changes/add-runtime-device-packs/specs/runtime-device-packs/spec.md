# runtime-device-packs

## ADDED Requirements

### Requirement: Switch a driver without a restart
`drivers.set {name, enabled}` and `orlum driver enable|disable <name>` SHALL save the choice in
`[drivers]` of `config.toml` and apply it while the service runs. Only devices whose driver
changes SHALL be closed or opened. A driver that cannot take full effect while Orlum runs SHALL
answer with the warning `restart_required`.

#### Scenario: Turn on an experimental driver
- **WHEN** an elevated administrator enables the driver of a device that is `unsupported`
- **THEN** the device is opened without a service restart, and an effect on another device goes on

#### Scenario: Not elevated
- **WHEN** a caller that is not elevated does the same against the service
- **THEN** the call fails with `permission_denied`, reason `not_elevated`, and nothing changes

### Requirement: Packs run on trial first
`packs.try` SHALL load a pack in memory only. The trial SHALL end after ten minutes, when it is
removed, when the service stops, or after three failed writes in a row, unless `packs.keep` is
called for it.

#### Scenario: Nobody confirms
- **WHEN** ten minutes pass without `packs.keep`
- **THEN** the device is released, the pack is gone, and no file was written

#### Scenario: Kept
- **WHEN** `packs.keep` is called during the trial
- **THEN** the pack is stored in the `protocols` folder, allowed in `config.toml`, and loaded again
  after a restart

### Requirement: A pack may send only what the device declares
Orlum SHALL refuse a pack when a report it can send is not declared by the matched interface with
the same report id and length, when a driver that is switched on claims the device, or when its
`vid:pid` is a known bootloader. It SHALL refuse before anything is sent.

#### Scenario: Undeclared report
- **WHEN** a pack has a 65-byte output report and the interface declares only 33 bytes
- **THEN** `packs.try` fails with `invalid_params`, names the report, and sends nothing

#### Scenario: Device that already works
- **WHEN** a pack names the `vid:pid` of a device whose driver is switched on
- **THEN** `packs.try` fails with `already_exists` and names the driver
