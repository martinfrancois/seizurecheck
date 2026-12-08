## ADDED Requirements

### Requirement: A size shown at on a web page

The command SHALL take `--shown-at <size>`: the width and height in whole CSS pixels at which a
web page shows the file, joined by `x` and followed by the unit `px`. A value without the unit,
with another unit, one or three numbers, a fraction of a CSS pixel, 0 or a side over
4,294,967,295 SHALL end the run with exit code 2 and a message with an example. `--shown-at`
SHALL NOT be given with `--screen` or `--distance`. Refer to ADR 0370.

#### Scenario: A GIF at its size on a page

- **WHEN** a user runs `seizurecheck --standard wcag-2-3-1 --shown-at 300x200px` on a 300 by 200
  animation whose 150 by 120 patch flashes
- **THEN** WCAG passes
- **AND** with a 200 by 150 patch WCAG fails

#### Scenario: The summary names the size

- **WHEN** a user runs `seizurecheck --standard itu-r-bt1702-3 --shown-at 300x200px video.mp4`
- **THEN** the value labelled "Screen" is "shown at 300×200 CSS pixels, as you stated, patterns
  seen from 3,456–9,720 CSS pixels away" and no line suggests stating a screen

#### Scenario: A fraction of a CSS pixel

- **WHEN** a user runs `seizurecheck --shown-at 300.5x200.25px video.mp4`
- **THEN** the exit code is 2 and the message says "300.5x200.25px is not whole CSS pixels; round
  each side up, such as 301x201px"

#### Scenario: A size shown at with a screen

- **WHEN** a user runs `seizurecheck --shown-at 300x200px --screen 27in --distance 70cm video.mp4`
- **THEN** the exit code is 2 and the message is "seizurecheck: --shown-at is the size a web page
  shows the file at, and --screen and --distance describe a screen seen from a distance: give
  one or the other"

## MODIFIED Requirements

### Requirement: A stated viewing condition

The command SHALL take a stated viewing condition as `--screen <size>` together with
`--distance <length>`. A size SHALL be a diagonal, one number, or the picture's width and height,
two numbers joined by `x`; a length SHALL be one number. Under "Screen" the summary SHALL give the
stated condition, or what a rule set with a window or a pattern rule assumed and an example of
both options. Refer to ADRs 0021, 0070, 0339 and 0369.

#### Scenario: A stated screen

- **WHEN** a user runs `seizurecheck --screen 23in --distance 71cm video.mp4` on a 16:9 video
- **THEN** the reports record the screen `23in`, a diagonal of 584.2 mm, a picture of 509.175 by
  286.411 mm and the distance `71cm`, 710 mm
- **AND** the value labelled "Screen" is "23in diagonal (509.2×286.4 mm), seen from 71cm (710 mm),
  as you stated"

#### Scenario: A screen in millimetres

- **WHEN** a user runs `seizurecheck --screen 509x286mm --distance 711mm video.mp4`
- **THEN** the value labelled "Screen" is "509x286mm, seen from 711mm, as you stated"

#### Scenario: The default

- **WHEN** a user checks a video under WCAG 2.3.1 without stating a screen or a size shown at
- **THEN** the value labelled "Screen" starts with "assumed 1920×1080 full screen" and its next
  line is "set yours (example): --screen 23in --distance 71cm"

#### Scenario: A rule set with a pattern rule

- **WHEN** a user checks a video under ITU-R BT.1702-3 alone without stating a screen or a size
  shown at
- **THEN** the value labelled "Screen" says "patterns seen from 3.2–9 screen heights away"

#### Scenario: A screen without a distance

- **WHEN** a user runs `seizurecheck --screen 27in video.mp4`
- **THEN** the exit code is 2 and the message is "seizurecheck: --screen needs --distance, the
  distance from the viewer's eyes to the screen, such as --distance 70cm"

### Requirement: The screen and the distance come together

`--screen` without `--distance`, or `--distance` without `--screen`, SHALL end the run with exit
code 2 and a message that names the other option with an example (ADR 0369). With `--shown-at`
either SHALL end the run with the message that refuses the mix (ADR 0370).

#### Scenario: A distance without a screen

- **WHEN** a user runs `seizurecheck --distance 70cm video.mp4`
- **THEN** the exit code is 2 and the message names `--screen` with the example `--screen 27in`
