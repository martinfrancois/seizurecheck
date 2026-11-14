# command-line Specification

## Purpose
What the `psecheck` command accepts, what it prints, and which exit code it returns, so that a
person or a script can rely on the result of a run.

## Requirements

### Requirement: Version report

The command SHALL print its name and its tool version, separated by one space and followed by a
line feed, to standard output and exit with code 0 when it is called with `--version` as its only
argument. It SHALL print nothing to standard error in that case. When `--version` comes with any
other argument, the command SHALL check no file, print nothing to standard output, say on standard
error that `--version` takes no other argument, and exit with code 2.

#### Scenario: Version is requested

- **WHEN** a user runs `psecheck --version`
- **THEN** standard output is `psecheck <version>` followed by a line feed, where `<version>` is
  the tool version
- **AND** standard error is empty
- **AND** the exit code is 0

#### Scenario: The version flag comes with a file

- **WHEN** a user runs `psecheck --version video.mp4`
- **THEN** the exit code is 2
- **AND** standard output is empty
- **AND** standard error says that `--version` takes no other argument

### Requirement: Help lists the rule sets

`psecheck --help` SHALL print the usage to standard output and exit with code 0. The usage SHALL
list every rule set the command offers, each with the identifier `--standard` takes, its name and
its edition, taken from the rule sets themselves, and SHALL name the FFmpeg version built into the
program and its licence. When `--help` comes with any other argument, the command SHALL check no
file and exit with code 2.

#### Scenario: Help is requested

- **WHEN** a user runs `psecheck --help`
- **THEN** standard output lists `itu-r-bt1702-3` with "ITU-R BT.1702-3" and each other rule set
  the command offers with its identifier, name and edition
- **AND** the exit code is 0

#### Scenario: Help with a file

- **WHEN** a user runs `psecheck --help video.mp4`
- **THEN** the exit code is 2
- **AND** standard output is empty

### Requirement: One file per run

The command SHALL take exactly one video file or animated image. Without a file, with two or more
files, or with an option it does not know, it SHALL check nothing, print nothing to standard
output, say on standard error what was wrong, and exit with code 2.

#### Scenario: No file

- **WHEN** a user runs `psecheck` without arguments
- **THEN** the exit code is 2
- **AND** standard output is empty

#### Scenario: Two files

- **WHEN** a user runs `psecheck a.mp4 b.mp4`
- **THEN** the exit code is 2
- **AND** standard output is empty

### Requirement: Every rule set unless the user selects some

Without `--standard` the command SHALL analyse the file under every rule set it offers. With
`--standard` it SHALL analyse it under the selected rule sets only, in the order psecheck lists
them, each once. `--standard` SHALL take a rule set's identifier or several separated by commas,
and MAY be given more than once.

#### Scenario: One rule set selected

- **WHEN** a user runs `psecheck --standard wcag-2-3-1 video.mp4`
- **THEN** the output and the reports hold the WCAG 2.3.1 verdict and no other

#### Scenario: Several rule sets in two ways

- **WHEN** a user runs `psecheck --standard ofcom-annex-1,itu-r-bt1702-3 --standard ofcom-annex-1
  video.mp4`
- **THEN** the output holds the ITU-R BT.1702-3 verdict, then the Ofcom verdict, once each

#### Scenario: No selection

- **WHEN** a user runs `psecheck video.mp4`
- **THEN** the output holds one verdict for each of the five rule sets the command offers and
  none for the NHK/JBA guideline

### Requirement: An unknown rule set is refused

An identifier of no rule set the command offers SHALL end the run with exit code 2 before any file
is read, with a message that lists the identifiers the command offers.

#### Scenario: An unknown identifier

- **WHEN** a user runs `psecheck --standard wcag-2-2 video.mp4`
- **THEN** the exit code is 2
- **AND** standard error lists the identifiers the command offers

#### Scenario: A rule set the command does not offer yet

- **WHEN** a user runs `psecheck --standard nhk-jba-2020 video.mp4`
- **THEN** the exit code is 2
- **AND** standard error lists the five identifiers the command offers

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
  `--standard itu-r-bt1702-3`
- **THEN** the exit code is 0

### Requirement: No verdict for a file not analysed in full

When the command could not analyse every frame of the file, or could not finish what the user
asked for, it SHALL exit with code 2, print nothing to standard output, write no report, and say on
standard error what was wrong and that there is no verdict. Among these cases are a damaged file,
also when earlier frames were analysed, a file with fewer than two frames, an output that cannot
be written, and an internal error.

#### Scenario: A missing file

- **WHEN** a user runs `psecheck missing.mp4` and the file does not exist
- **THEN** the exit code is 2
- **AND** standard output is empty
- **AND** standard error names the file and says there is no verdict

#### Scenario: A file that is not a video

- **WHEN** a user checks a text file
- **THEN** the exit code is 2

#### Scenario: A file damaged near its end

- **WHEN** a user checks an MP4 file cut short inside its last frame
- **THEN** the exit code is 2
- **AND** standard output is empty

#### Scenario: A still image

- **WHEN** a user checks a PNG file with one picture
- **THEN** the exit code is 2
- **AND** standard error says that a still image gets no verdict

#### Scenario: A report that cannot be written

- **WHEN** a user runs `psecheck --json /nonexistent/report.json video.mp4`
- **THEN** the exit code is 2
- **AND** standard output is empty

### Requirement: No report over the file to check

A report path that names the file to check, or one path for both reports, SHALL end the run with
exit code 2 before the file is read.

#### Scenario: A report over the file to check

- **WHEN** a user runs `psecheck --json video.mp4 video.mp4`
- **THEN** the exit code is 2
- **AND** the file `video.mp4` is unchanged

### Requirement: Summary on standard output

After a complete analysis, unless the JSON report goes to standard output, the command SHALL print
a plain-text summary to standard output: one line per analysed rule set with its name, edition,
analysis version and verdict in words, marked provisional where it is, and no verdict across
rule sets. Under a failing rule set it SHALL give each failure with its kind, time span, clause,
count and area against their limits, in the words of the HTML report. The summary SHALL NOT call a
video safe.

#### Scenario: A failing video

- **WHEN** a video whose whole frame flashes between black and white 10 times per second is
  checked with `--standard itu-r-bt1702-3`
- **THEN** standard output has one line that names ITU-R BT.1702-3 with the verdict "fail"
- **AND** a line under it gives the luminance flash with its time span, "Annex 1, Guideline 1",
  at least 7 transitions in one second against the limit of 6, and 100% of the frame

### Requirement: The photometric model in the summary

Under each rule set's line the summary SHALL name the photometric model of the verdict, in the
words of the HTML report.

#### Scenario: The light of a BT.709 video

- **WHEN** an SDR video tagged BT.709 is checked with `--standard itu-r-bt1702-3,ofcom-annex-1`
- **THEN** the line under ITU-R BT.1702-3 says the light was measured with a BT.1886 display,
  white at 200 cd/m2
- **AND** the line under the Ofcom rule set says it was measured with Ofcom's voltage table

### Requirement: What the verdicts rest on, in the summary

After the rule sets the summary SHALL give the viewing condition where a verdict depends on it,
what about the file the verdicts do not cover, such as other video streams, the interpretations
the verdicts relied on, the evidence notes of the failing rule sets, and what psecheck does not
check yet.

#### Scenario: What a pass does not cover

- **WHEN** any video is checked and the analysis does not check regular patterns
- **THEN** the summary says that psecheck does not check regular patterns yet

### Requirement: Colour only on a terminal

The command SHALL colour the summary only when standard output is a terminal and the environment
variable `NO_COLOR` is unset or empty. A verdict SHALL always be written in words, so the summary
reads the same without colour.

#### Scenario: Output to a pipe

- **WHEN** standard output is a pipe
- **THEN** the summary holds no terminal escape sequence

### Requirement: A stated viewing condition

The command SHALL take a stated viewing condition as `--screen-mm <width>x<height>` together
with `--viewing-distance-mm <distance>`, in whole millimetres above 0, and SHALL end the run with
exit code 2 before any file is read for anything else. Without both, the summary SHALL say which
rule sets relied on the default, which display it assumes, and how to state the real screen and
distance. Refer to ADR 0021 and ADR 0070.

#### Scenario: A stated screen

- **WHEN** a user runs `psecheck --screen-mm 509x286 --viewing-distance-mm 711 video.mp4`
- **THEN** the reports record a stated viewing condition of 509 by 286 mm seen from 711 mm
- **AND** the summary holds no viewing-condition warning

#### Scenario: The default

- **WHEN** a user checks a video under WCAG 2.3.1 without stating a screen
- **THEN** the summary says that the WCAG verdict assumed a display of 1920 by 1080 CSS pixels and
  names `--screen-mm` and `--viewing-distance-mm`

#### Scenario: A screen without a distance

- **WHEN** a user runs `psecheck --screen-mm 509x286 video.mp4`
- **THEN** the exit code is 2

### Requirement: Reports on request

`--json <path>` SHALL write the JSON report to the path, and `--json -` SHALL write it to standard
output in place of the summary. `--html <path>` SHALL write the HTML report to the path, and
`--html -` SHALL end the run with code 2. Both MAY be given in one run. The JSON report SHALL be
valid against the schema in the repository. Neither report SHALL be written when the run ends with
exit code 2.

#### Scenario: JSON to a file and HTML

- **WHEN** a user runs `psecheck --json report.json --html report.html video.mp4`
- **THEN** both files are written, the summary goes to standard output, and the exit code is the
  verdict's

#### Scenario: JSON to standard output

- **WHEN** a user runs `psecheck --json - video.mp4`
- **THEN** standard output holds the JSON report and nothing else

### Requirement: A still frame for each failure

The HTML report SHALL hold one still frame for each failure: the first frame of the failure with
the flash area outlined, scaled down to at most 960 pixels wide where the video is wider.

#### Scenario: A still for a failure

- **WHEN** a 1920 by 1080 video fails one rule set with one failure and `--html` is given
- **THEN** the HTML report holds one still frame of 960 by 540 pixels with the flash area outlined

### Requirement: The input file is identified by its fingerprint

The reports SHALL identify the input file by its name without any directory, its size in bytes and
the SHA3-256 fingerprint of its bytes.

#### Scenario: A known file

- **WHEN** a user checks a file whose bytes have a known SHA3-256 digest
- **THEN** the JSON report gives that digest and the file's name without its directory

### Requirement: What the decoder decided is listed

Each verdict SHALL list as interpretations what the decoder decided for the file and the file did
not state: colour properties without a tag, frames without a stored time, transparent pixels put
on a backdrop, an animated image repeated as a loop, frames whose field order differs from the
first, packets without data, the choice of one of several video streams, and a rotation or pixel
shape that was not applied.

#### Scenario: An animated image

- **WHEN** a user checks an APNG file with two or more frames
- **THEN** every verdict lists the interpretation that the image was analysed as a loop

### Requirement: Progress only on a terminal

While it analyses, the command SHALL show its progress as one line on standard error that it
updates in place, and only when standard error is a terminal. It SHALL clear the line before it
prints the summary or an error.

#### Scenario: Standard error is a pipe

- **WHEN** standard error is a pipe
- **THEN** the command writes nothing to standard error for a file it analyses in full

### Requirement: The command offers the rule sets whose results the report can show

The command SHALL offer each rule set of the analysis whose results the report can show. A rule
set with a relaxed tier or a rule for scene changes is not offered yet, which leaves out the
NHK/JBA guideline. This is recorded in ADR 0088.

#### Scenario: The NHK/JBA guideline is not offered yet

- **WHEN** a user runs `psecheck --help`
- **THEN** standard output does not list `nhk-jba-2020`
