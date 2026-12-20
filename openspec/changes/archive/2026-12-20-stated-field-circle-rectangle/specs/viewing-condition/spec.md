## ADDED Requirements

### Requirement: A stated field is also a rectangle as tall as the 10 degree circle

On a stated screen WCAG 2.3.1 SHALL also measure its area limit in a rectangle as high as the 10
degree circle and of its area, `pi / 2 * tan(5 degrees)` by `2 * tan(5 degrees)` times the
distance, standing up. The Trace Center 2024 proposal SHALL also measure that rectangle standing
up and lying down. Each window SHALL hold the field with its sides rounded up. A frame SHALL fail
when it fails in any window of the rule set (ADR 0444 and ADR 0445).

#### Scenario: The windows on the screen of the Trace Center 2024 proposal

- **WHEN** a 1920 by 1080 frame is analysed for a screen of 509 by 286 mm seen from 711 mm
- **THEN** WCAG 2.3.1 also measures a window of 369 by 470 pixels holding a field of 173,343 pixels
- **AND** the Trace Center 2024 proposal also measures windows of 369 by 470 and 470 by 369 pixels,
  each holding a field of 173,344 pixels
- **AND** each result names the interpretation `ten-degree-field-also-as-tall-as-the-circle`

#### Scenario: A column through the middle of the field

- **WHEN** a white column over the whole height of a black 1920 by 1080 frame has seven
  transitions within a quarter of a second on that screen
- **THEN** both rule sets pass a column of 92 pixels and fail one of 93
- **AND** the standing window holds 43,240 pixels of the narrower column and 43,710 of the wider

#### Scenario: No other window without a stated screen

- **WHEN** the same frame is analysed under the default viewing condition
- **THEN** neither rule set measures another window, and a column fails WCAG 2.3.1 from 86 pixels
  and the Trace Center 2024 proposal from 104

## MODIFIED Requirements

### Requirement: A stated viewing condition is a screen in millimetres seen head-on

Given a screen and distance, the video SHALL fill the picture as far as its shape allows.
WCAG 2.3.1 SHALL use G176's known-display rectangle, 0.1745 by 0.1309 times the distance.
The Trace proposal SHALL use the square with the area of a 10 degree circle. Both SHALL also
measure the extra windows of a stated screen, round each field's sides up for its window and
list their interpretations (ADR 0367, ADR 0070, ADR 0444 and ADR 0445).

#### Scenario: The screen of the Trace Center 2024 proposal

- **WHEN** a 1920 by 1080 frame is analysed for a screen of 509 by 286 mm seen from 711 mm
- **THEN** the main field of WCAG 2.3.1 is 468.5 by 351.5 pixels, in a window of 469 by 352,
  and the main field of the Trace Center 2024 proposal is 416.3 by 416.3, in a window of 417 by 417
- **AND** WCAG 2.3.1 passes a flash area of 41,165 pixels in its main window and fails 41,166
- **AND** the Trace Center 2024 proposal passes 43,335 pixels in step and fails 43,336

#### Scenario: The display of 96 pixels per inch

- **WHEN** a 1920 by 1080 frame is analysed for a screen of 508 by 286 mm seen from 711 mm
- **THEN** the main windows are 469 by 352 and 417 by 417 pixels
- **AND** both rule sets also measure a window of 370 by 471 pixels and the Trace Center 2024
  proposal one of 471 by 370
- **AND** WCAG 2.3.1 passes 41,237 pixels in its main window and fails 41,238
- **AND** the Trace Center 2024 proposal passes 43,411 pixels in step and fails 43,412

#### Scenario: A band across the whole width

- **WHEN** a white band across the whole width of a black 1920 by 1080 frame has seven transitions
  within a quarter of a second, and the screen is 508 by 286 mm seen from 711 mm
- **THEN** WCAG 2.3.1 passes a band of 87 rows and fails one of 88
- **AND** it fails bands of 84 and 96 rows under the default viewing condition
- **AND** the Trace Center 2024 proposal passes a band of 92 rows and fails one of 93 on both
  the 508 by 286 mm and the 509 by 286 mm screen at 711 mm
- **AND** under the default viewing condition it passes 103 rows and fails 104

#### Scenario: A column over the whole height

- **WHEN** a white column over the whole height of that frame has seven transitions within a
  quarter of a second on that screen
- **THEN** WCAG 2.3.1 and the Trace Center 2024 proposal pass a column 92 pixels wide and fail
  one 93 pixels wide

#### Scenario: A square metre seen from two metres

- **WHEN** a frame of 1000 by 1000 pixels is analysed for a screen of 1000 by 1000 mm seen from
  2000 mm
- **THEN** the main field of WCAG 2.3.1 is 349 by 261.8 pixels, in a window of 349 by 262,
  and the main field of the Trace Center 2024 proposal is 310.1 by 310.1, in a window of 311 by 311
- **AND** both rule sets also measure a window of 275 by 350 pixels and the Trace Center 2024
  proposal one of 350 by 275
- **AND** WCAG 2.3.1 passes 22,842 pixels in its main window and fails 22,843
- **AND** the Trace Center 2024 proposal passes 24,046 pixels in step and fails 24,047

#### Scenario: The same video from further away

- **WHEN** 91,263 pixels in one block 620 pixels wide flash on that screen
- **THEN** both rule sets fail from 2000 mm and pass from 4000 mm, where the main windows are 698 by 524
  and 621 by 621 pixels

#### Scenario: A portrait frame

- **WHEN** a frame of 500 by 1000 pixels is analysed on that screen from 2000 mm
- **THEN** the main windows are 349 by 262 and 311 by 311 pixels. The rectangle of G176 stays
  10 degrees wide and 7.5 high

#### Scenario: A wide frame on a square screen

- **WHEN** a frame of 1920 by 1080 pixels is analysed for a screen of 1000 by 1000 mm seen from
  2000 mm
- **THEN** the main windows are 671 by 503 and 596 by 596 pixels because the frame fills the
  screen's width

#### Scenario: A screen without a width

- **WHEN** a viewing condition is stated with a width, a height, a diagonal or a distance of 0
- **THEN** it is refused with an error that says which value is missing

### Requirement: A window larger than the frame keeps its size for the limit

When a window is wider or higher than the frame, the flash area SHALL be measured on the part of
the window that the frame fills, and the area limit SHALL stay a share of the whole 10 degree
field. This is recorded in ADR 0049 and ADR 0444.

#### Scenario: A strip of 100 by 1080 pixels under the default viewing condition

- **WHEN** 21,824 pixels of the strip have seven transitions within one second
- **THEN** WCAG 2.3.1 passes, and with 21,825 pixels it fails

#### Scenario: A frame that fills less than a quarter of the window

- **WHEN** the whole strip flashes
- **THEN** the Trace Center 2024 proposal passes, because its window holds 41,600 pixels of the
  strip and a quarter of the field is 43,264
- **AND** every other rule set fails

#### Scenario: A field larger than the frame under a stated viewing condition

- **WHEN** a frame of 320 by 180 pixels is analysed for a screen of 509 by 286 mm seen from
  4000 mm, where the main fields are 439.3 by 329.5 and 390.4 by 390.4 pixels and the extra
  windows are 346 by 441 for both rule sets and 441 by 346 for the Trace Center 2024 proposal
- **THEN** WCAG 2.3.1 passes a flash area of 36,191 pixels and fails 36,192
- **AND** the Trace Center 2024 proposal passes 38,100 pixels in step and fails 38,101
