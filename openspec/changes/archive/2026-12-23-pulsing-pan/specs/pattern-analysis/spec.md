## MODIFIED Requirements

### Requirement: Motion sorts each tile into stationary, changing or flowing

Each tile SHALL be stationary, changing or flowing by the flips, stripe movements, pulses
and neighbourhood edges in the pattern model. A tile with enough pulse evidence SHALL be
changing even during a pan (ADR 0455). Flowing tiles SHALL count toward no limit. A tile
whose stripes move to and fro SHALL be changing down to one sample, and a stripe move
alone SHALL NOT make a tile flow (ADR 0179). The window for flips and moves is 0.5 s.

#### Scenario: Camera shake

- **WHEN** still stripes over 30.6% of the frame, which pass, are shaken by up to 1 or up to 5
  pixels each way in every frame
- **THEN** the video fails, because the pattern is changing and over 25%

#### Scenario: A pan across a fence

- **WHEN** a fence of boards and gaps of 18 pixels each over the whole frame pans at one period a
  second
- **THEN** the video passes with the warning for a flowing pattern

#### Scenario: A pan across boards much wider than the gaps

- **WHEN** a fence of boards of 24 pixels and gaps of 12 pans at one period a second
- **THEN** up to 34.2% of the frame is in changing tiles and the video fails, a known limit of
  the motion rule

#### Scenario: Coarse stripes that oscillate over a quarter of the frame

- **WHEN** upright or level stripes with a period of 120 pixels cover 888 by 584 pixels from
  column and row 106 of a 1920 by 1080 frame, 25.009% of it, or the same turned, and move to and
  fro by up to 5 pixels once every 10 frames
- **THEN** the video fails under ITU-R BT.1702-3, Ofcom, ISO 9241-391 and the NHK/JBA guideline

#### Scenario: Stripes that oscillate by the least movement the detector sees

- **WHEN** upright or level stripes with a period of 20 or 120 pixels cover the same 25.009% and
  move to and fro by up to half a pixel each way once every 10 frames
- **THEN** the video fails under the four rule sets

#### Scenario: Oscillating stripes at or under a quarter of the frame

- **WHEN** upright or level stripes with a period of 20 or 120 pixels cover 760 by 682 pixels
  from column and row 106, 24.996% of a 1920 by 1080 frame, or the same turned, and move to and
  fro by up to half a pixel, 1 pixel or 5 pixels once every 10 frames
- **THEN** the video passes under the four rule sets

### Requirement: A pattern's motion does not depend on where it lies against the tiles

A tile that holds only the first or last pixels of a pattern's stripes SHALL be changing when the
pattern reverses in contrast or oscillates, and SHALL stay flowing when the pattern drifts without pulsing, as
the section "Motion" of the pattern model specifies. These are interpretations, recorded in
`docs/adr/0176-a-flip-that-keeps-its-stripe-s-ends-is-a-reversal.md` and
`docs/adr/0177-an-end-tile-of-a-pattern-is-judged-with-the-tile-its-stripes-continue-into.md`.

#### Scenario: The first tile column holds two columns of a reversing pattern

- **WHEN** upright stripes with a period of 20 pixels cover 804 by 645 pixels of a 1920 by 1080
  frame from column and row 110, 25.009% of it, and reverse in contrast every 8 frames
- **THEN** the video fails under ITU-R BT.1702-3, Ofcom, ISO 9241-391 and the NHK/JBA guideline

#### Scenario: The last tile row holds two rows of a reversing pattern

- **WHEN** level stripes with a period of 20 pixels cover 888 by 584 pixels from column and row
  106, 25.009% of a 1920 by 1080 frame, and reverse in contrast every 8 frames
- **THEN** the video fails under the four rule sets

#### Scenario: An oscillating pattern off the tile edges

- **WHEN** upright or level stripes over 25.009% of a 1920 by 1080 frame, off the tile edges,
  move to and fro by up to 5 pixels once every 10 frames
- **THEN** the video fails under the four rule sets

#### Scenario: An oscillating pattern under 25% off the tile edges

- **WHEN** upright or level stripes cover 681 by 761 pixels from column and row 106, 24.992% of a
  1920 by 1080 frame, and move to and fro by up to 5 pixels once every 10 frames
- **THEN** the video passes under the four rule sets

#### Scenario: A drift whose end tiles hold two lines of its stripes

- **WHEN** stripes, upright, level or at 45 or 30 degrees, cover 1,604 by 852 pixels from column
  and row 110 of a 1920 by 1080 frame and drift either way at one period a second
- **THEN** the video passes under the four rule sets with the warning for a flowing pattern

### Requirement: A stripe whose level steps one way and back within half a second pulses

At width three or more use the mean interior level. At width two use the mean unless
the samples differ critically. An unreachable end gives no level. Keep a local match,
then try a unique exact two-sample match below half the period, then a larger shift
with agreeing neighbours. Otherwise reset. The tile MUST count a critical step and
return within 0.5 s with returning pixels, even during a pan. ADR 0226, ADR 0239 and
ADR 0455 specify this interpretation.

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

### Requirement: A larger shift needs agreement from adjacent stripes

Above two samples the detector MUST match the width, direction, polarity and position in
the stripe. The shift MUST be below half the stripe width and half the period. The current
sample MUST match both ends in luminance and have an equal sample at the same position on
stripes of the same width, direction and polarity two stripe widths either way. The time
on screen MUST be tested separately from the pulse interval. ADR 0455 records this
interpretation.

#### Scenario: A pan shows a pulse across three samples of movement

- **WHEN** 588 of 1920 columns show period-20 stripes that move three pixels per frame while
  the light stripes go from 255 to 195 and back in ten frames at 15 or 30 frames per second
- **THEN** each of the four pattern checks MUST fail for a changing pattern

#### Scenario: A pan over differently lit panels with a fixed column

- **WHEN** the displayed stripes move three samples per frame and pulse across more than a
  quarter of the frame as a pan replaces part of each panel
- **THEN** the pattern MUST count as changing with or without a fixed column beside it

#### Scenario: A pulse affects only half of the patch

- **WHEN** only the first 294 columns of the 588-column patch pulse at 15 frames per second
- **THEN** the pattern checks MUST pass

#### Scenario: A drift with fixed levels

- **WHEN** the same stripes move three pixels per frame and stay at 255 and 20
- **THEN** the pattern checks MUST pass

#### Scenario: One stripe appears to pulse as others of different levels move past

- **WHEN** the same period-20 stripes move 23 pixels per frame and the light stripes have
  steady levels that vary along the row over ten pairs
- **THEN** the pattern checks MUST pass

#### Scenario: A drifting thin stripe has a changing peak

- **WHEN** stripes in the 588-column patch have three- and four-sample peaks and a gap widens
  as one group moves half a pixel per frame and the other moves one and a half
- **THEN** the pattern checks MUST pass

#### Scenario: A shift retains just over half a stripe

- **WHEN** a stripe seven samples wide shifts three samples and all other matching conditions hold
- **THEN** the pulse track MUST follow the stripe

#### Scenario: A shift retains exactly half a stripe

- **WHEN** the stripe is six samples wide instead and shifts three samples
- **THEN** the pulse track MUST reset
