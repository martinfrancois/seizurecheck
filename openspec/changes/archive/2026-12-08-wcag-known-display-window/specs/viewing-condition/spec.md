## RENAMED Requirements

- FROM: `### Requirement: An angle on a stated screen follows the circle's diameter`
- TO: `### Requirement: An angle on a stated screen follows the width of the WCAG field`

## MODIFIED Requirements

### Requirement: A stated viewing condition is a screen in millimetres seen head-on

A stated viewing condition SHALL be the screen's picture width and height and the viewing
distance, in whole millimetres above 0, with the video filling the screen as far as its shape
allows. The WCAG 2.3.1 window SHALL be G176's known-display rectangle, 0.1745 by 0.1309 times the
distance; the Trace proposal's the square with the area of a 10 degree circle; both rounded down,
at least 1 pixel. A verdict SHALL list its interpretation (ADR 0367, ADR 0070).

#### Scenario: The screen of the Trace Center 2024 proposal

- **WHEN** a 1920 by 1080 frame is analysed for a screen of 509 by 286 mm seen from 711 mm
- **THEN** the window of WCAG 2.3.1 is 468 by 351 pixels and the window of the Trace Center 2024
  proposal 416 by 416 pixels
- **AND** WCAG 2.3.1 passes a flash area of 41,067 pixels in one window and fails 41,068
- **AND** the Trace Center 2024 proposal passes 43,263 pixels and fails 43,264

#### Scenario: The display of 96 pixels per inch

- **WHEN** a 1920 by 1080 frame is analysed for a screen of 508 by 286 mm seen from 711 mm
- **THEN** the windows are 468 by 351 and 416 by 416 pixels

#### Scenario: A band across the whole width

- **WHEN** a white band across the whole width of a black 1920 by 1080 frame has seven transitions
  within a quarter of a second, and the screen is 508 by 286 mm seen from 711 mm
- **THEN** WCAG 2.3.1 passes a band of 87 rows and fails one of 88
- **AND** it fails bands of 84 and 96 rows under the default viewing condition
- **AND** the Trace Center 2024 proposal passes a band of 103 rows and fails one of 104, with the
  screen stated and under the default viewing condition

#### Scenario: A column over the whole height

- **WHEN** a white column over the whole height of that frame has seven transitions within a
  quarter of a second on that screen
- **THEN** WCAG 2.3.1 passes a column 117 pixels wide and fails one 118 pixels wide

#### Scenario: A square metre seen from two metres

- **WHEN** a frame of 1000 by 1000 pixels is analysed for a screen of 1000 by 1000 mm seen from
  2000 mm
- **THEN** the window of WCAG 2.3.1 is 349 by 261 pixels and the window of the Trace Center 2024
  proposal 310 by 310
- **AND** WCAG 2.3.1 passes 22,772 pixels and fails 22,773
- **AND** the Trace Center 2024 proposal passes 24,024 pixels and fails 24,025

#### Scenario: The same video from further away

- **WHEN** 91,263 pixels in one block 620 pixels wide flash on that screen
- **THEN** both rule sets fail from 2000 mm and pass from 4000 mm, where the windows are 698 by 523
  and 620 by 620 pixels

#### Scenario: A portrait frame

- **WHEN** a frame of 500 by 1000 pixels is analysed on that screen from 2000 mm
- **THEN** the windows are 349 by 261 and 310 by 310 pixels: the rectangle stays 10 degrees wide
  and 7.5 high

#### Scenario: A wide frame on a square screen

- **WHEN** a frame of 1920 by 1080 pixels is analysed for a screen of 1000 by 1000 mm seen from
  2000 mm
- **THEN** the windows are 670 by 502 and 595 by 595 pixels: the frame fills the screen's width

#### Scenario: A screen without a width

- **WHEN** a viewing condition is stated with a width, a height or a distance of 0 mm
- **THEN** it is refused with an error that says which value is missing

### Requirement: A window larger than the frame keeps its size for the limit

When a window is wider or higher than the frame, the flash area SHALL be measured on the part of
the window that the frame fills, and the area limit SHALL stay a share of the whole window. This
is recorded in ADR 0049.

#### Scenario: A strip of 100 by 1080 pixels under the default viewing condition

- **WHEN** 21,824 pixels of the strip have seven transitions within one second
- **THEN** WCAG 2.3.1 passes, and with 21,825 pixels it fails

#### Scenario: A frame that fills less than a quarter of the window

- **WHEN** the whole strip flashes
- **THEN** the Trace Center 2024 proposal passes, because its window holds 41,600 pixels of the
  strip and a quarter of the window is 43,264
- **AND** every other rule set fails

#### Scenario: A field larger than the frame under a stated viewing condition

- **WHEN** a frame of 320 by 180 pixels is analysed for a screen of 509 by 286 mm seen from
  4000 mm, where the windows are 439 by 329 and 390 by 390 pixels
- **THEN** WCAG 2.3.1 passes a flash area of 36,107 pixels and fails 36,108
- **AND** the Trace Center 2024 proposal passes 38,024 pixels and fails 38,025

### Requirement: An angle on a stated screen follows the width of the WCAG field

Under a stated viewing condition, 0.1 degree SHALL be a hundredth of the width of the rectangle
of technique G176, which is 0.1745 times the viewing distance. The fine pattern test of WCAG
2.3.1 SHALL take its sizes from it. This is an interpretation, recorded in ADR 0367.

#### Scenario: What counts as a fine pattern

- **WHEN** a checkerboard with squares of 4 pixels on a 1920 by 1080 frame is analysed against
  WCAG 2.3.1 for a screen of 509 by 286 mm seen from 711 mm, where 0.1 degree is 4.69 pixels
- **THEN** the rule set passes, and with squares of 5 pixels it fails
- **AND** under the default viewing condition squares of 4 pixels fail

#### Scenario: Squares just above 0.1 degree

- **WHEN** a checkerboard with squares of 5 pixels on a 1920 by 1080 frame is analysed against
  WCAG 2.3.1 for a screen of 1920 by 1080 mm seen from 2860 mm, where 0.1 degree is 4.99 pixels
- **THEN** the rule set fails, and with squares of 4 pixels it passes
