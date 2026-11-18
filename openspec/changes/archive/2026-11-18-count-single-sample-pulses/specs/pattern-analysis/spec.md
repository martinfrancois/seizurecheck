## MODIFIED Requirements

### Requirement: A stripe whose level steps one way and back within half a second pulses

At width three or more, a pixel MUST use its stripe's mean interior level. At width two, use
the mean unless their difference reaches the critical difference. An edge out of reach
gives no level. Keep a local match, else carry a unique exact two-sample match along the scan line
below half the period, or reset. The tile MUST count a critical step one way and back within
0.5 s with returning pixels. ADR 0226 and ADR 0239 specify this interpretation.

#### Scenario: Stripes whose light stripes pulse in place

- **WHEN** still upright stripes with a period of 20 or 120 pixels between code values 255 and 20
  cover the middle 1,440 by 720 pixels of a 1920 by 1080 frame at 30 frames per second, and the
  light stripes go to 195 and back along a triangle of 10 frames
- **THEN** the whole pattern is changing under ITU-R BT.1702-3

#### Scenario: Narrow stripes that pulse in place

- **WHEN** still upright stripes with two samples of light and two samples of dark cover 588
  columns of a 1920 by 1080 frame at 30 frames per second, and the light stripes go from code
  value 255 to 195 and back along a triangle of 10 frames
- **THEN** the video MUST fail as a changing pattern under the four pattern rule sets

#### Scenario: Stripes that pulse while moving two pixels per frame

- **WHEN** upright stripes of period 20 pixels cover the same columns and move by two pixels
  per frame while the light stripes pulse the same way
- **THEN** the video MUST fail as a changing pattern under the four pattern rule sets

#### Scenario: The same motion without a pulse

- **WHEN** the same stripes move by two pixels per frame with a constant level of each stripe
- **THEN** the video MUST pass under the four pattern rule sets

#### Scenario: Stripes that pulse in opposite phase or while they drift

- **WHEN** the same stripes cover 588 columns of the frame, 30.6% of it, and every other light
  stripe pulses half a cycle after its neighbours, or every light stripe pulses while the
  stripes move by a pixel every 5 or every 30 frames
- **THEN** all of the 588 columns are changing under ITU-R BT.1702-3

#### Scenario: Dark stripes that pulse

- **WHEN** the same stripes cover 588 columns of the frame and their dark stripes go from code
  value 20 to 120 and back instead
- **THEN** the video fails as a changing pattern under the four rule sets

#### Scenario: A step back just within half a second

- **WHEN** still upright stripes with a period of 20 pixels cover 31.25% of the frame, and their
  light stripes step from code value 255 to 195 and back to 255 one frame less than half a second
  later, at every frame rate of the tests, or 499 ms later at variable frame times
- **THEN** the video fails under the four rule sets

#### Scenario: A step back half a second later

- **WHEN** the same light stripes step back as many frames later as span 0.5 s, or 500 ms later
  at variable frame times
- **THEN** the video passes under the four rule sets

#### Scenario: A change of the level that is no pulse

- **WHEN** stripes over 30.6% of the frame fade in over a second, stay 2 s and fade out over a
  second, or cut to level stripes of another level and back a second later, or are stripes of 8
  pixels at two levels in turn that drift by a pixel every 5 frames, or step once to a lower
  level, or are 2 to 2.5 pixels wide with edges 2 pixels soft and drift by 0.02 to 0.1 pixels a
  frame
- **THEN** the video passes under the four rule sets

#### Scenario: A narrow stripe drifts across a one-pixel-soft edge

- **WHEN** period-four upright stripes between code values 255 and 0 cover 588 columns of a
  1920 by 1080 frame at 30 frames per second and drift by 51/1,024 pixel per frame with
  one-pixel-soft edges
- **THEN** the video MUST pass under the four rule sets

## ADDED Requirements

### Requirement: Single-sample pulses need agreeing neighbours and represent half a pair

A single-sample stripe MUST supply its level only when both adjacent scan samples are inside
the frame and differ by less than the critical difference; otherwise reset its pulse track.
Its pulse MUST contribute half the detected period in scan samples, rounded down and at least
one, to tile pulse evidence without enlarging pattern area. ADR 0244 specifies this interpretation.

#### Scenario: Single-pixel light lines pulse in place

- **WHEN** one-pixel light lines every 4, 6, 8, 12 or 20 pixels cover columns 100 through 687
  of a 1920 by 1080 frame, on code value 20, and their value goes from 255 to 195 and back
  in a ten-frame triangle at 30 frames per second
- **THEN** the pattern is changing and fails all four pattern rule sets

#### Scenario: Softened single-sample peaks pulse in place

- **WHEN** columns 100 through 299 of a 640 by 128 frame repeat the four samples
  [127,255,127,0] through [97,195,97,0] in a ten-frame triangle at 30 frames per second,
  on a surround of 128, without moving
- **THEN** the pattern is changing and fails all four pattern rule sets

#### Scenario: Single-pixel lines stay still or step once

- **WHEN** the hard-line patterns keep their level or step from 255 to 195 once
- **THEN** they pass all four pattern rule sets and have no changing area
