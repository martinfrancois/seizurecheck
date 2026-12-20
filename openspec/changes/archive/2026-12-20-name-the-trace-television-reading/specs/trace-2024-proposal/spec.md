## MODIFIED Requirements

### Requirement: SDR video is measured on a BT.1886 display

For SDR video, the rule set SHALL use the photometric model of a BT.1886 display with white at
200 cd/m2 and black at 0, which the proposal names for SDR television. Reading SDR video as SDR
television is an interpretation, recorded in ADR 0452: a verdict on SDR video SHALL list
`sdr-video-is-television-on-a-bt1886-display`, which has no lenient reading.

#### Scenario: 8-bit code value 100

- **WHEN** a frame of 8-bit narrow-range SDR video flashes between code value 16 and code value
  100, which is 20.06 cd/m2 on a BT.1886 display
- **THEN** each change is a transition
- **AND** with code value 99, 19.49 cd/m2, none is

#### Scenario: A darker state above 160 cd/m2

- **WHEN** a frame of 8-bit narrow-range SDR video flashes between code value 216, 160.86 cd/m2,
  and white
- **THEN** each change is a transition under this rule set by its contrast rule, and under no
  other

#### Scenario: The same signal tagged as television and as sRGB

- **WHEN** the whole frame changes every 3 frames at 25 frames per second for 3 seconds between
  black and a signal at 0.361 of the range, 17.31 cd/m2 on the BT.1886 display and 21.40 cd/m2 on
  the sRGB curve
- **THEN** tagged BT.709, the rule set passes the file and lists
  `sdr-video-is-television-on-a-bt1886-display`
- **AND** tagged sRGB, the rule set fails the file and does not list it
