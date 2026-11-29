## MODIFIED Requirements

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

### Requirement: A tile is changing when the edges of its neighbourhood turn

A tile SHALL be changing when its neighbourhood edges move one way and later the other,
however long apart, in one frame or over 0.5 s, or its stripes have no end nearer than 255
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
  frames, and every 15 frames the stripes of every other band of 8 rows go a pixel one way and
  those of the bands between them a pixel the other way, in one frame or in four, or those of
  every other row do so in one frame
- **THEN** the video fails under the four rule sets: the sums of a tile cancel, and the window
  of each edge shows how far it went
