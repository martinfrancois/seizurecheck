## ADDED Requirements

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

Under a size shown at, the pattern band SHALL take its fine end from 3,456 CSS pixels at the
smaller of the two scales and its coarse end from 9,720 CSS pixels at the larger. An angle for
fine patterns SHALL take the smaller scale. This is an interpretation, recorded in ADR 0370.

#### Scenario: A stretched file

- **WHEN** a 1920 by 1080 video is checked shown at 960 by 1080, or at 1920 by 540
- **THEN** the fine end of the band is that of a 1920 by 1080 frame by default and the coarse end
  that of a 3840 by 2160 frame by default

## MODIFIED Requirements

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
