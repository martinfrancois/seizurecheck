## ADDED Requirements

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

## MODIFIED Requirements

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

#### Scenario: A turn is read for half a second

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
