## ADDED Requirements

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

## MODIFIED Requirements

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
