## MODIFIED Requirements

### Requirement: Runs are counted in a half-open second

Consecutive transitions of a pixel in the same direction, each less than one second after the one
before, SHALL form one run, which counts once, at the frame of its first transition. A transition
one second or more after the pixel's last one SHALL start a run. A pixel exceeds a transition limit at a frame when more runs than the
limit started less than one second before that frame's time or at it. Times SHALL be compared as
exact rational numbers. An interpretation, see ADRs 0044 and 0157.

#### Scenario: Seven runs spanning exactly one second

- **WHEN** the first and the seventh run of a pixel start exactly 1 s apart, at 24, 25, 30, 50 or
  60 frames per second
- **THEN** the pixel does not exceed a limit of six

#### Scenario: Seven runs spanning one frame less than a second

- **WHEN** the first and the seventh run of a pixel start one frame less than 1 s apart
- **THEN** the pixel exceeds a limit of six

#### Scenario: Thirty frames at 30,000/1,001 frames per second

- **WHEN** the first and the seventh run of a pixel start 30 frames apart at 30,000/1,001 frames
  per second, 1.001 s
- **THEN** the pixel does not exceed a limit of six
- **AND** with 29 frames, 0.9676 s, it does

#### Scenario: A rise exactly one second after the last rise

- **WHEN** a pixel rises at frame 2 of a video at 30 frames per second, rises again at frame 32
  and then changes six more times in turn, two frames apart
- **THEN** the rise at frame 32 starts a run, the first of seven within one second, and ITU-R
  BT.1702-3, Ofcom and ISO 9241-391 fail

#### Scenario: A rise one frame less than a second after the last rise

- **WHEN** the second rise comes at frame 31 instead and the six changes follow it in the same way
- **THEN** it continues the run of the first rise, six runs follow, and the three rule sets pass

#### Scenario: Rises less than a second apart for many seconds

- **WHEN** a pixel rises seven times, 27 frames apart at 30 frames per second, and then changes
  six times in turn within one second of the last rise, the first of them a fall
- **THEN** the seven rises are one run, which began more than five seconds before the changes,
  and the three rule sets pass

#### Scenario: A rise long after the last rise

- **WHEN** half of the frame rises at 1 s and holds its level, the other half never changes, and
  from 9 s the whole frame changes seven times in turn, 100 ms apart, the first of them a rise
- **THEN** the rise at 9 s starts a run on both halves, and ITU-R BT.1702-3 fails on the whole
  frame at the seventh change

### Requirement: A red transition is a change between a saturated red and a far colour

A pixel SHALL have a red transition at a frame when its code values differ from the frame before,
exactly one of its colours at that frame and at an earlier sample is a saturated red under one
red test, and the two are as far apart on the CIE 1976 u'v' diagram as the rule set's chromaticity
distance asks. The earlier samples SHALL be those of a luminance transition. The newest such
sample decides the direction. This is an interpretation, recorded in ADR 0048, ADR 0071, ADR 0194
and ADR 0334.

#### Scenario: A red share just above 0.8

- **WHEN** a frame of 8-bit sRGB content in BT.709 primaries flashes between (205, 78, 78), which
  has a red share of 0.8003, and (25, 134, 134), which is 0.2058 away and as bright
- **THEN** each change is a red transition and none is a luminance transition

#### Scenario: A red share just below 0.8

- **WHEN** the frame flashes between (204, 78, 78), which has a red share of 0.7985, and
  (25, 134, 134), which is 0.2050 away
- **THEN** no change is a red transition

#### Scenario: A red share of exactly 0.8

- **WHEN** a frame of 16-bit sRGB content flashes between (6,478, 1,042, 1,042), whose red light
  is exactly four times the light of the other two components together, and (0, 2,000, 2,000)
- **THEN** each change is a red transition
- **AND** with (6,477, 1,042, 1,042), a red share of 0.79996, none is

#### Scenario: A red two frames back at 60 frames per second

- **WHEN** a video at 60 frames per second repeats the red primary, (204, 78, 78),
  (25, 134, 134) and (204, 78, 78), where the second colour is 0.1115 from the red primary and
  no saturated red
- **THEN** the frame with (25, 134, 134) has a red transition
- **AND** with three frames of (204, 78, 78) on each side of it, it has one too, because it comes
  50 ms after the first frame that shows a change from the red primary
- **AND** with four frames of (204, 78, 78) on each side of it, 66.7 ms after that frame, it has
  none under the Trace Center 2024 proposal, and the other rule sets count the change between
  turning points of the red share

#### Scenario: A red change over two frames at 30 frames per second

- **WHEN** a video at 30 frames per second repeats the red primary, (204, 78, 78),
  (25, 134, 134) and (204, 78, 78)
- **THEN** the frame with (25, 134, 134) has a red transition, because it comes 33.3 ms after the
  first frame that shows a change from the red primary
- **AND** with two frames of (204, 78, 78) on each side of it, 66.7 ms after that frame, it has
  none under the Trace Center 2024 proposal, and the other rule sets count the change between
  turning points of the red share

#### Scenario: Red chroma in 4:2:0 video

- **WHEN** the two upper chroma samples of a four by four frame of 4:2:0 BT.709 video change
  seven times within one second between grey and a red, with a luma of 60 under the left sample
  and of 180 under the right one, where the colour is a saturated red only with the luma of 60
- **THEN** exactly the four pixels under the left sample have red transitions, a quarter of the
  frame, and the rule sets that measure the whole frame pass
- **AND** with a luma of 60 at one pixel under the right sample, five pixels have them and those
  rule sets fail with a red flash area of 5 pixels

#### Scenario: A red that holds after a change

- **WHEN** an area changes from grey 127 to the red primary at one frame of a video at 60 frames
  per second and stays red, and a second area changes two frames later, 33.3 ms
- **THEN** the first area has no red transition in the frame in which the second one changes,
  and the two are not in step under the Trace Center 2024 proposal

#### Scenario: The same light in BT.709 and in BT.2020 primaries

- **WHEN** the whole frame of 10-bit narrow-range BT.709 content at 25 frames per second changes
  at each of the frames 2 to 8 between (940, 315, 315) and the green (64, 631, 64), and that of
  BT.2020 content with the BT.709 transfer function between (794, 421, 345) and (421, 612, 270),
  the same two lights
- **THEN** every rule set fails both for red flashes
