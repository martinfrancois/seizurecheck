## MODIFIED Requirements

### Requirement: A luminance transition is a change of 10% of the reference luminance, or a contrast of 1/17 for bright states

Under the Trace Center 2024 proposal, definition of the critical transition difference for
luminance, a change SHALL count as a transition when the darker state is below 80% of the
reference luminance and the brighter state exceeds it by 10% of it or more. With the darker state
at 80% or above, it SHALL count when the Michelson contrast of the two states is 1/17 or more, on
SDR content too. The reference luminance of SDR content is 200 cd/m2.

#### Scenario: A change of exactly 10% of the reference luminance

- **WHEN** a frame of 16-bit sRGB content flashes between grey 60 and grey 22,892, exactly
  20 cd/m2 apart
- **THEN** each change is a transition

#### Scenario: A change one unit below 10% of the reference luminance

- **WHEN** a frame of 16-bit sRGB content flashes between grey 14 and grey 22,886, which are
  1,310,719 units apart
- **THEN** no change is a transition

#### Scenario: A contrast of exactly 1/17

- **WHEN** a frame of 16-bit sRGB content flashes between (60,084, 59,209, 59,209), exactly
  160 cd/m2, and (63,952, 62,184, 62,184), exactly 180 cd/m2
- **THEN** each change is a transition under this rule set, and under none of WCAG, ITU-R,
  Ofcom and ISO

#### Scenario: A contrast one unit below 1/17

- **WHEN** the brighter state is (63,927, 62,191, 62,191), one unit below 180 cd/m2
- **THEN** no change is a transition

#### Scenario: A darker state below 80% with a high contrast

- **WHEN** a frame of 8-bit sRGB content flashes between grey 100 and grey 120, 12.08 cd/m2 apart
  at a Michelson contrast of 0.19
- **THEN** no change is a transition, because below 80% the difference decides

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
- **THEN** each change is a transition under this rule set by its contrast rule, and under none
  of WCAG, ITU-R, Ofcom and ISO

#### Scenario: The same signal tagged as television and as sRGB

- **WHEN** the whole frame changes every 3 frames at 25 frames per second for 3 seconds between
  black and a signal at 0.361 of the range, 17.31 cd/m2 on the BT.1886 display and 21.40 cd/m2 on
  the sRGB curve
- **THEN** tagged BT.709, the rule set passes the file and lists
  `sdr-video-is-television-on-a-bt1886-display`
- **AND** tagged sRGB, the rule set fails the file and does not list it
