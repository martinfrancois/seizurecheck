## MODIFIED Requirements

### Requirement: Version report

The command SHALL print its name and its tool version, separated by one space and followed by a
line feed, to standard output and exit with code 0 when it is called with `--version` or `-V` as its only
argument. It SHALL print nothing to standard error in that case. When either comes with any
other argument, the command SHALL check no file, print nothing to standard output, say on standard
error that `--version` takes no other argument, and exit with code 2.

#### Scenario: Short version option

- **WHEN** a user runs `seizurecheck -V`
- **THEN** the output and exit code match `seizurecheck --version`

#### Scenario: Version is requested

- **WHEN** a user runs `seizurecheck --version`
- **THEN** standard output is `seizurecheck <version>` followed by a line feed, where `<version>` is
  the tool version
- **AND** standard error is empty
- **AND** the exit code is 0

#### Scenario: The version flag comes with a file

- **WHEN** a user runs `seizurecheck --version video.mp4`
- **THEN** the exit code is 2
- **AND** standard output is empty
- **AND** standard error says that `--version` takes no other argument

### Requirement: Help lists the rule sets

`seizurecheck --help` or `seizurecheck -h` SHALL print the usage to standard output and exit with code 0. The usage SHALL
list every rule set the command offers in the order of the summary, each with the identifier
`--standard` takes, its short name, its name and its edition, taken from the rule sets
themselves, and SHALL name the FFmpeg version built into the program and its licence. When
either comes with any other argument, the command SHALL check no file and exit with code 2.

#### Scenario: Short help option

- **WHEN** a user runs `seizurecheck -h`
- **THEN** the output and exit code match `seizurecheck --help`

#### Scenario: Help is requested

- **WHEN** a user runs `seizurecheck --help`
- **THEN** standard output lists `wcag-2-3-1` first and `nhk-jba-2020` last, `itu-r-bt1702-3`
  with "ITU-R BT.1702-3", and each rule set the command offers with its identifier, short name,
  name and edition
- **AND** the exit code is 0

#### Scenario: Help with a file

- **WHEN** a user runs `seizurecheck --help video.mp4`
- **THEN** the exit code is 2

### Requirement: One file per run

The command SHALL take exactly one video file or animated image. Without a file, with two or more
files, or with an option it does not know, it SHALL check nothing, print nothing to standard
output, say on standard error what was wrong, and exit with code 2.

#### Scenario: No file

- **WHEN** a user runs `seizurecheck` without arguments
- **THEN** standard error gives usage and points to `--help`
- **AND** the exit code is 2
- **AND** standard output is empty

#### Scenario: Two files

- **WHEN** a user runs `seizurecheck a.mp4 b.mp4`
- **THEN** the exit code is 2
- **AND** standard output is empty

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
- **THEN** the exit code is 2 and the message includes "23 has no unit; write one of mm, cm, m or in
  right after the number, such as 23in"

#### Scenario: A unit seizurecheck does not read

- **WHEN** a user states the distance as `70CM` or `2ft`
- **THEN** the exit code is 2 and the message names the unit and lists `mm`, `cm`, `m` and `in`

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
  distance from the viewer's eyes to the screen, such as --distance 70cm. Run seizurecheck
  --help for the options."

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
  one or the other. Run seizurecheck --help for the options."

## ADDED Requirements

### Requirement: Finding the right option

Every argument refusal SHALL start with `seizurecheck:` and end with
`Run seizurecheck --help for the options.` The command SHALL suggest a similar option
when clap finds one.

#### Scenario: A mistyped report option

- **WHEN** the user runs `seizurecheck --jsn report.json film.mp4`
- **THEN** the message suggests `--json` and ends with the help hint
- **AND** the exit code is 2

### Requirement: Help fits the terminal

The command SHALL wrap help at word boundaries to the terminal width up to 100 columns.
A URL SHALL stay intact even when wider than the terminal. The command SHALL leave one line
per option when standard output is redirected.

#### Scenario: A terminal below the cap

- **WHEN** a terminal has 99 columns
- **THEN** help wraps at 99 columns

#### Scenario: A terminal above the cap

- **WHEN** a terminal has 101 columns
- **THEN** help wraps at 100 columns

#### Scenario: Piped output

- **WHEN** the user pipes help into a text search
- **THEN** each option and its description share a line
