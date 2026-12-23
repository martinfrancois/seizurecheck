# Spec Delta

## ADDED Requirements

### Requirement: An identifier names the document and the rule

The identifier of a rule set SHALL name the document, or its publisher where seizurecheck checks one
document of that publisher, and the rule or part where the document holds several. It SHALL NOT name
the edition as long as the rule set is of the current edition. The edition is in a field of its own
in the JSON report. See ADR 0523
(`docs/adr/0523-an-identifier-of-a-rule-set-names-the-document-and-the-rule.md`).

#### Scenario: The identifiers

- **WHEN** a user runs `seizurecheck --help`
- **THEN** the rule sets have the identifiers `wcag-2-3-1`, `trace`, `iso-9241-391`, `itu-r-bt1702`,
  `ofcom` and `nhk-jba`, each with its edition beside it

## MODIFIED Requirements

### Requirement: Help lists the rule sets

`seizurecheck --help` or `seizurecheck -h` SHALL print the usage to standard output and exit with code 0. The usage SHALL
list every rule set the command offers in the order of the summary, each with the identifier
`--rule-set` takes, its short name, its name and its edition, taken from the rule sets
themselves, and SHALL name the FFmpeg version built into the program and its licence. When
either comes with any other argument, the command SHALL check no file and exit with code 3.

#### Scenario: Short help option

- **WHEN** a user runs `seizurecheck -h`
- **THEN** the output and exit code match `seizurecheck --help`

#### Scenario: Help is requested

- **WHEN** a user runs `seizurecheck --help`
- **THEN** standard output lists `wcag-2-3-1` first and `nhk-jba` last, `itu-r-bt1702`
  with "ITU-R BT.1702-3", and each rule set the command offers with its identifier, short name,
  name and edition
- **AND** the exit code is 0

#### Scenario: Help with a file

- **WHEN** a user runs `seizurecheck --help video.mp4`
- **THEN** the exit code is 3

### Requirement: Every rule set unless the user selects some

Without `--rule-set` the command SHALL analyse the file under every rule set it offers. With
`--rule-set` it SHALL analyse it under the selected rule sets only, in the order seizurecheck lists
them, each once. `--rule-set` SHALL take a rule set's identifier, in upper or lower case, or several
separated by commas, and MAY be given more than once.

#### Scenario: One rule set selected

- **WHEN** a user runs `seizurecheck --rule-set wcag-2-3-1 video.mp4`
- **THEN** the output and the reports hold the WCAG 2.3.1 verdict and no other

#### Scenario: Several rule sets in two ways

- **WHEN** a user runs `seizurecheck --rule-set ofcom,itu-r-bt1702 --rule-set ofcom
  video.mp4`
- **THEN** the output holds the ITU-R BT.1702-3 verdict, then the Ofcom verdict, once each

#### Scenario: No selection

- **WHEN** a user runs `seizurecheck video.mp4`
- **THEN** the output holds one verdict for each of the six rule sets, the NHK/JBA guideline
  last

#### Scenario: An identifier in upper case

- **WHEN** a user runs `seizurecheck --rule-set WCAG-2-3-1 video.mp4`
- **THEN** the output holds the WCAG 2.3.1 verdict and no other, and the reports give its identifier
  as `wcag-2-3-1`

#### Scenario: An option that does not exist

- **WHEN** a user runs `seizurecheck --standard wcag-2-3-1 video.mp4`
- **THEN** the exit code is 3, and standard error says that `--standard` is not expected and does not
  advise to pass it as a value

### Requirement: Exit code from the selected rule sets

The command SHALL exit with code 0 when the file was analysed in full and every selected rule set
passes, and with code 1 when it was analysed in full and at least one selected rule set fails. A
rule set that was not selected SHALL NOT change the exit code. Refer to ADR 0027
(`docs/adr/0027-command-defaults-exit-codes-and-report.md`).

#### Scenario: Every rule set passes

- **WHEN** a video without any change of light is checked
- **THEN** the exit code is 0

#### Scenario: A rule set fails

- **WHEN** a video whose whole frame flashes between black and white 10 times per second is
  checked
- **THEN** the exit code is 1

#### Scenario: Only an unselected rule set fails

- **WHEN** a video whose flash fails WCAG 2.3.1 and passes ITU-R BT.1702-3 is checked with
  `--rule-set itu-r-bt1702`
- **THEN** the exit code is 0

### Requirement: Summary on standard output

After a complete analysis, unless the JSON report goes to standard output, the command SHALL print
a plain-text summary to standard output. Its first line SHALL say whether the check fails or
passes with a symbol and a word, how many of the rule sets checked fail or pass, and the exit
code. One row per analysed rule set, in the order of `RULE_SETS`, SHALL give its short name and
its verdict as a symbol and a word. The summary SHALL NOT
call a video safe.

#### Scenario: A failing video

- **WHEN** a video whose whole frame flashes between black and white 10 times per second is
  checked with `--rule-set itu-r-bt1702`
- **THEN** the first line of standard output starts with "✘ Fails 1 of 1 rule set" and ends with
  "exit code 1"
- **AND** a row starts with "✘ ITU-R BT.1702-3  fail" and gives the luminance flash with its time
  span, "7+ transitions a second (max 6)" and "100% of the frame (max 25%)"

#### Scenario: A video that passes fits one screen

- **WHEN** a grey video that never changes is checked under every rule set without a stated
  viewing condition
- **THEN** the summary takes 16 lines, or 17 for an animated image, each but the address lines at
  most 100 columns wide, and starts with "✔ Passes 6 of 6 rule sets"

### Requirement: Each finding in the summary

On a rule set's row the summary SHALL give the first failure with its time span, its kind, "relaxed
tier" for a failure under that tier, and each value it measured with the limit it broke, an area
with its region. Each warning SHALL take a row of its own with its time span and its area against
the limit it is over. The values come from the report crate, formatted as in the HTML report;
"max N" SHALL stand only where more than N fails.

#### Scenario: A pass through the relaxed tier

- **WHEN** a video whose whole frame flashes 4 times per second for 1 s with a change of 30 cd/m2
  is checked with `--rule-set nhk-jba`
- **THEN** the NHK/JBA row says "pass"
- **AND** a row gives the warning with its time span, "flashing within the limits only under the
  relaxed tier" and "100% of the frame (limit 25%)"

#### Scenario: A relaxed-tier warning under a fail

- **WHEN** a video at 8 frames per second flashes 4 times per second over the whole frame with a
  change within the relaxed tier, and later 4 times per second over half of the frame with a
  change above 40 cd/m2, and is checked with `--rule-set nhk-jba`
- **THEN** the NHK/JBA row says "fail" and gives "luminance flashes (relaxed tier)" with "7+
  transitions a second (more than 6)" and "runs of more than 40 cd/m2 on 50% of the frame (max
  25%)"
- **AND** the warning of the relaxed tier speaks of the flashing of its time span and not of the
  video

#### Scenario: Scene changes

- **WHEN** a video's first failure under the NHK/JBA guideline is on scene changes of the whole
  frame
- **THEN** the failure gives "4+ scene changes a second (max 3)" and "largest scene change 100% of
  the frame (80% or more makes one)"
- **AND** the summary does not say "Limit: scene changes"

### Requirement: An identifier of no rule set is refused

An identifier of no rule set the command offers SHALL end the run with exit code 3 before any file
is read, with a message that lists the identifiers the command offers. When exactly one of them
holds the text the user typed, or is part of it, by their letters and digits, the message SHALL
suggest that one, and the run SHALL NOT select by it. An empty identifier SHALL get a message that
says it is empty.

#### Scenario: An unknown identifier

- **WHEN** a user runs `seizurecheck --rule-set wcag-2-2 video.mp4`
- **THEN** the exit code is 3
- **AND** standard error lists the six identifiers the command offers

#### Scenario: Part of an identifier

- **WHEN** a user runs `seizurecheck --rule-set wcag video.mp4`
- **THEN** the exit code is 3
- **AND** standard error asks "Did you mean wcag-2-3-1?" and lists the six identifiers

#### Scenario: A short name of the report

- **WHEN** a user runs `seizurecheck --rule-set "NHK/JBA" video.mp4`
- **THEN** the exit code is 3
- **AND** standard error asks "Did you mean nhk-jba?"

#### Scenario: A comma with nothing after it

- **WHEN** a user runs `seizurecheck --rule-set wcag-2-3-1, video.mp4`
- **THEN** the exit code is 3
- **AND** standard error says that an identifier is empty

### Requirement: The summary gives the share of balanced transitions

Where a failure for luminance flashes that the summary shows names an interpretation, the summary
SHALL give, after the values of the failure, the share of its transitions that are balanced, that
the failure may be a false alarm if motion alone made them, real if an area flashes, that they
count as flashing either way, and that the report's stills show which. Refer to ADR 0289.

#### Scenario: Lights that are lit in turn

- **WHEN** a video of lights in two groups that are lit in turn, 4 changes per second over half
  of the frame, is checked with `--rule-set itu-r-bt1702`
- **THEN** the failure's row ends with "100% of the transitions of this failure are balanced: it
  may be a false alarm if motion alone made them, real if an area flashes; they count as flashing
  either way, and the report's stills show which"
- **AND** the summary does not hold the words of `motion-counts-as-flashing`, which the reports
  hold

#### Scenario: A flash of the whole frame

- **WHEN** a video whose whole frame flashes 4 times per second is checked
- **THEN** the summary does not say "are balanced"

### Requirement: The motion note without an HTML report

Where no HTML report was written, as with `--no-html`, the summary's note on balanced transitions
SHALL end with how to get the stills instead of pointing at the report's stills. Refer to ADR 0289.

#### Scenario: Lights that are lit in turn, without an HTML report

- **WHEN** the video of the scenario "Lights that are lit in turn" is checked with
  `--rule-set itu-r-bt1702 --no-html`
- **THEN** the failure's row holds "100% of the transitions of this failure are balanced: it
  may be a false alarm if motion alone made them, real if an area flashes; they count as flashing
  either way; run again with --html PATH to write the report whose stills show which"
- **AND** the summary does not say "the report's stills show which"

### Requirement: Messages show control characters as escapes

The reason for no verdict, a refusal of the arguments and the progress line on standard error
SHALL show each control character (Unicode category Cc) that a file name, an argument or a
decoder message holds as its escape, such as `\u{1b}`, `\r` or `\n`. Why:
`docs/adr/0335-messages-printed-to-a-terminal-replace-control-characters.md`.

#### Scenario: A missing file whose name holds control characters

- **WHEN** a user on Unix checks a file that does not exist, whose name holds a line feed at
  each end, the escape character, the bell, a carriage return, U+009B and U+007F
- **THEN** the exit code is 3
- **AND** standard error is the one line a missing file gets, with the name's control characters
  shown as `\n`, `\u{1b}`, `\u{7}`, `\r`, `\u{9b}` and `\u{7f}`

#### Scenario: A refused argument with control characters

- **WHEN** a user gives `--rule-set` an identifier that holds control characters, or an option
  of that name
- **THEN** the exit code is 3
- **AND** standard error quotes the argument with each control character shown as its escape
- **AND** a refusal of clap, which spans several lines, is printed on one line with the line
  feeds within it shown as `\n`

#### Scenario: A quoted FFmpeg message with control characters

- **WHEN** a run ends without a verdict for a reason that holds control characters
- **THEN** standard error shows each of them as its escape and the rest of the reason as it is

### Requirement: No analysis without the memory it needs

Before the analysis starts, the command SHALL estimate the memory the analysis needs in one pass
from the picture size, the selected rule sets and the stated frame rate. When the frames' estimate
exceeds the memory the analysis may take, the run SHALL end with exit code 3 before the analysis
starts and say on standard error the picture size, the memory needed, the memory there is and what
the user can do. Why:
`docs/adr/0572-the-memory-estimates-are-for-one-pass-and-spare-memory-buys-speed.md`.

#### Scenario: A picture too large for the memory allowed

- **WHEN** a user runs `seizurecheck --memory 1GB` on a GIF whose screen is 8000 by 8000
  pixels
- **THEN** the exit code is 3
- **AND** standard output is empty
- **AND** standard error names the file, the picture size of 8000 by 8000 pixels, the memory the
  analysis needs, the 1.0 GB that `--memory` allows, a value of `--memory` that is enough, and
  `--rule-set`, and says there is no verdict

#### Scenario: An analysis that needs exactly the memory allowed

- **WHEN** the estimate equals the memory the analysis may take
- **THEN** the analysis starts

#### Scenario: An analysis that needs one byte more than allowed

- **WHEN** the estimate is one byte more than the memory the analysis may take
- **THEN** the run ends with exit code 3 before the analysis starts

#### Scenario: A small video within the memory allowed

- **WHEN** a user runs `seizurecheck --memory 1GB` on a video of 640 by 360 pixels at 20 frames
  per second whose centre flashes and fails
- **THEN** the exit code is 1
- **AND** standard error holds no memory warning

#### Scenario: The fields of an interlaced file do not fit

- **GIVEN** an interlaced file the field model admits, whose fields come more than 60 times a
  second
- **WHEN** the frames fit in the memory the analysis may take and the fields at twice the frame
  rate do not
- **THEN** the frames give the verdict, "Note" says that the fields were not measured and why,
  and "Not checked" names flashes between the two fields of an interlaced frame

#### Scenario: A raw DV file has the estimate of the same pictures in AVI

- **WHEN** a user runs `seizurecheck --memory 650MB` on a raw DV file of DV25 PAL, on an AVI file
  of the same pictures, and on a raw DV file of DV25 NTSC
- **THEN** standard error warns with about 0.7 GB and about 0.8 GB for both PAL files and about
  0.6 GB and about 0.8 GB for the NTSC file, and each analysis starts

### Requirement: How many failures the summary shows

For a rule set that fails, the summary SHALL show its first failure in time and, when there are
more, "+N more failures" after it. Without an HTML report and with failures left out, the value
labelled "Report" SHALL say how to list them all. The JSON and the HTML report SHALL keep every
failure.

#### Scenario: A rule set that fails four times

- **WHEN** a video flashes over the whole frame 10 times per second in four bursts of 1 s, after
  5 s of black and then 3 s apart, and is checked with `--rule-set itu-r-bt1702`
- **THEN** the rule set's one failure row starts at 0:05 and ends with "+3 more failures"
- **AND** the JSON report lists four failures

#### Scenario: A rule set that fails once

- **WHEN** such a video with one burst is checked with `--rule-set itu-r-bt1702`
- **THEN** the rule set has one failure row, and nothing says there are more

#### Scenario: More failures than the summary shows, and no HTML report

- **WHEN** such a video with two bursts is checked with `--rule-set itu-r-bt1702 --no-html`
- **THEN** the failure ends with "+1 more failure", and the value labelled "Report" is "not
  written, as --no-html asked; run again with --json - to list every failure"

### Requirement: A size shown at on a web page

The command SHALL take `--shown-at <size>`: the width and height in whole CSS pixels at which a
web page shows the file, joined by `x` and followed by the unit `px`. A value without the unit,
with another unit, one or three numbers, a fraction of a CSS pixel, 0 or a side over
4,294,967,295 SHALL end the run with exit code 3 and a message with an example. `--shown-at`
SHALL NOT be given with `--screen` or `--distance`. Refer to ADR 0370.

#### Scenario: A GIF at its size on a page

- **WHEN** a user runs `seizurecheck --rule-set wcag-2-3-1 --shown-at 300x200px` on a 300 by 200
  animation whose 150 by 120 patch flashes
- **THEN** WCAG passes
- **AND** with a 200 by 150 patch WCAG fails

#### Scenario: The summary names the size

- **WHEN** a user runs `seizurecheck --rule-set itu-r-bt1702 --shown-at 300x200px video.mp4`
- **THEN** the value labelled "Screen" is "shown at 300×200 CSS pixels, as you stated, patterns
  seen from 3,240–9,720 CSS pixels away" and no line suggests stating a screen

#### Scenario: A fraction of a CSS pixel

- **WHEN** a user runs `seizurecheck --shown-at 300.5x200.25px video.mp4`
- **THEN** the exit code is 3 and the message says "300.5x200.25px is not whole CSS pixels; round
  each side up, such as 301x201px"

#### Scenario: A size shown at with a screen

- **WHEN** a user runs `seizurecheck --shown-at 300x200px --screen 27in --distance 70cm video.mp4`
- **THEN** the exit code is 3 and the message is "seizurecheck: --shown-at is the size a web page
  shows the file at, and --screen and --distance describe a screen seen from a distance: give
  one or the other. Run seizurecheck --help for the options."
