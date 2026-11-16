## MODIFIED Requirements

### Requirement: The time near the limit is counted on whole frames

A frame SHALL last until the next frame begins, and the last frame until the end the file states,
or as long as the time between the last two frames where it states none, or after a time range
until the end of the margin after it. A span SHALL be the five seconds that end where a frame
begins or the last frame ends, holding the frames wholly inside it, and a video shorter than five
seconds SHALL draw no warning of extended flashing. See ADRs 0149 and 0214.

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

#### Scenario: A last frame held until five seconds

- **WHEN** 17 of 64 pixels change every 200 ms from 200 ms to 4,800 ms, the last frame starts at
  4,900 ms, and the video states that it ends at 5,000 ms
- **THEN** ITU-R BT.1702-3, Ofcom and ISO 9241-391 warn of extended flashing
- **AND** with the end at 4,999 ms, or with no end stated, no rule set warns
