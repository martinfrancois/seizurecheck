## ADDED Requirements

### Requirement: Extended flashing draws a warning

Under ITU-R BT.1702-3 (Annex 1, Guideline 1), Ofcom (issue of 18 July 2017, Annex 1, paragraph 2)
and ISO 9241-391 (2014 draft, 5.2.4) the analysis SHALL warn of extended flashing when the frames
near the limit last at least 4 s of a five-second span. A frame is near the limit when its pixels
with four or more runs in the last second exceed the rule set's area limit. The texts give no
number, so this measure is an interpretation, see ADR 0051. The warning SHALL NOT change the
verdict.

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

### Requirement: The time near the limit is counted on whole frames

A frame SHALL last until the next frame begins. A span SHALL be the five seconds that end where a
frame begins or the last frame ends, holding the frames wholly inside it, and a video shorter than
five seconds SHALL draw no warning of extended flashing. See ADR 0149.

#### Scenario: Exactly four seconds near the limit

- **WHEN** 17 of 64 pixels change every 6 frames at 30 frames per second, 120 frames near the
  limit in a 10 s video
- **THEN** ITU-R BT.1702-3, Ofcom and ISO 9241-391 warn of extended flashing

#### Scenario: Under four seconds near the limit

- **WHEN** 17 of 64 pixels change every 7 frames, 114 frames near the limit in a 10 s video
- **THEN** no rule set warns of extended flashing

#### Scenario: A video of five seconds

- **WHEN** the 120 frames near the limit are in a video of 150 frames
- **THEN** ITU-R BT.1702-3, Ofcom and ISO 9241-391 warn of extended flashing

#### Scenario: A video just shorter than five seconds

- **WHEN** the 120 frames near the limit are in a video of 149 frames
- **THEN** no rule set warns of extended flashing

### Requirement: The warning of extended flashing covers the frames near the limit

The warning SHALL run from the first frame near the limit of the first span that warns to the
last frame near the limit of the last one, spans whose frames near the limit overlap or touch
SHALL make one warning, and its area SHALL be the largest flash area of those frames.

#### Scenario: One warning for one stretch of flashing

- **WHEN** 17 of 64 pixels change every 7 frames at 30 frames per second from frame 7 to frame 175
  of an 8 s video
- **THEN** ITU-R BT.1702-3 has one warning of extended flashing from frame 28 to frame 183 with 17
  of 64 pixels

#### Scenario: The largest area

- **WHEN** 3 more pixels change with those 17 from frame 70 to frame 140
- **THEN** the one warning runs from frame 28 to frame 183 with 20 of 64 pixels

#### Scenario: Two stretches more than five seconds apart

- **WHEN** 17 of 64 pixels change every 7 frames at 30 frames per second from frame 7 to frame 175
  and from frame 400 to frame 568 of a 20 s video
- **THEN** ITU-R BT.1702-3 has two warnings of extended flashing, from frame 28 to frame 183 and
  from frame 421 to frame 576

#### Scenario: Frames near the limit that no five seconds hold together

- **WHEN** 17 of 64 pixels change every 7 frames at 30 frames per second from frame 7 to frame 84
  and from frame 200 to frame 277 of a 10 s video, 4.33 s near the limit in all
- **THEN** no rule set warns of extended flashing

### Requirement: A time range reads the span of the warning before it

Under a rule set that warns of extended flashing, a time range SHALL read at least the five
seconds of the span before the range, plus the counting window and the intervals each frame of
the span looked back over. The warning SHALL hold the frames of the range only.

#### Scenario: Flashing that began before the range

- **WHEN** 17 of 64 pixels change every 7 frames at 30 frames per second up to frame 322 of 14 s,
  and the range starts at 9 s
- **THEN** ITU-R BT.1702-3 has one warning of extended flashing from frame 270 to frame 330

#### Scenario: A range after the flashing

- **WHEN** the range of the same video starts at 12 s
- **THEN** ITU-R BT.1702-3 has no warning of extended flashing
