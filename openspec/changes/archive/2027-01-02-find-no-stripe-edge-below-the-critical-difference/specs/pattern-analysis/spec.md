## MODIFIED Requirements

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
