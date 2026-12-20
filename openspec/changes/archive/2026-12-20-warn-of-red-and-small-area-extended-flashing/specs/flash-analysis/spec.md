## MODIFIED Requirements

### Requirement: Extended flashing draws a warning

Under ITU-R BT.1702-3 (Annex 1, Guideline 1), Ofcom (issue of 18 July 2017, Annex 1, paragraph 2)
and ISO 9241-391:2016 (5.2.4) the analysis SHALL warn of extended flashing when the frames
near the limit last at least 4 s of a five-second span. The warning SHALL NOT change the verdict.

#### Scenario: Six seconds near the limit

- **WHEN** 17 of 64 pixels change every 7 frames at 30 frames per second for 6 s
- **THEN** ITU-R BT.1702-3, Ofcom and ISO 9241-391 pass with a warning of extended flashing, and
  WCAG 2.3.1, the Trace Center 2024 proposal and the NHK/JBA guideline pass without one

#### Scenario: Three runs a second

- **WHEN** 17 of 64 pixels change every 10 frames at 30 frames per second for 10 s, three runs in
  every second
- **THEN** no rule set warns of extended flashing

#### Scenario: A quarter of the frame

- **WHEN** 16 of 64 pixels change every 7 frames for 6 s
- **THEN** no rule set warns of extended flashing

### Requirement: The warning of extended flashing covers the frames near the limit

The warning SHALL run from the first frame near the limit of the first span that warns to the
last frame near the limit of the last one, spans whose frames near the limit overlap or touch
SHALL make one warning, and its area SHALL be the largest flash area of those frames. The
warnings of luminance and of red flashes whose frames overlap or touch SHALL be one warning.

#### Scenario: One warning for one stretch of flashing

- **WHEN** 17 of 64 pixels change every 7 frames at 30 frames per second from frame 7 to frame 175
  of an 8 s video
- **THEN** ITU-R BT.1702-3 has one warning of extended flashing from frame 28 to frame 183 with 17
  of 64 pixels

#### Scenario: The largest area

- **WHEN** 3 more pixels change with those 17 from frame 70 to frame 140
- **THEN** the one warning runs from frame 28 to frame 183 with 20 of 64 pixels

#### Scenario: Luminance and red flashing at once

- **WHEN** 17 of 64 pixels change between black and white and 17 others between grey 127 and the
  red primary, both every 7 frames at 30 frames per second from frame 7 to frame 175 of an 8 s
  video
- **THEN** ITU-R BT.1702-3 has one warning of extended flashing from frame 28 to frame 183 with 17
  of 64 pixels

#### Scenario: Two stretches more than five seconds apart

- **WHEN** 17 of 64 pixels change every 7 frames at 30 frames per second from frame 7 to frame 175
  and from frame 400 to frame 568 of a 20 s video
- **THEN** ITU-R BT.1702-3 has two warnings of extended flashing, from frame 28 to frame 183 and
  from frame 421 to frame 576

#### Scenario: Frames near the limit that no five seconds hold together

- **WHEN** 17 of 64 pixels change every 7 frames at 30 frames per second from frame 7 to frame 84
  and from frame 200 to frame 277 of a 10 s video, 4.33 s near the limit in all
- **THEN** no rule set warns of extended flashing

## ADDED Requirements

### Requirement: A frame is near the limit for each kind of flash on its own

A frame SHALL be near the limit for luminance flashes, and apart from them for red flashes, when
its pixels with four or more runs of that kind in the last second exceed the rule set's area
limit, or when its pixels over the count limit for that kind cover more than 1.5% of the frame.
The texts give no number, so this measure is an interpretation, see ADR 0448.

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
