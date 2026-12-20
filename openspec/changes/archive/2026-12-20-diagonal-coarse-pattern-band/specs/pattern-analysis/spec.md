## ADDED Requirements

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

## MODIFIED Requirements

### Requirement: A stripe period says its cycles per degree from each default distance

A stripe period SHALL carry its cycles per degree where the fine end of the band is taken and,
where the coarse end comes from another viewing, there as well: the nearest and the farthest
default distance, or for a screen stated by its diagonal the picture of the video's own shape and
the 16:9 screen turned the other way. A screen stated by its width and height SHALL give one
figure.

#### Scenario: Stripes of 10 pixels a pair in a 640 by 360 frame

- **WHEN** a pattern failure is found on stripes of 10 pixels a pair in a 640 by 360 frame with
  no viewing condition stated
- **THEN** its period is 2.011 cycles per degree from the nearest distance and 5.655 from the
  farthest
- **AND** with a screen of 480 by 270 mm stated at 864 mm it has the 2.011 alone
- **AND** with a screen stated as 24 inches seen from 70 cm it is 1.472 cycles per degree on the
  picture of the video's shape and 2.616 on the 16:9 screen turned the other way
