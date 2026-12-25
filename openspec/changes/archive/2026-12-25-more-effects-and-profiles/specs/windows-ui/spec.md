# Spec Delta

## ADDED Requirements

### Requirement: Profiles page offers ready-made profiles
The Profiles page SHALL show the current profile, the user's profiles and the ready-made profiles the user does not have
yet. Choosing a ready-made profile SHALL add it and switch to it. "Add all" SHALL add the rest and leave the lights as
they are. The ready-made part SHALL be absent when nothing is left to add or the service does not offer it.

#### Scenario: One click
- **WHEN** the user chooses Fireplace under "Ready-made profiles"
- **THEN** the lights show it, and Fireplace moves to "Your profiles" and is marked as the current one

#### Scenario: Add all
- **WHEN** the user presses "Add all"
- **THEN** every ready-made profile is among the user's, and the lights do not change

### Requirement: Moving pictures of profiles
A profile with the same look on every light SHALL be drawn as a picture that moves like the lights. Pictures SHALL stand
still when animation effects are off in Windows.

#### Scenario: Animation effects off
- **WHEN** animation effects are off in Windows and the user opens Profiles
- **THEN** every tile shows a still picture

### Requirement: Grouped effect list
The Effect list SHALL be divided under short headings. An effect with colours of its own SHALL start with those; any other
effect SHALL keep the colour the lights had.

#### Scenario: Fire after blue
- **WHEN** the lights are blue and the user picks Fire
- **THEN** the flames are red, orange and yellow

#### Scenario: Comet after blue
- **WHEN** the lights are blue and the user picks Comet
- **THEN** the comet is blue
