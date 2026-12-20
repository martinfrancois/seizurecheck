## MODIFIED Requirements

### Requirement: The default band takes each end from the distance that is strict for it

Without a stated viewing condition the analysis core SHALL take the fine end of the band from
3 picture heights of the 1920 by 1080 display and the coarse end from 9 picture heights, so
that a stripe pair counts when it is between 0.41 and 18.5 cycles per degree from some distance
between the two. Under a stated viewing condition both ends SHALL come from the stated distance.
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

Without a stated viewing condition a stripe period SHALL carry its cycles per degree from the
nearest default distance and from the farthest one. Under a stated viewing condition it SHALL
carry them from the stated distance alone.

#### Scenario: Stripes of 10 pixels a pair in a 640 by 360 frame

- **WHEN** a pattern failure is found on stripes of 10 pixels a pair in a 640 by 360 frame with
  no viewing condition stated
- **THEN** its period is 1.885 cycles per degree from the nearest distance and 5.655 from the
  farthest
- **AND** with a screen of 480 by 270 mm stated at 864 mm it has the 2.011 alone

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
