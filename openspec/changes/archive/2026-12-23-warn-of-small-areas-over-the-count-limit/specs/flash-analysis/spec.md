## MODIFIED Requirements

### Requirement: A frame is near the limit for each kind of flash on its own

A frame SHALL be near the limit for luminance flashes, and apart from them for red flashes, when
its pixels with four or more runs of that kind in the last second exceed the rule set's area
limit, or when its pixels over the count limit for that kind cover more than 1.5% of the frame.
The texts give no number, so this measure is an interpretation, see ADRs 0051, 0448 and 0472.

#### Scenario: Red flashing near the limit

- **WHEN** 17 of 64 pixels of 8-bit sRGB change between grey 127 and the red primary, which are
  as bright as each other, at the times of the scenarios of the time near the limit
- **THEN** ITU-R BT.1702-3, Ofcom and ISO 9241-391 warn of extended flashing where the same
  changes between black and white draw the warning, and nowhere else

#### Scenario: More than 1.5% of the frame over the count limit

- **WHEN** 4 of 200 pixels change every second frame at 25 frames per second for 10 s
- **THEN** ITU-R BT.1702-3, Ofcom and ISO 9241-391 pass with a warning of extended flashing

#### Scenario: Exactly 1.5% of the frame over the count limit

- **WHEN** 3 of 200 pixels change every second frame at 25 frames per second for 10 s
- **THEN** no rule set warns of extended flashing

#### Scenario: A small area at the count limit

- **WHEN** 4 of 200 pixels change every 5 frames at 30 frames per second for 10 s, six runs in
  every second
- **THEN** no rule set warns of extended flashing

#### Scenario: A small area under the strength limit

- **WHEN** 4 of 200 pixels of 8-bit sRGB change between black and grey 80, about 14 cd/m2, every
  second frame at 30 frames per second for 10 s
- **THEN** no rule set warns of extended flashing

#### Scenario: Four seconds over the count limit on a small area

- **WHEN** 4 of 200 pixels change every second frame at 30 frames per second for 4 s
- **THEN** no rule set warns of extended flashing, as the video has no five-second span
- **AND** the same flashing for 6 s draws the warning

#### Scenario: A small flash that moves

- **WHEN** a patch over 10 of 200 columns changes every second frame at 30 frames per second for
  10 s and moves 5 columns a frame
- **THEN** no rule set warns of extended flashing
- **AND** the same patch draws the warning of ITU-R BT.1702-3, Ofcom and ISO 9241-391 where it stands still
