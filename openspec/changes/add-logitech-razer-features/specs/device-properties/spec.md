# Spec Delta

## ADDED Requirements

### Requirement: Keys and lighting groups
A `PropertySpec` SHALL be allowed to have the group `keys` (what a keyboard's keys do) or
`lighting` (lighting settings beside the colours, such as brightness), in addition to the groups
defined by `add-device-capabilities`.

#### Scenario: Unknown to an old client
- **WHEN** a client that predates these groups reads a device with a `keys` property
- **THEN** it treats the group as unknown and still lists the property

#### Scenario: Keyboard in the Windows app
- **WHEN** a keyboard reports `pointer.polling_rate_hz` and `keys.media_first`
- **THEN** its page shows both under "Keys"
