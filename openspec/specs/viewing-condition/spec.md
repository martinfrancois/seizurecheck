# viewing-condition Specification

## Purpose
The viewing condition: the screen size and viewing distance a verdict assumes, and the window of
the frame that stands for a 10 degree field of the viewer's vision under it. WCAG 2.3.1 and the
Trace Center 2024 proposal limit flashes to a share of that field. The other rule sets measure
the whole frame and do not depend on it.

## Requirements

### Requirement: An analysis takes a viewing condition and records it

An analysis SHALL take a viewing condition: the default, a stated one, or a size shown at. The result SHALL hold
the viewing condition, and for each rule set that measures windows the size of each window in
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
CSS pixels as far as its shape allows. A rule set's field of `w` by `h` CSS pixels SHALL then
measure `w * k` by `h * k` pixels of the frame, with `k` the larger of width / 1920 and
height / 1080, in a window rounded up. A verdict of a rule set with a window SHALL list this
interpretation under the default viewing condition. This is recorded in ADR 0049 and ADR 0444.

#### Scenario: 1920 by 1080

- **WHEN** a frame has 1920 by 1080 pixels
- **THEN** the window of WCAG 2.3.1 is 341 by 256 pixels and the window of the Trace Center 2024
  proposal 416 by 416

#### Scenario: 1280 by 720

- **WHEN** a frame has 1280 by 720 pixels
- **THEN** the fields are 227.33 by 170.67 and 277.33 by 277.33 pixels, in windows of 228 by 171
  and 278 by 278
- **AND** WCAG 2.3.1 passes a flash area of 9,699 pixels in one window and fails 9,700
- **AND** the Trace Center 2024 proposal passes 19,228 pixels in step and fails 19,229

#### Scenario: 3840 by 2160

- **WHEN** a frame has 3840 by 2160 pixels
- **THEN** the windows are 682 by 512 and 832 by 832 pixels
- **AND** WCAG 2.3.1 passes 87,296 pixels and fails 87,297
- **AND** the Trace Center 2024 proposal passes 173,055 pixels and fails 173,056

#### Scenario: A 4:3 frame of 640 by 480

- **WHEN** a frame has 640 by 480 pixels, so that its height decides the scale
- **THEN** the windows are 152 by 114 and 185 by 185 pixels
- **AND** WCAG 2.3.1 passes 4,310 pixels and fails 4,311
- **AND** the Trace Center 2024 proposal passes 8,545 pixels and fails 8,546

#### Scenario: A portrait frame of 1080 by 1920

- **WHEN** a frame has 1080 by 1920 pixels
- **THEN** the windows are 607 by 456 and 740 by 740 pixels
- **AND** WCAG 2.3.1 passes 68,974 pixels and fails 68,975
- **AND** the Trace Center 2024 proposal passes 136,735 pixels and fails 136,736

#### Scenario: A frame of 4 by 4 pixels

- **WHEN** a frame has 4 by 4 pixels
- **THEN** the windows are 2 by 1 and 2 by 2 pixels, and one flashing pixel fails both rule sets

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

### Requirement: A stated screen can be a diagonal

A screen SHALL be stated by picture width and height or diagonal. For a diagonal, flash
windows and the fine end of the pattern band SHALL use the largest picture of the video's
shape at that diagonal, each side rounded up to a micrometre. The coarse end SHALL use the
video fitted to a 16:9 screen of that diagonal, upright for a landscape or square frame and
lying down for a vertical frame (ADR 0369 and ADR 0442).

#### Scenario: A diagonal of 23 inches

- **WHEN** a 1920 by 1080 frame is analysed for a screen with a diagonal of 584.2 mm seen from
  711 mm
- **THEN** the picture is 509.175 by 286.411 mm, and a frame of 1080 by 1920 gets 286.411 by
  509.175 mm
- **AND** the main fields are 467.8 by 350.9 and 415.7 by 415.7 pixels, in windows of 468 by 351 and
  416 by 416, for both frames
- **AND** WCAG 2.3.1 passes a flash area of 41,047 pixels and fails 41,048

### Requirement: A stated length is whole micrometres up to one kilometre

Each length of a stated viewing condition SHALL be a whole number of micrometres above 0 and at
most 1 km, so that each side of every field comes from integer arithmetic within 128 bits and
its area within 256 bits. This is recorded
in ADR 0369.

#### Scenario: A screen to the micrometre

- **WHEN** a 1920 by 1080 frame is analysed for a screen of 509.1 by 286.5 mm seen from 711 mm
- **THEN** the main windows are 468 by 352 and 416 by 416 pixels, where 509 by 286 mm gives 469 by 352
  and 417, and 510 by 287 mm gives 468 by 351 and 416
- **AND** 509 by 286 mm seen from 712.5 mm gives 470 by 353 and 418 by 418 pixels, where 712 mm
  gives 470 by 352 and 417 by 417

#### Scenario: A length of one kilometre

- **WHEN** a viewing condition is stated with a distance or a screen side of 1,000,000,000
  micrometres
- **THEN** it is taken, and with 1,000,000,001 micrometres it is refused as longer than 1 km

### Requirement: A size shown at scales the CSS-pixel window

Under a size shown at, WCAG 2.3.1 SHALL measure its 341 by 256 CSS-pixel field and the Trace
Center 2024 proposal its 416 by 416 field, each direction scaled on its own by the frame's size
over the shown size, in a window rounded up and at most 4,294,967,295 pixels a side. The limit
SHALL stay a share of the whole field. This is an interpretation, recorded in ADR 0370 and
ADR 0444.

#### Scenario: A larger CSS viewport

- **WHEN** a 1920 by 1080 video is checked shown at 2560 by 1440
- **THEN** the WCAG field is 255.75 by 192 pixels, in a window of 256 by 192, and the Trace window
  312 by 312
- **AND** 12,276 flashing pixels pass WCAG and 12,277 fail

#### Scenario: A file at its own size

- **WHEN** a 300 by 200 video is checked shown at 300 by 200
- **THEN** the WCAG window is 341 by 256 pixels and the Trace window 416 by 416

#### Scenario: Another shape than the file's

- **WHEN** a 300 by 200 video is checked shown at 600 by 200
- **THEN** the WCAG window is 171 by 256 pixels and the Trace window 208 by 416

#### Scenario: Two flashing bands on a stretched picture

- **WHEN** a 300 by 256 video whose top 40 rows and bottom 40 rows flash is checked under WCAG
  2.3.1 shown at 450 by 256
- **THEN** the WCAG window is 228 by 256 pixels and WCAG fails

### Requirement: A size shown at keeps the default pattern distances

Under a size shown at, the pattern band SHALL take its fine end from 3,240 CSS pixels at the
smaller of the two scales and its coarse end from 9,720 CSS pixels at the larger. An angle for
fine patterns SHALL take the smaller scale. This is an interpretation, recorded in ADR 0370.

#### Scenario: A stretched file

- **WHEN** a 1920 by 1080 video is checked shown at 960 by 1080, or at 1920 by 540
- **THEN** the fine end of the band is that of a 1920 by 1080 frame by default and the coarse end
  that of a 3840 by 2160 frame by default

### Requirement: A window holds every pixel its 10 degree field reaches into

Each side of a window SHALL be the corresponding side of its 10 degree field rounded up to a
whole pixel, at least one pixel. The area limit SHALL be the rule's share of the field's area,
calculated before rounding either side. To express the area in whole pixels, the analysis SHALL
round it up for an "or more" limit whose share is one over a whole number and down otherwise.
A field under one pixel SHALL count as one. This is recorded in ADR 0444.

#### Scenario: Columns at both edges of a small frame

- **WHEN** full-height columns 0 to 19 and 80 to 99 of a 100 by 256 frame have seven transitions
  within a quarter of a second, under the default viewing condition
- **THEN** the WCAG 2.3.1 field is 80.83 by 60.68 pixels, the window 81 by 61 and the field's
  area 4,904 pixels
- **AND** WCAG 2.3.1 fails, because the window at column 0 holds 1,281 flashing pixels, more than
  a quarter of 4,904

#### Scenario: The window of a field that covers whole pixels

- **WHEN** a frame has 1920 by 1080 pixels under the default viewing condition
- **THEN** the windows are the fields, 341 by 256 and 416 by 416 pixels, and nothing is rounded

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

### Requirement: A stated distance can be a range

A stated screen SHALL be seen from one distance or from a range, given by its nearest and its
farthest distance. A range whose farthest distance is not longer than its nearest SHALL be refused.
Refer to ADR 0590.

#### Scenario: Ends that are no range

- **WHEN** a range is stated from 500 mm to 500 mm or to 499 mm
- **THEN** it is refused as a range whose farthest distance is not longer than its nearest

### Requirement: Flash windows from both ends of a range

Under a range of distances WCAG 2.3.1 and the Trace Center 2024 proposal SHALL measure every window
of a stated screen from the nearest distance and every one from the farthest, and a frame SHALL
fail when it fails in any of them. Each window SHALL take its angles from its own distance. No
window SHALL be measured from a distance between the two.
This is an interpretation, recorded in ADR 0590.

#### Scenario: Fine bars that fail from the farthest distance

- **WHEN** bars of 3 pixels reverse seven times in a quarter of a second over a 1000 by 1000 frame
  shown on 1000 by 1000 mm, checked over the range from 1800 to 2600 mm
- **THEN** WCAG 2.3.1 fails, as it does from 2600 mm alone, though it passes from 1800 mm alone

#### Scenario: The windows of both ends

- **WHEN** a 1000 by 1000 frame is analysed for a screen of 1000 by 1000 mm seen from 2 m to 4 m
- **THEN** WCAG 2.3.1 measures windows of 349 by 262, 275 by 350, 698 by 524 and 550 by 700 pixels
- **AND** each result with a window names the interpretation
  `flash-windows-from-both-ends-of-a-range`

#### Scenario: A flash that only the farthest end fails

- **WHEN** two columns of 65 pixels, 288 pixels apart, flash over the whole height of that frame
  with seven transitions within a quarter of a second
- **THEN** WCAG 2.3.1 and the Trace Center 2024 proposal pass from 2000 mm and fail from 2400 mm
- **AND** both fail over the range from 2000 to 2400 mm

#### Scenario: A flash that only a distance between the ends fails

- **WHEN** the same video is analysed over the range from 2000 to 4000 mm
- **THEN** both rule sets pass, because neither end fails
