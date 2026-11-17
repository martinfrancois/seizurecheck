## ADDED Requirements

### Requirement: A stripe whose level steps one way and back within half a second pulses

A pattern pixel SHALL follow the mean luminance of its stripe's samples between the sample at
each end while it keeps its stripe, and its tile SHALL count it with the pixels that return after
an absence when that level stepped by the critical difference one way and then the other within
0.5 s. ADR 0226 records this interpretation; the section "Motion" of the pattern model specifies
it.

#### Scenario: Stripes whose light stripes pulse in place

- **WHEN** still upright stripes with a period of 20 or 120 pixels between code values 255 and 20
  cover the middle 1,440 by 720 pixels of a 1920 by 1080 frame at 30 frames per second, and the
  light stripes go to 195 and back along a triangle of 10 frames
- **THEN** the whole pattern is changing under ITU-R BT.1702-3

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
