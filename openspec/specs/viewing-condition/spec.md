# viewing-condition Specification

## Purpose
The viewing condition: the screen size and viewing distance a verdict assumes, and the window of
the frame that stands for a 10 degree field of the viewer's vision under it. WCAG 2.3.1 and the
Trace Center 2024 proposal limit flashes to a share of that field. The other rule sets measure
the whole frame and do not depend on it.

## Requirements

### Requirement: An analysis takes a viewing condition and records it

An analysis SHALL take a viewing condition: the default, a stated one, or a size shown at. The result SHALL hold
the viewing condition, and for each rule set that measures windows the size of its window in
pixels of the frame. A rule set that measures the whole frame SHALL get the same flash result
under every viewing condition and SHALL have no window. The default with an override is recorded
in ADR 0021, the size shown at in ADR 0370.

#### Scenario: The default

- **WHEN** a video is analysed without a stated screen or a size shown at
- **THEN** the result says that the default viewing condition was used

#### Scenario: A size shown at

- **WHEN** a video is analysed shown at 300 by 200 CSS pixels
- **THEN** the result holds that size and does not say that the default viewing condition was
  used

#### Scenario: A stated screen

- **WHEN** a video is analysed for a screen of 509 by 286 mm seen from 711 mm
- **THEN** the result holds those three values

#### Scenario: A rule set that measures the whole frame

- **WHEN** a video is analysed against ITU-R BT.1702-3, Ofcom and ISO 9241-391 under the default
  and under a stated viewing condition
- **THEN** the flash results are equal and name no window

### Requirement: By default a window scales with the frame

Under the default viewing condition the video SHALL be taken to fill a display of 1920 by 1080
CSS pixels as far as its shape allows. A rule set's window of `w` by `h` CSS pixels SHALL then
measure `floor(w * k)` by `floor(h * k)` pixels of the frame, each at least 1, with `k` the larger
of width / 1920 and height / 1080. A verdict of a rule set with a window SHALL list this
interpretation under the default viewing condition. This is an interpretation, recorded in
ADR 0049.

#### Scenario: 1920 by 1080

- **WHEN** a frame has 1920 by 1080 pixels
- **THEN** the window of WCAG 2.3.1 is 341 by 256 pixels and the window of the Trace Center 2024
  proposal 416 by 416

#### Scenario: 1280 by 720

- **WHEN** a frame has 1280 by 720 pixels
- **THEN** the windows are 227 by 170 and 277 by 277 pixels
- **AND** WCAG 2.3.1 passes a flash area of 9,647 pixels in one window and fails 9,648
- **AND** the Trace Center 2024 proposal passes 19,182 pixels in step and fails 19,183

#### Scenario: 3840 by 2160

- **WHEN** a frame has 3840 by 2160 pixels
- **THEN** the windows are 682 by 512 and 832 by 832 pixels
- **AND** WCAG 2.3.1 passes 87,296 pixels and fails 87,297
- **AND** the Trace Center 2024 proposal passes 173,055 pixels and fails 173,056

#### Scenario: A 4:3 frame of 640 by 480

- **WHEN** a frame has 640 by 480 pixels, so that its height decides the scale
- **THEN** the windows are 151 by 113 and 184 by 184 pixels
- **AND** WCAG 2.3.1 passes 4,265 pixels and fails 4,266
- **AND** the Trace Center 2024 proposal passes 8,463 pixels and fails 8,464

#### Scenario: A portrait frame of 1080 by 1920

- **WHEN** a frame has 1080 by 1920 pixels
- **THEN** the windows are 606 by 455 and 739 by 739 pixels
- **AND** WCAG 2.3.1 passes 68,932 pixels and fails 68,933
- **AND** the Trace Center 2024 proposal passes 136,530 pixels and fails 136,531

#### Scenario: A frame of 4 by 4 pixels

- **WHEN** a frame has 4 by 4 pixels
- **THEN** both windows are one pixel, and one flashing pixel fails both rule sets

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

### Requirement: A size shown at scales the CSS-pixel window

Under a size shown at, WCAG 2.3.1 SHALL measure its 341 by 256 CSS-pixel window and the Trace
Center 2024 proposal its 416 by 416 window, each scaled to the frame in each direction on its
own: the width by the frame's width over the shown width and the height by the frame's height
over the shown height, rounded down, at least one pixel and at most 4,294,967,295. The limit
SHALL stay a share of the whole window when it is larger than the frame. This is an interpretation, recorded in ADR 0370.

#### Scenario: A larger CSS viewport

- **WHEN** a 1920 by 1080 video is checked shown at 2560 by 1440
- **THEN** the WCAG window is 255 by 192 pixels and the Trace window 312 by 312
- **AND** 12,240 flashing pixels pass WCAG and 12,241 fail

#### Scenario: A file at its own size

- **WHEN** a 300 by 200 video is checked shown at 300 by 200
- **THEN** the WCAG window is 341 by 256 pixels and the Trace window 416 by 416

#### Scenario: Another shape than the file's

- **WHEN** a 300 by 200 video is checked shown at 600 by 200
- **THEN** the WCAG window is 170 by 256 pixels and the Trace window 208 by 416

#### Scenario: Two flashing bands on a stretched picture

- **WHEN** a 300 by 256 video whose top 40 rows and bottom 40 rows flash is checked under WCAG
  2.3.1 shown at 450 by 256
- **THEN** the WCAG window is 227 by 256 pixels and WCAG fails

### Requirement: A size shown at keeps the default pattern distances

Under a size shown at, the pattern band SHALL take its fine end from 3,240 CSS pixels at the
smaller of the two scales and its coarse end from 9,720 CSS pixels at the larger. An angle for
fine patterns SHALL take the smaller scale. This is an interpretation, recorded in ADR 0370.

#### Scenario: A stretched file

- **WHEN** a 1920 by 1080 video is checked shown at 960 by 1080, or at 1920 by 540
- **THEN** the fine end of the band is that of a 1920 by 1080 frame by default and the coarse end
  that of a 3840 by 2160 frame by default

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
