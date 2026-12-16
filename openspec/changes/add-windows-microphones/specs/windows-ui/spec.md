# Spec Delta

## ADDED Requirements

### Requirement: USB microphones
The Windows app SHALL list each active USB microphone as a device of kind `microphone` and offer its mute and its volume
through the Windows sound controls. It SHALL leave out sockets and recording devices built into the PC, virtual
microphones, and microphones of a device that the service lists already. It SHALL NOT open the microphone except while
the user runs "Test my microphone".

#### Scenario: Muting
- **WHEN** the user turns the switch on the microphone's page off
- **THEN** the microphone is muted in Windows and the page says that nobody can hear them

#### Scenario: Muted with its own button
- **WHEN** the user mutes a Seiren V3 Mini by tapping it
- **THEN** the page shows it as muted and says to tap it to be heard

#### Scenario: Own button unknown
- **WHEN** the app doesn't know whether the microphone's own button muted it
- **THEN** the page doesn't say that the user can be heard

#### Scenario: Changed elsewhere
- **WHEN** the microphone is muted or its volume is changed in Windows Settings while its page is open
- **THEN** the page shows the new state without being reopened

#### Scenario: Headset with its own page
- **WHEN** the service lists a headset and Windows lists that headset's microphone
- **THEN** the Devices page shows the headset once

#### Scenario: Plugged in and out
- **WHEN** a USB microphone is plugged in or unplugged while the app runs
- **THEN** it appears in or disappears from the Devices page
