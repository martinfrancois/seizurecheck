## ADDED Requirements

### Requirement: A stated field is also a rectangle as tall as the 10 degree circle

On a stated screen WCAG 2.3.1 SHALL also measure its area limit in a rectangle as high as the 10
degree circle and of its area, `pi / 2 * tan(5 degrees)` by `2 * tan(5 degrees)` times the
distance, standing up; the Trace Center 2024 proposal standing up and lying down. Each SHALL be
rounded down, and a frame SHALL fail when it fails in any window of the rule set (ADR 0445).

#### Scenario: The windows on the screen of the Trace Center 2024 proposal

- **WHEN** a 1920 by 1080 frame is analysed for a screen of 509 by 286 mm seen from 711 mm
- **THEN** WCAG 2.3.1 also measures a window of 368 by 469 pixels
- **AND** the Trace Center 2024 proposal also measures windows of 368 by 469 and 469 by 368 pixels
- **AND** each result names the interpretation `ten-degree-field-also-as-tall-as-the-circle`

#### Scenario: A column through the middle of the field

- **WHEN** a white column over the whole height of a black 1920 by 1080 frame has seven
  transitions within a quarter of a second on that screen
- **THEN** WCAG 2.3.1 passes a column of 92 pixels and fails one of 93
- **AND** the Trace Center 2024 proposal passes a column of 91 pixels and fails one of 92

#### Scenario: No other window without a stated screen

- **WHEN** the same frame is analysed under the default viewing condition
- **THEN** neither rule set measures another window, and a column fails WCAG 2.3.1 from 86 pixels
  and the Trace Center 2024 proposal from 104

## MODIFIED Requirements

### Requirement: A stated viewing condition is a screen in millimetres seen head-on

A stated viewing condition SHALL be a screen and the viewing distance, with the video filling
the screen's picture as far as its shape allows. The WCAG 2.3.1 window SHALL be G176's
known-display rectangle, 0.1745 by 0.1309 times the distance; the Trace proposal's the square
with the area of a 10 degree circle; both rounded down, at least 1 pixel. Each also measures the
other windows of a stated screen. A verdict SHALL list its interpretations (ADR 0367, ADR 0070,
ADR 0445).

#### Scenario: The screen of the Trace Center 2024 proposal

- **WHEN** a 1920 by 1080 frame is analysed for a screen of 509 by 286 mm seen from 711 mm
- **THEN** the window of WCAG 2.3.1 is 468 by 351 pixels and the window of the Trace Center 2024
  proposal 416 by 416 pixels
- **AND** WCAG 2.3.1 passes a flash area of 41,067 pixels in one window and fails 41,068
- **AND** the Trace Center 2024 proposal passes 43,147 pixels in rows of 416 and fails 43,148,
  a quarter of its window of 469 by 368

#### Scenario: The display of 96 pixels per inch

- **WHEN** a 1920 by 1080 frame is analysed for a screen of 508 by 286 mm seen from 711 mm
- **THEN** the windows are 468 by 351 and 416 by 416 pixels, and the other windows 369 by 470
  and 470 by 369

#### Scenario: A band across the whole width

- **WHEN** a white band across the whole width of a black 1920 by 1080 frame has seven transitions
  within a quarter of a second, and the screen is 508 by 286 mm seen from 711 mm
- **THEN** WCAG 2.3.1 passes a band of 87 rows and fails one of 88
- **AND** it fails bands of 84 and 96 rows under the default viewing condition
- **AND** the Trace Center 2024 proposal passes a band of 92 rows and fails one of 93 with the
  screen stated, and passes 103 rows and fails 104 under the default viewing condition

#### Scenario: A column over the whole height

- **WHEN** a white column over the whole height of that frame has seven transitions within a
  quarter of a second on that screen
- **THEN** WCAG 2.3.1 and the Trace Center 2024 proposal pass a column 92 pixels wide and fail
  one 93 pixels wide

#### Scenario: A square metre seen from two metres

- **WHEN** a frame of 1000 by 1000 pixels is analysed for a screen of 1000 by 1000 mm seen from
  2000 mm
- **THEN** the window of WCAG 2.3.1 is 349 by 261 pixels and the window of the Trace Center 2024
  proposal 310 by 310
- **AND** WCAG 2.3.1 passes 22,772 pixels and fails 22,773
- **AND** the Trace Center 2024 proposal passes 23,906 pixels and fails 23,907 in rows of 310,
  a quarter of its window of 349 by 274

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

- **WHEN** a viewing condition is stated with a width, a height, a diagonal or a distance of 0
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
  4000 mm, where the windows are 439 by 329 and 390 by 390 pixels, and the rectangle of the
  circle is 345 by 440
- **THEN** WCAG 2.3.1 passes a flash area of 36,107 pixels and fails 36,108
- **AND** the Trace Center 2024 proposal passes 37,949 pixels and fails 37,950
