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
- **THEN** the video passes, because the period is 20.1 cycles per degree, and with a period of 6
  pixels, 16.8 cycles per degree, it fails

#### Scenario: A 4:3 frame

- **WHEN** still upright stripes with a period of 20 pixels cover 768 by 810 pixels of a 1440 by
  1080 frame, exactly 40% of it, or 769 by 810
- **THEN** the first passes and the second fails

#### Scenario: A checkerboard of the smallest squares

- **WHEN** a still checkerboard of squares of 2 pixels fills a frame of 64 by 36, 128 by 72, 256
  by 144, 640 by 360, 1280 by 720 or 1600 by 900 pixels for 16 frames at 30 frames per second,
  so that its period along the diagonals lies in the band
- **THEN** each rule set passes with the warning for an uncounted pattern, and still lines one
  pixel wide at 45 degrees, light on every fourth diagonal, fail on the same frames

#### Scenario: Two levels just under the critical difference

- **WHEN** the darkest and the brightest pixel of a row, a column or a diagonal lie 19.999 cd/m2
  apart under ITU-R BT.1702-3, the darker one below 160 cd/m2, where the critical difference is
  20 cd/m2, and a pixel with a level between the two follows
- **THEN** there is no stripe edge among these pixels, and the area of a pattern is the one that the
  exact luminance of every pixel gives

### Requirement: A stripe that the side of a pattern cuts joins its chain

A chain SHALL take, at each end, one stripe that the side of a pattern cuts to any width no wider
than its neighbour of the same sense, whatever the tolerance of 3/8 says of its period, and the
stripe SHALL count toward the chain's area and not toward its pairs, mean period or evenness.
The frame's edges keep their own rule. ADR 0219 records this interpretation.

#### Scenario: A stripe that the side of a pattern cuts

- **WHEN** upright stripes with a period of 120 pixels cover 888 by 584 pixels of a 1920 by 1080
  frame from column and row 106, 25.009% of it, so that the side of the rectangle cuts the first
  stripe to 15 pixels, and move to and fro by a pixel each way once a second, or the same turned
  to level stripes
- **THEN** the video fails under the four rule sets, because the stripe cut to 14 pixels stays
  part of the pattern

### Requirement: The synthetic set gives its expected verdicts

Every test of `docs/research/data/pattern-synthetic-set.json` SHALL give its expected verdict
under each rule set seizurecheck checks, and raise the warnings the test names.

#### Scenario: The synthetic set

- **WHEN** each of the 118 tests of the set is analysed against ITU-R BT.1702-3, Ofcom, ISO
  9241-391 and the NHK/JBA guideline
- **THEN** every verdict is the one the set expects, and every warning the set names is raised

### Requirement: A pattern counts once it has been on screen for half a second

A pattern pixel SHALL count once the frame that shows it ends 0.5 s or more after the first frame
that showed it there, on exact timestamps. A frame SHALL end where the next one begins, and the
last frame where the file says it ends, or after the time between the last two frames where the
file says nothing, as ADR 0214 records. An absence shorter than 0.5 s SHALL keep the pixel's first
frame and make it a flashing pattern, unless grey code values show its stripes unchanged
(ADR 0292).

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

#### Scenario: A last frame held until half a second

- **WHEN** stripes over 50.4% of the frame are shown in two frames at 0 and 33 ms, and the video
  states that its last frame ends at 500 ms
- **THEN** the video fails under ITU-R BT.1702-3, Ofcom, ISO 9241-391 and the NHK/JBA guideline
- **AND** with the end at 499 ms, or with no end stated, it passes, with the warning for a short
  pattern under ITU-R BT.1702-3, Ofcom and the NHK/JBA guideline

#### Scenario: The last frame of an animated image held for half a second

- **WHEN** an animated PNG shows black for 2.2 s, then stripes over the whole frame for 1/2 s,
  played as a loop
- **THEN** it fails under ITU-R BT.1702-3, Ofcom, ISO 9241-391 and the NHK/JBA guideline
- **AND** with the stripes held for 49/100 s it passes: the stripes the loop ends with last their
  own 0.49 s, not the 2.2 s since the frame before

#### Scenario: Stationary stripes that ripple for a frame

- **WHEN** upright stripes with a period of 20 pixels between code values 255 and 0 cover 29.2%
  of a 1920 by 1080 frame for 60 frames, and twice a second the two middle samples of every
  light stripe fall to 235 for one frame
- **THEN** the video passes under the four rule sets: the pixels that return after such a frame
  make no flashing pattern

### Requirement: After a time range the last frame read ends with the margin after it

After a frame past a time range's margin stopped the analysis, the last frame read SHALL end at
the end of the margin after the range, rounded up to a whole tick, as in a video that holds only
the frames read. ADR 0214 records this.

#### Scenario: The last frame read after a time range

- **WHEN** stripes over 50.4% of the frame are shown at 0 and 33 ms and black at 2 s, and the
  analysis reads the range from 0 to 100 ms with no margin before and 400 ms after
- **THEN** the stripes last until 500 ms, the end of the margin, and the video fails under
  ITU-R BT.1702-3, Ofcom, ISO 9241-391 and the NHK/JBA guideline
- **AND** with a margin after of 399 ms it passes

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

#### Scenario: Bright stripes for half a second

- **WHEN** a video at 25 frames per second turns from dark grey to still stripes whose darker
  stripes are above 160 cd/m² and shows them for 13 frames
- **THEN** it fails the NHK/JBA guideline for a pattern and passes ITU-R BT.1702-3
- **AND** both results are the same for each rule set alone and for both together, on any number of
  threads

#### Scenario: Stripes whose edges go over a level between light and dark

- **WHEN** level stripes with a period of 32 rows cover a 16,400 by 256 frame at 25 frames per second
  for 14 frames, their light stripes are at 200 cd/m², their dark ones at about 159 cd/m² and the row
  at each edge at about 177 cd/m²
- **THEN** the video fails ITU-R BT.1702-3 and the NHK/JBA guideline for a pattern
- **AND** each result is the same for the rule set alone and for all six together, one frame at a
  time and in batches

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

### Requirement: A tile is changing when the edges of its neighbourhood turn

A tile SHALL be changing when its neighbourhood edges move one way and later the other,
however long apart, in one frame or over 0.5 s, or its stripes have no end nearer than 65,535
samples. It SHALL NOT flow unless edges moved with its flips within 0.5 s. ADR 0167 and
ADR 0220 record these interpretations; the pattern model's Motion section specifies them.
ADR 0269 additionally governs retained instantaneous reversals.
Per ADR 0292 a stationary tile whose edges are shown in place reads no turn.

#### Scenario: Stripes that oscillate once a second over a quarter of the frame

- **WHEN** upright stripes with a period of 40 pixels cover 325 by 400 pixels of a 960 by 540
  frame, 25.08% of it, and move to and fro by up to half a pixel each way once a second, at
  every frame rate of the tests, from 24,000/1,001 to 120 frames per second
- **THEN** the video fails under the four rule sets

#### Scenario: Stripes that oscillate once a second over exactly a quarter of the frame

- **WHEN** the same stripes cover 324 by 400 pixels, exactly 25% of the frame
- **THEN** the video passes under the four rule sets

#### Scenario: Two moves more than half a second apart

- **WHEN** upright stripes with a period of 8 or 40 pixels over 30.6% of a 640 by 360 frame move
  forward by one pixel and, 1.5 s later, back
- **THEN** the video fails under the four rule sets, and it passes when the stripes do not move
  back

#### Scenario: Stripes that change width in place

- **WHEN** the light stripes of upright stripes with a period of 20 or 120 pixels over 1,440 by
  720 pixels of a 1920 by 1080 frame grow by up to 1, 2 or 5 pixels on each side and shrink
  back once every 10 frames
- **THEN** the whole pattern, 1,036,800 pixels, is a changing pattern under ITU-R BT.1702-3

#### Scenario: A pattern that zooms in and out

- **WHEN** upright stripes with a period of 20, 48 or 120 pixels between code values 120 and 60
  over 30.6% of a 1920 by 1080 frame are scaled about the middle of the pattern so that its sides
  move by up to 5 or 10 pixels and back once every 10 or 30 frames, with edges drawn to a
  fraction of a pixel
- **THEN** the video fails under the four rule sets

#### Scenario: Halves that move opposite ways

- **WHEN** the upper half of upright stripes with a period of 20 or 120 pixels over 30.6% of the
  frame jumps a pixel forward while the lower half jumps a pixel back, and both return 15 frames
  later
- **THEN** the video fails under the four rule sets

#### Scenario: Bands that move opposite ways

- **WHEN** upright stripes with a period of 120 pixels over 30.6% of the frame are cut into level
  bands of 24 or 48 rows, every other band jumps a pixel forward while the bands between jump a
  pixel back, and all return 15 frames later
- **THEN** the video fails under the four rule sets

#### Scenario: A supported observed turn is still read after half a second

- **WHEN** the left and right halves of upright period-10 stripes over 31.25% of a 960 by 540
  frame each move one pixel and return more than half a second later, with the two returns
  less than half a second apart or exactly half a second apart
- **AND** both observed reversals retain the support needed for extra lifetime
- **THEN** the video MUST fail in both cases, because the former half-second boundary is
  inside the extended lifetime

#### Scenario: A supported observed turn is read for one second

- **WHEN** the left and the right half of upright stripes with a period of 10 pixels over
  31.25% of a 960 by 540 frame each move a pixel and, more than 0.5 s later, back, the right
  half later than the left, at every frame rate of the tests and at variable frame times
- **AND** both observed reversals retain their corresponding stripe support
- **THEN** the video MUST fail when the right half's observed move back occurs less than
  1 s after the left half's observed move back, and MUST pass when they occur exactly 1 s apart
- **AND** the observation timestamps, rather than following-frame timestamps, determine expiry

#### Scenario: A slow pan across slanted stripes

- **WHEN** stripes with a period of 12 pixels at 30 degrees over a whole 640 by 360 frame pan
  by 0.6 periods a second for 1.5 s, at every frame rate of the tests and at variable frame
  times
- **THEN** the video passes under the four rule sets with a warning of a flowing pattern

#### Scenario: A pan across stripes halfway between two scan directions

- **WHEN** stripes with a period of 12 pixels turned by 22.5 degrees, halfway between the rows
  and a diagonal, or by the same angle the other way, pan by one pixel a frame over a whole 1920
  by 1080 frame
- **THEN** the video passes under the four rule sets with a warning of a flowing pattern

#### Scenario: Stripes wider than the frame map reaches

- **WHEN** stripes 540 pixels wide beside stripes of 40 over 37.0% of a 3840 by 2160 frame, on a
  screen of 1,600 by 900 mm seen from 5,760 mm, move to and fro by 2 pixels every 10 frames
- **THEN** the video fails under the four rule sets, and it passes when the stripes stay

#### Scenario: Still fine stripes with soft edges under noise

- **WHEN** still upright stripes with a period of 8 pixels between code values 120 and 60, each
  edge a ramp 2 pixels wide, cover half of the frame under noise with a standard deviation of
  2.8 code values
- **THEN** the video fails under the four rule sets, under ITU-R BT.1702-3 as a stationary
  pattern with no changing failure, and no part of the pattern flows

#### Scenario: A still pattern whose edges get sharper and softer

- **WHEN** still upright stripes with a period of 20 pixels between code values 120 and 60, or
  255 and 0, cover 30.6% of the frame for 60 frames, and the pixels on either side of each edge
  lie a quarter of the way to the other stripe's code value in the first 15 frames of every 30
  and at their own stripe's value in the rest
- **THEN** the video passes under the four rule sets, because the middle between the two stripes
  stays where it is, as ADR 0207 records

#### Scenario: Slanted stripes that move too few edges in a frame

- **WHEN** stripes at 30 degrees over 1,440 by 720 pixels of a 1920 by 1080 frame move to and
  fro, with a period of 20 pixels by half a pixel each way once a second, or with a period of
  120 pixels by a pixel each way once in 3 seconds
- **THEN** all but a hundredth of the pattern is a changing pattern under ITU-R BT.1702-3

#### Scenario: Sampled diagonal boundaries reverse at different times

- **WHEN** black and white stripes at 45 degrees with period 120 pixels occupy a 1008 by 720
  rectangle at column and row 96 of a 1920 by 1080 frame, on grey 128, and oscillate by half a
  pixel each way with a 60-frame triangle cycle for 150 frames at 30 frames per second
- **THEN** all four pattern rule sets MUST report an actual changing-pattern failure with
  area greater than 518400 pixels

#### Scenario: Stationary stripes whose edge samples cross the middle

- **WHEN** upright stripes with a period of 20 pixels between code values 255 and 0 cover 29.2%
  of a 1920 by 1080 frame for 60 frames, the sample at each edge lies on one side of the middle
  between the stripes in the first 15 frames of every 30 and on the other side in the rest, and
  the light sample beside it changes by as much the other way, so that the code values around
  each edge add up to the same in every frame
- **THEN** the video passes under the four rule sets

#### Scenario: The same stripes moved by an eighth of a pixel

- **WHEN** the picture of those stripes also lies an eighth of a pixel further along the rows in
  the last 15 frames of every 30
- **THEN** the video fails under the four rule sets

#### Scenario: Lines that go a pixel opposite ways

- **WHEN** upright stripes with a period of 20 pixels cover 28.1% of a 1920 by 1080 frame for 60
  frames, and the stripes of every other band of 8 rows, or of every other single row, go a
  pixel one way and those of the bands or rows between them a pixel the other way, every 15
  frames in one frame or in four, or once at frame 30
- **THEN** the video fails under the four rule sets: the sums of a tile cancel, and the window
  of each edge shows how far it went

### Requirement: The frame map reaches every end of a stripe on its line

The analysis core SHALL hold, for each pixel of a stripe, the distance to each end of the stripe
up to 65,534 samples and the mean period of its chain up to 65,535.9375 pixels, so that on a
line shorter than 65,536 samples every end of a stripe is in reach and every period is held in
full. ADR 0434 records this.

#### Scenario: Still stripes wider than 510 pixels

- **WHEN** still upright black and white stripes of 1,400 or of 1,440 pixels a pair fill a 7680
  by 240 frame for 16 frames at 30 frames per second, with no viewing condition stated
- **THEN** ITU-R, Ofcom and NHK/JBA each fail for a stationary pattern and for nothing else, and
  ISO, which needs nine pairs, passes

#### Scenario: A period longer than 4,096 pixels

- **WHEN** still upright black and white stripes of 5,000 pixels a pair fill a 30,000 by 64
  frame for 16 frames at 30 frames per second, with no viewing condition stated
- **THEN** ITU-R, Ofcom and NHK/JBA each fail for a stationary pattern whose shortest and longest
  stripe period are 5,000 pixels, and ISO passes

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

#### Scenario: A last step that only NHK/JBA counts

- **WHEN** still upright stripes 32 pixels wide cover 29.6% of a 960 by 540 frame at 25 frames per
  second for 13 frames, and their light stripes go from about 100 cd/m² to 200 cd/m² in the 12th
  of them and to about 165 cd/m² in the 13th
- **THEN** the video fails the NHK/JBA guideline for a changing pattern and passes the other five
  rule sets
- **AND** each result is the same for the rule set alone and for all six together, one frame at a
  time and in batches

#### Scenario: A last step that only ITU-R BT.1702-3 counts

- **WHEN** still level stripes two rows wide cover 29.6% of a 480 by 270 frame at 25 frames per second
  for 13 frames, and their light stripes go from 200 cd/m² to about 135 cd/m² in the 12th of them and
  to one row of about 165 cd/m² and one of 200 cd/m² in the 13th
- **THEN** the video fails ITU-R BT.1702-3 for a changing pattern and passes the NHK/JBA guideline
- **AND** each result is the same for the rule set alone and for all six together, one frame at a
  time and in batches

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

### Requirement: A turned square lattice of separated dots forms rows

The analysis core SHALL count discernible rows in the full-frame two-tone square dot lattices
specified below under the applicable pattern rule. Ofcom Annex 1 (2017), paragraphs 5 and 5.1,
and ITU-R BT.1702-3, Annex 1, Guideline 2, include rows of repeated elements. ADR 0237 records
the detector's interpretation and limits. ADR 0245 supplies its dot-row coherence decision.
ADR 0093 supplies the NHK/JBA limits and the separate
stationary pair count for ISO 9241-391:2016.

#### Scenario: Stationary rows between the scan directions

- **WHEN** round white dots 10 pixels wide repeat every 20 pixels on black in a 1920 by 1080
  frame turned by 12 degrees for 16 frames at 30 frames per second
- **THEN** ITU-R, Ofcom, ISO and NHK/JBA each report a stationary pattern failure

#### Scenario: Fine rows between the scan directions

- **WHEN** dots of diameter 3.5 pixels repeat every 7 pixels along direction (1002, 213)
  across a 640 by 360 frame for one second
- **THEN** all four pattern rule sets MUST report a stationary pattern failure

#### Scenario: Different pitches and phases

- **WHEN** stationary rows fill a 640 by 360 frame at angles of -17, 22.5 and 32 degrees,
  with respective pitches of 16, 24 and 28 pixels, dot diameters of half a pitch and offsets
  along the row of 3, 9 and 15 pixels
- **THEN** each of the four rule sets fails, including for dark dots on a light background

#### Scenario: A smaller stationary pattern

- **WHEN** the 12-degree arrangement covers a 320 by 216 rectangle in a 640 by 360 frame
- **THEN** each rule set passes

#### Scenario: A sparse grating

- **WHEN** stationary slanted stripes repeat every 20 units of the coordinate twice the column
  plus the row, with 5 light units per period, across a 640 by 360 frame
- **THEN** all four rule sets report a pattern failure

#### Scenario: Fine dots at two subpixel phases

- **WHEN** a 640 by 360 black frame holds white round dots for one second with basis
  (943, -400), pitch 3072 and diameter 1536 in units of 1/1024 pixel
- **AND** the two lattice coordinates have offsets (371, 5811) or (6598, 2013)
- **THEN** all four pattern rule sets MUST report a stationary pattern failure

#### Scenario: Fine dots below the stationary area limit

- **WHEN** that fine-dot arrangement occupies a 320 by 216 rectangle in a 640 by 360
  frame for one second
- **THEN** all four pattern rule sets MUST pass

#### Scenario: Excluded textures retain their verdicts

- **WHEN** the existing checkerboard and binary-noise controls are analysed
- **THEN** their verdicts and uncounted-pattern warnings MUST retain their expected values

### Requirement: Fine gratings retain coherence between scan directions

The analysis core SHALL report the full-frame fine gratings below as stationary pattern
failures under all four pattern rule sets. Ofcom Annex 1 (2017), paragraphs 5 and 5.1,
and ITU-R BT.1702-3, Annex 1, Guideline 2, include discernible regular patterns in any
orientation. ADR 0093 supplies the NHK/JBA and ISO readings.
ADR 0247 records the coherence measurement.

#### Scenario: Fine grating at both reported phases

- **WHEN** a 640 by 360 frame holds a black/white grating for one second whose white
  pixels satisfy abs((400*x + 943*y + phase) modulo 3072 - 1536) <= 768
- **AND** phase is 5811 or 2013
- **THEN** all four pattern rule sets MUST report a stationary pattern failure

#### Scenario: A fine grating below the stationary area limit

- **WHEN** the same grating occupies a 320 by 216 rectangle in a 640 by 360 frame
- **THEN** all four pattern rule sets MUST pass

#### Scenario: Excluded textures

- **WHEN** the existing checkerboard and binary-noise controls are analysed
- **THEN** their verdicts and uncounted-pattern warnings MUST retain their expected values

### Requirement: Extra turn memory retains the observed stripe support

Eligible reversals MUST use matching direction, edge kind and vote scope, with continuous
bidirectional support correspondence. A break MUST end eligibility; returning support or
aggregate refresh MUST NOT renew it. Turns MUST be read and expire from their observation
frame under ADR 0274. ADR 0269 records the geometric interpretation, not semantic scene identity.

#### Scenario: A surviving fragment beside replacement stripes

- **WHEN** the scanner admits new row-primary stripe intervals after part of a tile's original
  support disappears, while another row-primary fragment stays unchanged
- **THEN** the new intervals MUST NOT inherit extra lifetime from the old reversal
- **AND** the legacy half-second path retains its duration and support rules, with same-frame
  consumption and observation-time expiry as specified by ADR 0274

#### Scenario: A stripe crosses the vote-region boundary

- **WHEN** corresponding complete stripe intervals cross the fixed vote-region edge within the
  existing correspondence tolerance and remain uniquely matched in both directions
- **THEN** that boundary crossing alone MUST NOT break extra eligibility
- **AND** the vote region MUST NOT expand

#### Scenario: Different kinds or scopes supply opposite votes

- **WHEN** opposite observations use different edge kinds or different selected scopes
- **THEN** those observations MUST NOT combine into a reversal with extra lifetime

#### Scenario: A neighbourhood observation interrupts an own-tile pair

- **WHEN** an own-tile observation is followed by a neighbourhood observation and then an
  opposite own-tile observation of the original edge kind and direction
- **AND** the own-tile support corresponds continuously throughout
- **THEN** the own-tile observations MUST form an eligible reversal with extra lifetime

#### Scenario: A neighbourhood event follows an own-tile event

- **WHEN** a continuously supported own-tile reversal is followed by a neighbourhood reversal
  along the same direction, then correspondence breaks only in a neighbour
- **THEN** the neighbourhood event MUST lose extra eligibility
- **AND** the own-tile event MUST remain readable until its original expiry while its own
  support still corresponds

#### Scenario: A pulse aggregate refreshes without a new observed reversal

- **WHEN** an old pulse refreshes an aggregate mark after its original stripes are replaced
- **THEN** the refresh MUST NOT create or renew extra observed-turn lifetime

#### Scenario: Duplicate frames in a held-picture interval

- **WHEN** period-10 stripes occupy columns 50 through 349 of a 960 by 540 frame on grey 128
- **AND** their left half shifts one sample during 100..300 ms and their right half during
  200..1600 ms, ending at 2700 ms
- **AND** sparse frames occur at 0, 100, 200, 300, 1500, 1600, 1700, 2000, 2500 and 2600 ms
- **THEN** all four pattern rule sets MUST pass
- **AND** adding pixel-identical frames every 100 ms MUST preserve those verdicts

#### Scenario: A current reversal needs no following duplicate frame

- **WHEN** current-frame edge observations establish a supported reversal
- **THEN** the current frame's endpoint readings MUST include that completed reversal
- **AND** current-window agreement MUST be read from the completed current window
- **AND** current-frame motion counts and marks MUST be complete before endpoint readings
  determine classification
- **AND** history updates MUST occur once per frame; reading completed marks MUST NOT update
  movement or pulse history

#### Scenario: Observations reach their retention boundary

- **WHEN** an instantaneous reversal reaches an age of exactly 1 s, or an aggregate or pulse
  mark reaches an age of exactly 0.5 s
- **THEN** that observation MUST no longer be readable
- **AND** it MUST remain readable before that age while its required support persists
- **AND** adding a later duplicate frame MUST NOT extend that observation's lifetime

#### Scenario: Previously qualified slow oscillations

- **WHEN** half-pixel diagonal period-120 stripes cover rect(96,96,1008,720) in a 1920 by 1080
  frame at 30 fps, with a 60-frame or 90-frame cycle
- **THEN** the qualified 150-frame and 225-frame fixtures respectively MUST fail all four
  pattern rule sets

### Requirement: Pattern range context includes finite turn retention

Computed range margins MUST include at least the pattern time on screen plus the longest finite
motion retention. They MUST preserve any larger flash margin and the from-start policy.
Pattern results at a range boundary retain the documented dependence on earlier observations;
this finite margin does not establish whole-video equivalence for arbitrary pattern history.

#### Scenario: A custom pattern exposure determines the finite margin

- **WHEN** a rule set has a 2.5-second pattern exposure, one-second turn retention and smaller
  finite flash context, with from-start disabled
- **THEN** its computed margin before the range MUST be 3.5 seconds

#### Scenario: All relevant observations are supplied

- **WHEN** fixed or variable timestamps place both opposing observations and their continuous
  stripe support inside the supplied context before the selected range
- **THEN** the range MUST retain the corresponding whole-analysis failure endpoints clipped
  to the selected frames

### Requirement: Cached stripe levels use the matched preceding scan sample

A cached stripe level MUST come from the matched preceding sample on the same scan line.
At a row boundary, reuse MUST read the preceding row rather than an older row. A skipped
predecessor or a new band MUST trigger fresh level calculation when reuse is unavailable.
ADR 0272 records this implementation correction; stripe-level and pulse thresholds are unchanged.

#### Scenario: First-column dark stripe after a bright stripe

- **WHEN** scanner-generated horizontal four-sample stripes alternate 200 and 0 cd/m² in a 64×128 plane, and the admitted column-zero dark stripe starts at row 4
- **THEN** its levels at rows4 and5 MUST both be 0, including when the cached level two rows earlier is 200

#### Scenario: Skipped predecessor and independent band start

- **WHEN** a vertical or diagonal stripe reaches a new row and its preceding sample was skipped or lies outside the current band's cached rows
- **THEN** the pixel MUST compute the level from its stripe's samples rather than reuse an older row's entry

#### Scenario: Direction and stripe matching remain required

- **WHEN** a cached predecessor does not match the pixel's stripe under the existing geometry rules
- **THEN** the pixel MUST retain the existing fresh-calculation or no-level behavior

### Requirement: Bounded flat stripes can corroborate a change of direction

Under the interpretation in ADR 0281 the pattern check SHALL count a mature pixel as changing where both its row and column place it between locally moving stripe edges on a reversing run. The native map, pair counts, exposure, components and area limits govern admission.

#### Scenario: A line supplies comparable edges

- **WHEN** at least two complete pairs of adjacent constant plateaus alternate between the same two levels at critical contrast and all internal edge positions admit a common pitch under strict one-sample quantization bounds
- **THEN** the observed boundaries delimit a run
- **AND** a third level or failed spacing inequality ends the run

#### Scenario: A bounded interval owns the turn

- **WHEN** successive runs have the same levels, count and polarity order, intersecting feasible pitch, and unique same-polarity boundary matches within one sample in both directions
- **AND** nonzero displacements agree in sign and reverse the previous observed direction
- **THEN** a stripe reads the reversal only if both its ends moved on the incoming or outgoing leg
- **AND** repeated held pictures preserve the observed turn date
- **AND** missing correspondence, conflicting displacement or one second without movement clears the history

#### Scenario: Four-second diagonal oscillation

- **WHEN** a 1008×720 grating at 45 degrees in a 1920×1080 frame oscillates by half a pixel each way with a four-second cycle and a 120-pixel period, under a viewing condition stated as 3.2 picture heights
- **THEN** the four pattern rule sets fail on the changing area

#### Scenario: A stationary center surrounded by moving stripes

- **WHEN** only the outer sixth on each side of the same grating moves
- **THEN** the supplemental reading owns no pixels in the held center and all four standards pass

#### Scenario: A moving stripe next to stationary unequal stripes

- **WHEN** the upper half oscillates while the lower half has stationary unequal stripes whose light plateau changes by one code value
- **THEN** the supplemental reading owns no stationary stripe and all four standards pass

#### Scenario: Local observations expire

- **WHEN** both axes last observed a qualifying turn less than one second ago
- **THEN** the bounded stripe is eligible while its correspondence and local edge movement hold
- **WHEN** a required turn is exactly one second old
- **THEN** that observation contributes no supplemental area

#### Scenario: The wider oscillation stops

- **WHEN** the 1120×720 diagonal grating reverses at frame 60 and freezes at frame 120 in the 30-frame-per-second stop drawing, under a viewing condition stated as 3.2 picture heights
- **THEN** the additional Changing interval covers zero-based frames 64–88 and joins the first historical interval
- **AND** the historical intervals 89–92, 95–96, 99 and 101–104 retain their bounds and no later failure appears

#### Scenario: Report the role of a bounded stripe turn

- **WHEN** bounded stripe turns change mature area at a rule's pair threshold on a reported frame
- **THEN** that rule set lists the interpretation and ADR 0281
- **AND** each failure reports whether it disappears under tile motion alone, independently and with the other evaluated lenient readings

### Requirement: Stationary full-frame stripes with internal texture

A held picture of upright or level stripes of equal width over the whole frame SHALL count as a stationary pattern when the luminance ranges of neighbouring stripes differ critically, light and dark in turn. The stripe period, the pairs and the time on screen from the first identical picture SHALL meet the rule set's limits. Changing and flowing patterns in the picture SHALL keep their motion, and an area SHALL count once. This is an interpretation, recorded in ADR 0283.

#### Scenario: Single-pixel grain inside the stripes

- **WHEN** three identical 640 by 360 frames at 2 fps show alternating ten-pixel stripes with sRGB codes 0 or 100 in each dark stripe and 190 or 255 in each light stripe
- **THEN** all four pattern rules report one stationary failure of 230,400 pixels and 32 pairs from the first frame
- **AND** transposing the picture gives the same observation

#### Scenario: Interior grain produces an extra critical step

- **WHEN** two neighbouring columns inside a dark stripe are uniformly 0 and 100 and the whole stripe retains its original range
- **THEN** the failure still has 32 stripe pairs of ten-pixel stripes
- **AND** the failure disappears under the lenient reading, which counts only stripes whose edges the pattern check follows along scan lines, if their area stays below the limit

#### Scenario: Native pattern pixels already on screen

- **WHEN** a one-code change begins a new hold at frame 20 of a video at 30 frames per second whose stripes are on screen from its first frame
- **THEN** the failure keeps its onset at the first frame and its start at frame 14, which ends 0.5 s after it, and the new hold draws no short-pattern warning

#### Scenario: Overlap inside a stripe

- **WHEN** a single interior sample destroys the critical separation between two stripe ranges, or each column and row spans both ranges of a checkerboard
- **THEN** the repeated picture supplies no full-frame stationary observation

#### Scenario: A shorter exposure or too few pairs

- **WHEN** the same textured stripes last 499 milliseconds
- **THEN** they have no stationary failure
- **WHEN** they last 500 milliseconds
- **THEN** they count under the stationary limits of rules whose pair threshold they meet

#### Scenario: Other patterns in the same video

- **WHEN** a finer pattern reverses within the stripes or a drift repeats pictures between steps
- **THEN** the changing pattern still fails as changing and the drift still counts as flowing

#### Scenario: Motion stops on a clipped stripe

- **WHEN** a translating grating stops with part of a stripe at each side and the picture spans an integral number of periods
- **THEN** the held observation starts at the last step and reaches the stationary limit only after its time on screen

#### Scenario: Native scan chains alone

- **WHEN** a reported frame counts the held full-frame pattern at the stationary limit
- **THEN** the rule set lists the interpretation and ADR 0283
- **AND** the failure says whether it disappears under the lenient reading, alone and together with the other lenient readings seizurecheck evaluates

#### Scenario: The caller changes the rule

- **WHEN** a caller asks for four stationary pairs and 250 milliseconds on screen
- **THEN** four textured pairs qualify at 250 milliseconds and are too short at 249 milliseconds
- **AND** raising the pair threshold to five excludes those stripes

#### Scenario: A dark stripe crosses the bright-state cutoff

- **WHEN** a caller uses an absolute difference below the cutoff and a contrast ratio at and above it
- **THEN** every observed dark sample must qualify against the dimmest light sample under its branch
- **AND** a level absent from the stripe cannot disqualify it

#### Scenario: The measured period is outside the band

- **WHEN** a 360-pixel-high picture under a viewing condition stated as 3.2 picture heights has nine pairs at a period of 50 pixels
- **THEN** the held observation does not count
- **WHEN** it has nine pairs at a period of 48 pixels
- **THEN** the period is in the band and the repeated picture counts
- **WHEN** a 720-pixel-high picture at the default viewing condition has nine pairs at a period of 2 pixels
- **THEN** the held observation does not count, and at a period of 4 pixels it counts

### Requirement: A held rectangle of verified dot rows supplies stationary evidence

Under seizurecheck’s interpretation in ADR 0285, a held two-tone panel SHALL contribute stationary area only from connected rows inside complete cells of one verified in-band square lattice of disks. The detector SHALL use the original contrast, pair, area and exposure limits and date the panel from the first identical picture. It SHALL retain native motion and count overlapping pixels once in area warnings.

#### Scenario: A turned rectangular panel independently exceeds the stationary limit

- **WHEN** the 640 by 360 reproduction from issue 297 holds a 512 by 288 panel with a 20-pixel pitch at 12 degrees for half a second
- **THEN** the four pattern rules report a stationary failure against 230,400 frame pixels
- **AND** the report names the reading that uses whole-frame dot projection alone

#### Scenario: Separated panels have too little occupied area individually

- **WHEN** an eight-pixel gutter separates two subthreshold dot panels in different phases, including a gutter containing an isolated mark
- **THEN** the partial observation supplies no failure across the gutter

#### Scenario: A held panel leaves early

- **WHEN** a verified panel remains on screen for less than the rule's exposure interval
- **THEN** it supplies no stationary failure

### Requirement: The default band takes each end from the distance that is strict for it

Without a stated viewing condition the analysis core SHALL take the fine end of the band from
3 picture heights of the 1920 by 1080 display and the coarse end from 9 picture heights, so
that a stripe pair counts when it is between 0.41 and 18.5 cycles per degree from some distance
between the two. On a screen seen from one stated distance both ends SHALL come from that distance.
This is an interpretation, recorded in ADR 0339 for the coarse end and in ADR 0431 for the fine
end.

#### Scenario: Coarse stripes without a stated viewing condition

- **WHEN** still upright black and white stripes of 160 or of 180 pixels a pair fill a 1920 by
  1080 frame for 16 frames at 30 frames per second, with no viewing condition stated
- **THEN** ITU-R, Ofcom, ISO and NHK/JBA each fail for a stationary pattern
- **AND** with a screen of 480 by 270 mm stated at 864 mm, 3.2 picture heights, each passes

#### Scenario: The pairs bound coarse stripes

- **WHEN** the stripes are 320 pixels a pair, six pairs across the frame, with no viewing
  condition stated
- **THEN** ITU-R, Ofcom and NHK/JBA fail for a stationary pattern and ISO, which needs nine
  pairs, passes
- **AND** with 350 pixels a pair, eleven stripes of which the side of the frame cuts the last,
  the same holds
- **AND** with 384 pixels a pair, ten stripes and five pairs, the four rule sets pass

#### Scenario: Nine pairs under ISO

- **WHEN** the stripes are 214 pixels a pair, nine pairs across the frame, with no viewing
  condition stated
- **THEN** ITU-R, Ofcom, ISO and NHK/JBA each fail for a stationary pattern
- **AND** with 240 pixels a pair, eight pairs, ISO passes and the other three fail for a
  stationary pattern

#### Scenario: Other frame sizes

- **WHEN** still upright stripes of 80 pixels a pair fill a 640 by 360 frame, or still level
  stripes of 300 pixels a pair fill a 1080 by 1920 frame, with no viewing condition stated
- **THEN** ITU-R, Ofcom and NHK/JBA fail each for a stationary pattern, and ISO passes each
  with fewer than nine pairs
- **AND** the 640 by 360 frame passes the four rule sets from a stated 3.2 picture heights

#### Scenario: The band in pixels

- **WHEN** the band is set up for a 1920 by 1080 frame with no viewing condition stated
- **THEN** it reaches from 783/256 to 105,925/256 pixels a pair, and to 114,615/256 along a scan
  line
- **AND** for the same frame on a screen of 480 by 270 mm seen from 432 mm it reaches from
  417/256 to 18,831/256 pixels a pair, as before

#### Scenario: Fine stripes without a stated viewing condition

- **WHEN** still upright bars of 2 and 1 pixels six times and then of 2 and 2 pixels once, a mean
  period of 22/7 pixels, fill a 1920 by 1080 frame for 16 frames at 30 frames per second, with no
  viewing condition stated
- **THEN** ITU-R, Ofcom, ISO and NHK/JBA each fail for a stationary pattern
- **AND** with a screen of 480 by 270 mm stated at 864 mm, 3.2 picture heights, each passes

#### Scenario: The finest stripes that count by default

- **WHEN** still upright stripes of 3 pixels a pair fill a 1920 by 1080 frame for 16 frames at
  30 frames per second, with no viewing condition stated
- **THEN** ITU-R, Ofcom, ISO and NHK/JBA each fail for a stationary pattern
- **AND** bars of 2 and 1 pixels fifteen times and then of 1 and 1 pixel once, a mean period of
  47/16 pixels, pass the four rule sets

### Requirement: A stripe period says its cycles per degree from each default distance

A stripe period SHALL carry its cycles per degree where the fine end of the band is taken and,
where the coarse end comes from another viewing, there as well: the nearest and the farthest
distance, of the default or of a stated range, or for a screen stated by its diagonal the picture
of the video's own shape and the 16:9 screen turned the other way. A screen stated by its width and
height and seen from one distance SHALL give one figure.

#### Scenario: Stripes of 10 pixels a pair in a 640 by 360 frame

- **WHEN** a pattern failure is found on stripes of 10 pixels a pair in a 640 by 360 frame with
  no viewing condition stated
- **THEN** its period is 1.885 cycles per degree from the nearest distance and 5.655 from the
  farthest
- **AND** with a screen of 480 by 270 mm stated at 864 mm it has the 2.011 alone
- **AND** with a screen stated as 24 inches seen from 70 cm it is 1.472 cycles per degree on the
  picture of the video's shape and 2.616 on the 16:9 screen turned the other way

#### Scenario: Stripes of 10 pixels a pair over a range of distances

- **WHEN** the same stripes are found on a screen of 480 by 270 mm seen from 500 to 864 mm
- **THEN** the period is 1.164 cycles per degree from the nearest distance and 2.011 from the
  farthest

### Requirement: A screen stated by its diagonal takes the coarse end from a 16:9 screen turned the other way

For a screen stated by its diagonal, the analysis core SHALL take the fine end of the band from
the picture of the video's own shape at that diagonal, and the coarse end from the video fitted
to a 16:9 screen of that diagonal turned the other way: upright for a landscape or square video,
lying for a vertical one, each side rounded down to a micrometre. This is an interpretation,
recorded in ADR 0442.

#### Scenario: The band of a diagonal in pixels

- **WHEN** the band is set up for a 1080 by 1920 frame on a screen with a diagonal of 685.8 mm
  seen from 700 mm
- **THEN** it reaches from 543/256 to 43,562/256 pixels a pair, and to 47,136/256 along a scan
  line
- **AND** a 1920 by 1080 frame on the same screen gets the same band

#### Scenario: Coarse stripes in a vertical video on a diagonal

- **WHEN** still level black and white stripes of 176 pixels a pair fill a 1080 by 1920 frame
  for 16 frames at 30 or at 25 frames per second, on a screen with a diagonal of 27 inches seen
  from 70 cm
- **THEN** ITU-R, Ofcom, ISO and NHK/JBA each fail for a pattern
- **AND** with stripes of 192 pixels a pair, past 184.1 along a scan line, each passes
- **AND** with the picture of the video's own shape stated as 336.222 by 597.727 mm, the 176
  pixels pass

#### Scenario: Coarse stripes in a landscape video on a diagonal

- **WHEN** still upright stripes of 160 pixels a pair fill a 1920 by 1080 frame on a screen with
  a diagonal of 27 inches seen from 70 cm
- **THEN** ITU-R, Ofcom, ISO and NHK/JBA each fail for a pattern

#### Scenario: A failure names the interpretation

- **WHEN** a pattern fails on a screen stated by its diagonal
- **THEN** the result lists `pattern-coarse-end-on-a-16-9-screen`
- **AND** a result at a size shown at does not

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

### Requirement: Pixels between shifted rows stay in their stripes

The analysis core SHALL return a masked pixel to the pattern with its in-band stripe when its tile
is a pattern or edge tile with an unmasked pixel inside the band and, over that tile and the tiles
beside it along the stripe's direction, at least a quarter of the light and of the dark pixels of
the stripes stay without the masked ones. The primary direction, the coherence test and the
checkerboard test SHALL ignore it. The pattern model defines a masked pixel. ADR 0451 records
this.

#### Scenario: Single rows that go a pixel opposite ways

- **WHEN** upright stripes with a period of 20 pixels cover 28.1% of a 1920 by 1080 frame for 60
  frames, and every other row goes a pixel one way and the rows between them a pixel the other
  way, over four frames every 15 frames, or once at frame 30
- **THEN** the video fails under the four rule sets, as bands of 8 rows do

#### Scenario: Stripes as wide as a tile whose single rows go a pixel opposite ways

- **WHEN** upright stripes with a period of 32 pixels, each of which fills a column of tiles, cover
  28.3% of a 1920 by 1080 frame for 60 frames, and their single rows go a pixel opposite ways over
  four frames every 15 frames, or once at frame 30
- **THEN** the video fails under the four rule sets

#### Scenario: Thin stripes whose single rows or columns go a pixel opposite ways

- **WHEN** upright or level stripes with a period of 12 pixels and light stripes of 4 or 3 cover the
  left third of a 960 by 540 video at 30 frames per second shown at its own size, and once, a
  second after the start, every other line across them goes a pixel one way and the lines between
  them a pixel the other way
- **THEN** the video fails under the four rule sets

#### Scenario: Dots half a pitch apart that jump

- **WHEN** rows of dots with a pitch of 8 or 10 pixels, every other row half a pitch further
  along, cover the left third of a 960 by 540 video shown at 480 by 270 CSS pixels, and jump
  together
- **THEN** the video passes under the four rule sets: every pixel of a dot is masked, so none
  returns

#### Scenario: Single rows half a period apart that go a pixel together

- **WHEN** upright stripes with a period of 20 pixels cover 28.1% of a 1920 by 1080 frame for 60
  frames, every other row lies 10 pixels further along, and all rows go a pixel the same way
  and back every 15 frames, in one frame or in four, or once at frame 30
- **THEN** the video passes under the four rule sets: down each column light and dark alternate
  every row, finer than the band, and no row continues into the next

#### Scenario: A slanted grating finer than the band that jumps

- **WHEN** stripes 40 pixels apart along the rows, each row 5 pixels further along than the one
  above, cover the left third of a 960 by 540 video shown at 320 by 180 CSS pixels for 60
  frames, and jump a pixel and back every 15 frames
- **THEN** the video passes under the four rule sets: across the stripes they lie about 7.8
  pixels apart, finer than the band

### Requirement: The band covers every distance of a stated range

Under a stated range of distances the analysis core SHALL take the fine end of the band from the
nearest distance and the coarse end from the farthest, so that a stripe pair counts when it is
between 0.41 and 18.5 cycles per degree from some distance of the range. For a screen stated by its
diagonal the coarse end SHALL come from the farthest distance on the 16:9 screen turned the other
way. This is an interpretation, recorded in ADR 0590.

#### Scenario: A pattern found only between the two ends

- **WHEN** still upright black and white stripes of 20 pixels a pair fill a 1920 by 1080 frame for
  16 frames, on a screen of 480 by 270 mm
- **THEN** ITU-R, Ofcom, ISO and NHK/JBA each pass from 100 mm and from 6 m
- **AND** each fails over the range from 100 mm to 6 m, and from 1 m alone

#### Scenario: The band of a range in pixels

- **WHEN** the band is set up for a 1920 by 1080 frame on a screen of 480 by 270 mm seen from 432
  to 1728 mm
- **THEN** it reaches from 417/256 to 75,325/256 pixels a pair, and to 81,505/256 along a scan line
- **AND** for a diagonal of 685.8 mm seen from 350 to 700 mm it reaches from 272/256 to 43,562/256

#### Scenario: The reading is named

- **WHEN** a pattern is checked under a range of distances
- **THEN** the result lists `pattern-band-over-a-range-of-distances`
