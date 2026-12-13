# Spec Delta

## Purpose

Philips Hue lights through the Hue Bridge on the local network.

## ADDED Requirements

### Requirement: Hue is off by default and experimental
Hue devices SHALL be published only when `[hue] enabled = true` (default `false`) and SHALL be
opened only when the driver gate allows the experimental driver `hue`.

#### Scenario: Default configuration
- **WHEN** `config.toml` has no `[hue]` section
- **THEN** no bridge is contacted by the device scan

### Requirement: Link-button pairing
`hue.pair {host?, bridge_id?}` SHALL make one pairing attempt and return `{bridge}` on
success. When the bridge reports that its link button was not pressed, the call SHALL fail
with `permission_denied`, reason `link_button_not_pressed`, and a hint. With no target and
several unpaired bridges it SHALL fail with `invalid_params`, reason `ambiguous_bridge`; with
none, `not_found`, reason `no_bridge`. A successful pairing SHALL trigger a device rescan.

#### Scenario: Button not pressed
- **WHEN** `hue.pair` reaches a bridge whose button was not pressed
- **THEN** the error code is `permission_denied` and the reason is `link_button_not_pressed`

#### Scenario: CLI waits for the button
- **WHEN** `lightsmith hue pair --wait 30` runs and the user presses the button after 5 seconds
- **THEN** the command repeats the call, succeeds and exits with code 0 without prompting

#### Scenario: Host outside the local network
- **WHEN** `hue.pair` names a host that resolves to a public address
- **THEN** it fails with `invalid_params` and no request is sent

### Requirement: Bridge keys are secrets
The application key and client key SHALL be stored only under `<data_root>\hue\`, one file per
bridge. They SHALL NOT appear in logs, error messages, hints, `Debug` output, device records
or any IPC result.

#### Scenario: Listing bridges
- **WHEN** a client calls `hue.list`
- **THEN** each item has `bridge_id`, `host`, `paired` and optional `name` and `model`, and no key

#### Scenario: Forgetting a bridge
- **WHEN** `hue.forget {bridge_id}` names a stored bridge
- **THEN** its key file is removed, the result is `{bridge_id, removed: true}` and a rescan runs

### Requirement: Discovery stays on the local network
`hue.discover` SHALL find bridges with mDNS, the configured hosts and the stored bridges, and
SHALL NOT contact a cloud service.

#### Scenario: Discover
- **WHEN** a client calls `hue.discover`
- **THEN** it gets `{bridges: [...]}` with `paired` set from the key store

### Requirement: Entertainment areas stream over DTLS
Each entertainment configuration of a paired bridge SHALL be one device with one LED per
channel. Frames SHALL be sent with the Entertainment API v2 over DTLS 1.2
(`TLS_PSK_WITH_AES_128_GCM_SHA256`). The driver SHALL start the stream when the first frame is
written and stop it when the device closes.

#### Scenario: Frame
- **WHEN** a frame is written to an entertainment device
- **THEN** one HueStream v2 message with one 7-byte entry per channel is sent

#### Scenario: Wrong key
- **WHEN** the DTLS handshake fails
- **THEN** the write fails with `device_io` and the key is not logged

### Requirement: Other lights use REST sparingly
A light in no entertainment configuration SHALL be a single-LED device driven through CLIP v2
with a minimum frame interval of one second. Requests to one bridge SHALL share a rate limit
of about ten per second.

#### Scenario: Effect on a REST light
- **WHEN** an effect runs on such a light
- **THEN** at most one request per second is sent for it

### Requirement: Capability string
`daemon.hello` SHALL list the capability `hue`.

#### Scenario: Feature detection
- **WHEN** a client reads the hello result
- **THEN** `capabilities` contains `hue`
