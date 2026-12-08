## MODIFIED Requirements

### Requirement: A stated viewing condition is a screen in millimetres seen head-on

A stated viewing condition SHALL be a screen and the viewing distance, with the video filling
the screen's picture as far as its shape allows. The WCAG 2.3.1 window SHALL be G176's
known-display rectangle, 0.1745 by 0.1309 times the distance; the Trace proposal's the square
with the area of a 10 degree circle; both rounded down, at least 1 pixel. A verdict SHALL list its
interpretation (ADR 0367, ADR 0070).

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

- **WHEN** a viewing condition is stated with a width, a height, a diagonal or a distance of 0
- **THEN** it is refused with an error that says which value is missing

## ADDED Requirements

### Requirement: A stated screen can be a diagonal

A stated screen SHALL be the width and height of its picture, or its diagonal. A diagonal SHALL
give the picture of the frame's own shape at that diagonal, each side rounded up to a
micrometre, the largest picture a screen of that diagonal shows. This is recorded in ADR 0369.

#### Scenario: A diagonal of 23 inches

- **WHEN** a 1920 by 1080 frame is analysed for a screen with a diagonal of 584.2 mm seen from
  711 mm
- **THEN** the picture is 509.175 by 286.411 mm, and a frame of 1080 by 1920 gets 286.411 by
  509.175 mm
- **AND** the windows are 467 by 350 and 415 by 415 pixels, for both frames
- **AND** WCAG 2.3.1 passes a flash area of 40,862 pixels and fails 40,863

### Requirement: A stated length is whole micrometres up to one kilometre

Each length of a stated viewing condition SHALL be a whole number of micrometres above 0 and at
most 1 km, so that every window size comes from integer arithmetic within 128 bits. This is
recorded in ADR 0369.

#### Scenario: A screen to the micrometre

- **WHEN** a 1920 by 1080 frame is analysed for a screen of 509.1 by 286.5 mm seen from 711 mm
- **THEN** the windows are 467 by 351 and 415 by 415 pixels, where 509 by 286 mm gives 468 by 351
  and 416, and 510 by 287 mm gives 467 by 350 and 415
- **AND** 509 by 286 mm seen from 712.5 mm gives 469 by 352 and 417 by 417 pixels, where 712 mm
  gives 469 by 351 and 416 by 416

#### Scenario: A length of one kilometre

- **WHEN** a viewing condition is stated with a distance or a screen side of 1,000,000,000
  micrometres
- **THEN** it is taken, and with 1,000,000,001 micrometres it is refused as longer than 1 km
