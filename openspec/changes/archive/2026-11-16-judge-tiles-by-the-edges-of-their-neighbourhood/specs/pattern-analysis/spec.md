## MODIFIED Requirements

### Requirement: Motion sorts each tile into stationary, changing or flowing

Each tile SHALL be stationary, changing or flowing by the light-dark flips of its pattern pixels
and the moves of their stripes' ends within the last 0.5 s, and by the edges of its
neighbourhood, as the section "Motion" of the pattern model specifies. Flowing tiles SHALL count
toward no limit. A tile whose stripes move to and fro SHALL be changing down to a move of one
sample, and a stripe move alone SHALL NOT make a tile flow, an interpretation that ADR 0179
records.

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

## ADDED Requirements

### Requirement: A tile is changing when the edges of its neighbourhood turn

A tile SHALL be changing when the edges of its neighbourhood moved one way and later the other,
however long apart, or when its stripes have no end nearer than 255 samples. A tile SHALL NOT
flow unless edges moved with its flips within 0.5 s. ADR 0167 records these interpretations,
and the section "Motion" of the pattern model specifies them.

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

#### Scenario: A turn is read for half a second

- **WHEN** the left and the right half of upright stripes with a period of 10 pixels over
  31.25% of a 960 by 540 frame each move a pixel and, more than 0.5 s later, back, the right
  half later than the left, at every frame rate of the tests and at variable frame times
- **THEN** the video fails when the frame after the right half's move back started less than
  0.5 s after the frame after the left half's, and passes when it started 0.5 s after it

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
- **THEN** the video fails under the four rule sets, and no part of the pattern flows
