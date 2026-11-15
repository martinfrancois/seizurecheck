# pattern-analysis Specification

## Purpose
How the analysis core finds regular patterns in the frames of one video and turns them into
failures and warnings per rule set: the band of periods, the time on screen, motion, the pattern
area, and the work shared between rule sets. The limits themselves belong to the capability of
each standard.

## Requirements

### Requirement: Patterns are found as the pattern model specifies

The analysis core SHALL find regular patterns as `docs/architecture/pattern-model.md` specifies:
chains of edges that reach the rule set's critical difference along rows, columns and both
diagonals, periods in the band of 0.41 to 18.5 cycles per degree under the viewing condition,
neighbouring periods within 3/8, and stripes that continue on 7/10 of the neighbouring line.
Checkerboards SHALL NOT count; the motion requirement below says which patterns flow.

#### Scenario: A portrait frame

- **WHEN** still upright stripes with a period of 5 pixels fill a 1080 by 1920 frame under the
  default viewing condition, which fits it to a 1920 by 1080 display
- **THEN** the video passes, because the period is 21.4 cycles per degree, and with a period of 6
  pixels, 17.9 cycles per degree, it fails

#### Scenario: A 4:3 frame

- **WHEN** still upright stripes with a period of 20 pixels cover 768 by 810 pixels of a 1440 by
  1080 frame, exactly 40% of it, or 769 by 810
- **THEN** the first passes and the second fails

### Requirement: The synthetic set gives its expected verdicts

Every test of `docs/research/data/pattern-synthetic-set.json` SHALL give its expected verdict
under each rule set psecheck checks, and raise the warnings the test names.

#### Scenario: The synthetic set

- **WHEN** each of the 118 tests of the set is analysed against ITU-R BT.1702-3, Ofcom, ISO
  9241-391 and the NHK/JBA guideline
- **THEN** every verdict is the one the set expects, and every warning the set names is raised

### Requirement: A pattern counts once it has been on screen for half a second

A pattern pixel SHALL count once the frame that shows it ends 0.5 s or more after the first frame
that showed it there, on exact timestamps. A frame SHALL end where the next one begins, and the
last frame after the time between the last two frames. An absence shorter than 0.5 s SHALL keep
the pixel's first frame and make it a flashing pattern.

#### Scenario: One frame short of half a second at each frame rate

- **WHEN** stripes over 50.4% of the frame are shown for 11 frames at 24 frames per second, 12 at
  25, 14 at 30,000/1,001, 24 at 50 or 29 at 60, then black
- **THEN** the video passes, with the warning for a short pattern under ITU-R BT.1702-3, Ofcom
  and the NHK/JBA guideline

#### Scenario: The first frame at or over half a second

- **WHEN** the same stripes are shown for 12 frames at 24 frames per second, 13 at 25, 15 at
  30,000/1,001, 25 at 50 or 30 at 60
- **THEN** the video fails under ITU-R BT.1702-3, Ofcom, ISO 9241-391 and the NHK/JBA guideline,
  with no warning

### Requirement: Motion sorts each tile into stationary, changing or flowing

Each tile SHALL be stationary, changing or flowing by the light-dark flips of its pattern pixels
and the moves of their stripes' ends within the last 0.5 s, as the section "Motion" of the
pattern model specifies. Flowing tiles SHALL count toward no limit. A tile whose stripes move to
and fro SHALL be changing down to a move of one sample, and a stripe move alone SHALL NOT make a
tile flow, an interpretation that ADR 0179 records.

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

### Requirement: A pattern failure

A pattern failure SHALL be one unbroken span of frames at which a pattern of one kind, stationary
or changing, is over its limit. It SHALL hold the clause, whether the clause is a recommendation,
the first and last frame, the onset, the largest area with the frame's pixels and the limit, the
bounds, the most stripe pairs, the shortest and longest period in pixels and in cycles per
degree, and the pixels with even periods. A rule set SHALL fail when it has a pattern failure.

#### Scenario: Still stripes over the whole frame

- **WHEN** still upright stripes with a period of 20 pixels fill the frame for 16 frames at 30
  frames per second
- **THEN** ITU-R BT.1702-3, Ofcom, ISO 9241-391 and the NHK/JBA guideline each fail with one
  stationary pattern failure, only the one of ISO 9241-391 says its clause is a recommendation,
  and WCAG 2.3.1 and the Trace proposal pass with none

### Requirement: Pattern warnings

The warnings SHALL be patterns that add up, an uncounted pattern, a flowing pattern and, where
the text does not state the time on screen, a short pattern, each over 25% of the frame, with its
span. A warning SHALL NOT change a verdict. A short pattern SHALL be one that left: when its
pattern pixels are on screen over 25% of the frame at the first frame after the span, no warning
is raised.

#### Scenario: Two changing patterns that add up

- **WHEN** two patterns of 15.3% each reverse their contrast once a second, 406 pixels apart
- **THEN** each rule set passes with the warning for patterns that add up

#### Scenario: A checkerboard and binary noise

- **WHEN** a checkerboard of 20-pixel squares covers 30.6% of the frame for 16 frames at 30
  frames per second, or binary noise covers the whole frame
- **THEN** each rule set passes with the warning for an uncounted pattern, and a checkerboard
  shown for 14 frames raises none

#### Scenario: A pattern that stays

- **WHEN** still stripes over 30.6% of the frame stay on screen
- **THEN** each rule set passes with no warning

### Requirement: Rule sets with equal parameters share the work

Rule sets whose pattern parameters are equal SHALL share one pass of the pattern check, and the
result of a rule set SHALL be the same alone as together with others. The pattern check SHALL
read the luminance the flash check reads and change no flash result.

#### Scenario: Flash results on Trace's test media

- **WHEN** Trace's test media are analysed against the six rule sets
- **THEN** the digests of their flash results are those from before the pattern check

### Requirement: A pattern's area does not depend on where it lies against the tiles

A tile that fails the coherence test only because it holds a pattern's last lines SHALL count
toward the pattern whose lines it continues, and SHALL NOT join two patterns into one, as the
pattern model specifies. This is an interpretation, recorded in
`docs/adr/0175-a-tile-at-the-edge-of-a-pattern-counts-toward-the-pattern-next-to-it.md`.

#### Scenario: The last tile row holds two rows of a changing pattern

- **WHEN** upright stripes with a period of 20 pixels cover 650 by 798 pixels of a 1920 by 1080
  frame from column and row 100, 25.01% of it, and reverse in contrast every 8 frames
- **THEN** the video fails under ITU-R BT.1702-3, Ofcom, ISO 9241-391 and the NHK/JBA guideline

#### Scenario: A changing pattern on both sides of 25% off the tile edges

- **WHEN** reversing upright stripes cover 888 by 584 pixels from column and row 106, 25.009%
  of a 1920 by 1080 frame, or 681 by 761 pixels, 24.992%
- **THEN** the first fails under the four rule sets and the second passes

#### Scenario: A stationary pattern on both sides of 40% off the tile edges

- **WHEN** still stripes, upright, level or at 45 or 30 degrees, cover 1,428 by 581 pixels from
  column 110 and row 126, 40.011% of a 1920 by 1080 frame, or 1,556 by 533 pixels from column
  and row 110, 39.996%
- **THEN** the first fails under the four rule sets and the second passes

#### Scenario: An edge tile between two patterns

- **WHEN** a tile that holds the last lines of one pattern also lies beside a second pattern
- **THEN** its pixels count toward the pattern whose lines it holds, and the two stay separate
  patterns

### Requirement: A pattern's motion does not depend on where it lies against the tiles

A tile that holds only the first or last pixels of a pattern's stripes SHALL be changing when the
pattern reverses in contrast or oscillates, and SHALL stay flowing when the pattern drifts, as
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
