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

- **WHEN** a user checks a video under WCAG 2.3.1 without stating a screen
- **THEN** the value labelled "Screen" starts with "assumed 1920×1080 full screen" and its next
  line is "set yours (example): --screen 23in --distance 71cm"

#### Scenario: A rule set with a pattern rule

- **WHEN** a user checks a video under ITU-R BT.1702-3 alone without stating a screen
- **THEN** the value labelled "Screen" says "patterns seen from 3.2–9 screen heights away"

#### Scenario: A screen without a distance

- **WHEN** a user runs `seizurecheck --screen 27in video.mp4`
- **THEN** the exit code is 2 and the message is "seizurecheck: --screen needs --distance, the
  distance from the viewer's eyes to the screen, such as --distance 70cm"

## ADDED Requirements

### Requirement: A value with its unit

Each value of `--screen` and `--distance` SHALL end in one unit, `mm`, `cm`, `m` or `in`, written
right after the last number, and SHALL take decimals with a point. A value without a unit, with
another unit, with a unit after each number, with a comma, with 0, finer than a micrometre or
longer than 1 km SHALL end the run with exit code 2 and a message that says what is wrong and
gives an example (ADR 0369).

#### Scenario: Each unit

- **WHEN** a user states `50.9x28.6cm` from `71.1cm`, `0.509x0.286m` from `0.7m`, or `20x11.25in`
  from `28in`
- **THEN** the reports record pictures of 509 by 286, 509 by 286 and 508 by 285.75 mm, seen from
  711, 700 and 711.2 mm

#### Scenario: A value without a unit

- **WHEN** a user runs `seizurecheck --screen 23 --distance 70cm video.mp4`
- **THEN** the exit code is 2 and the message ends "23 has no unit; write one of mm, cm, m or in
  right after the number, such as 23in"

#### Scenario: A unit seizurecheck does not read

- **WHEN** a user states the distance as `70CM` or `2ft`
- **THEN** the exit code is 2 and the message names the unit and lists `mm`, `cm`, `m` and `in`

### Requirement: The screen and the distance come together

`--screen` without `--distance`, or `--distance` without `--screen`, SHALL end the run with exit
code 2 and a message that names the other option with an example (ADR 0369).

#### Scenario: A distance without a screen

- **WHEN** a user runs `seizurecheck --distance 70cm video.mp4`
- **THEN** the exit code is 2 and the message names `--screen` with the example `--screen 27in`
