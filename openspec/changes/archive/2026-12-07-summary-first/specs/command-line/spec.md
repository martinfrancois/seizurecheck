## ADDED Requirements

### Requirement: The HTML report without being asked

Unless `--html`, `--no-html` or `--json -` is given, a run that gives a verdict SHALL write the
HTML report as the file's name followed by `.seizurecheck.html` in the working directory, or else
under that name in the temporary directory, skipping the file to check and a report already
placed. When neither directory takes it, the run SHALL keep its verdict and its exit code, and the
summary SHALL say why. Why: `docs/adr/0356-a-run-writes-the-html-report-without-being-asked.md`.

#### Scenario: A run without options

- **WHEN** a user runs `seizurecheck flashing.apng` in a directory that takes files
- **THEN** the directory holds `flashing.apng.seizurecheck.html`, with a still frame for each
  failure
- **AND** the summary's last line is "Full report:      flashing.apng.seizurecheck.html"

#### Scenario: A working directory that takes no report

- **WHEN** the working directory holds a directory named `flashing.apng.seizurecheck.html`
- **THEN** the report is written to the temporary directory, and the summary's last line gives
  that path

#### Scenario: No directory takes the report

- **WHEN** neither the working directory nor the temporary directory takes the report
- **THEN** the exit code is the verdict's
- **AND** the summary's last line says that the report was not written, because no directory
  took it, and names `--html PATH`

#### Scenario: The JSON report on standard output

- **WHEN** a user runs `seizurecheck --json - video.mp4`
- **THEN** no HTML report is written

### Requirement: No HTML report on request

`--no-html` SHALL write no HTML report, and the summary's last line SHALL say so. Given with
`--html`, it SHALL end the run with exit code 2.

#### Scenario: No HTML report

- **WHEN** a user runs `seizurecheck --no-html video.mp4`
- **THEN** no HTML report is written, and the summary's last line says "not written, as
  --no-html asked."
- **AND** `seizurecheck --no-html --html report.html video.mp4` ends with exit code 2

### Requirement: The summary leaves the details to the reports

The summary SHALL leave to the reports the list of interpretations, what their lenient readings
do, the readings not evaluated, the evidence notes and the photometric model of each verdict. After
the rule sets it SHALL say that two transitions make one flash. Why:
`docs/adr/0355-the-summary-gives-the-answer-first-and-leaves-the-details-to-the-reports.md`.

#### Scenario: What the summary leaves to the reports

- **WHEN** a video fails Ofcom only because its leading edges are 9 frames apart at 30 frames per
  second
- **THEN** the HTML report says the failure rests on one interpretation alone, and the summary
  does not

### Requirement: How many failures the summary shows

For a rule set that fails, the verdict line SHALL give the number of failures, and the summary
SHALL show its first failure in time. When there are more, a line SHALL say how many more there
are and that the report holds them, or, without an HTML report, how to list them all. The JSON
and the HTML report SHALL keep every failure.

#### Scenario: A rule set that fails four times

- **WHEN** a video flashes over the whole frame 10 times per second in four bursts of 1 s, after
  5 s of black and then 3 s apart, and is checked with `--standard itu-r-bt1702-3`
- **THEN** the verdict line ends with "fail (4 failures)"
- **AND** the failure that starts first follows it, then "and 3 more failures: see the report."
- **AND** the JSON report lists four failures

#### Scenario: A rule set that fails once

- **WHEN** such a video with one burst is checked with `--standard itu-r-bt1702-3`
- **THEN** the verdict line ends with "fail (1 failure)"
- **AND** the failure follows it, and no line says there are more

#### Scenario: More failures than the summary shows, and no HTML report

- **WHEN** such a video with two bursts is checked with `--standard itu-r-bt1702-3 --no-html`
- **THEN** the line after the failure is "and 1 more failure: run again with --json - to list
  every failure."

## MODIFIED Requirements

### Requirement: Summary on standard output

After a complete analysis, unless the JSON report goes to standard output, the command SHALL print
a plain-text summary to standard output. Its first line SHALL give the number of rule sets
checked, failing and passing, and the exit code. One line per analysed rule set SHALL give its
name, edition, analysis version and verdict in words, marked provisional where it is. The summary
SHALL NOT call a video safe.

#### Scenario: A failing video

- **WHEN** a video whose whole frame flashes between black and white 10 times per second is
  checked with `--standard itu-r-bt1702-3`
- **THEN** the first line of standard output is "1 rule set checked: 1 fails, 0 pass. Exit code
  1."
- **AND** a line names ITU-R BT.1702-3 with the verdict "fail"
- **AND** a line under it gives the luminance flash with its time span and "Annex 1, Guideline
  1", and the lines under that give at least 7 transitions in one second against the limit of 6,
  and 100% of the frame

#### Scenario: A video that passes fits one screen

- **WHEN** a grey video that never changes is checked under every rule set without a stated
  viewing condition
- **THEN** the summary takes 19 lines and 20 rows of a terminal 110 columns wide

### Requirement: Each finding in the summary

Under a rule set the summary SHALL give each failure it shows with its kind, time span and
clause on one line, and on a line of its own under it each limit it breaks other than the flash
limit, each measurement and its area against their limits, what the pattern check found, and if
its clause is a recommendation. It SHALL give each warning with its kind, time span, clause and
area, one sentence per line, in the words of the HTML report.

#### Scenario: A pass through the relaxed tier

- **WHEN** a video whose whole frame flashes 4 times per second for 1 s with a change of 30 cd/m2
  is checked with `--standard nhk-jba-2020`
- **THEN** the NHK/JBA line says "pass"
- **AND** the lines under it give the warning of the relaxed tier with its time span, "rule 1
  (3)" and 100% of the frame against the limit of 25%, one sentence per line

#### Scenario: A relaxed-tier warning under a fail

- **WHEN** a video at 8 frames per second flashes 4 times per second over the whole frame with a
  change within the relaxed tier, and later 4 times per second over half of the frame with a
  change above 40 cd/m2, and is checked with `--standard nhk-jba-2020`
- **THEN** the NHK/JBA line says "fail"
- **AND** the warning of the relaxed tier says that the flashing in its time span stays within the
  limits only under the tier of this rule set that allows more flashes for a short time, and not
  that the video passes

#### Scenario: Scene changes

- **WHEN** a video's first failure under the NHK/JBA guideline is on scene changes of the whole
  frame
- **THEN** the failure's first line ends with "rule 2:", and the lines under it give the count
  against the limit of 3 and "Largest scene change: 100% of the frame (80% or more makes a frame a
  scene change)"
- **AND** the summary does not say "Limit: scene changes"

### Requirement: What the verdicts rest on, in the summary

After the rule sets the summary SHALL give the viewing condition where a verdict depends on it,
what about the file the verdicts do not cover, such as other video streams, one sentence per
line, how many interpretations the verdicts rest on, each counted once, and that the reports list
each, and what seizurecheck does not check yet.

#### Scenario: What a pass does not cover

- **WHEN** any video is checked
- **THEN** the summary says that seizurecheck does not check flashes on a moving object yet, so a
  pass says nothing about them

#### Scenario: An interlaced file

- **WHEN** a video whose frames hold two interlaced fields is checked
- **THEN** the same sentence also names flashes between the two fields of an interlaced frame

#### Scenario: The interpretations

- **WHEN** a grey video that never changes is checked under every rule set
- **THEN** the summary says "The verdicts rest on 51 interpretations of the standards; the
  reports list each with its lenient reading.", 51 being the number of distinct identifiers in the
  JSON report

#### Scenario: The evidence notes

- **WHEN** a video fails ITU-R BT.1702-3 on luminance flashes alone
- **THEN** the HTML and JSON reports hold its evidence notes, such as the one on the red
  distance, and the summary does not

#### Scenario: A frame missing from the grid

- **WHEN** an H.264 video at 25 frames per second lacks the frame at 0.2 s
- **THEN** the summary gives each sentence of the note about the empty slot on a line of its own

### Requirement: The summary points to what a pass does not cover

The summary SHALL end with the address of the page that lists every known case a pass does not
cover, the address of `docs/reading-the-output.md`, both at the same Git reference as the HTML
report's links to decision records, and on its last line where the HTML report is, whatever the
verdicts. Refer to ADR 0193
(`docs/adr/0193-a-pass-names-its-limits-on-one-page-that-a-test-ties-to-the-code.md`).

#### Scenario: A pass and a fail

- **WHEN** a video that passes and one that fails are each checked by a development build
- **THEN** both summaries end with "Limits of a pass:
  https://github.com/martinfrancois/seizurecheck/blob/main/docs/what-a-pass-does-not-cover.md",
  "How to read this:
  https://github.com/martinfrancois/seizurecheck/blob/main/docs/reading-the-output.md" and "Full
  report:      " followed by the file's name and `.seizurecheck.html`

### Requirement: A stated viewing condition

The command SHALL take a stated viewing condition as `--screen-mm <width>x<height>` together
with `--viewing-distance-mm <distance>`, in whole millimetres above 0; one without the other SHALL
end the run with exit code 2. The summary SHALL say the viewing condition stated, or, when a rule
set with a window or a pattern rule relied on the default, what it assumed and how to state
another, in two lines, with the distances of patterns only under a pattern rule. Refer to ADRs
0021, 0070 and 0339.

#### Scenario: A stated screen

- **WHEN** a user runs `seizurecheck --screen-mm 509x286 --viewing-distance-mm 711 video.mp4`
- **THEN** the reports record a stated viewing condition of 509 by 286 mm seen from 711 mm
- **AND** the summary says "Viewing condition: a 509 x 286 mm screen seen from 711 mm, as you
  stated." and holds no assumed viewing condition

#### Scenario: The default

- **WHEN** a user checks a video under WCAG 2.3.1 without stating a screen
- **THEN** the summary says "Assumed: the video fills a 1920 x 1080 CSS-pixel display." and names
  `--screen-mm` and `--viewing-distance-mm` on the next line

#### Scenario: A rule set with a pattern rule

- **WHEN** a user checks a video under ITU-R BT.1702-3 alone without stating a screen
- **THEN** the summary says what it assumed about the viewing distance of patterns

#### Scenario: A screen without a distance

- **WHEN** a user runs `seizurecheck --screen-mm 509x286 video.mp4`
- **THEN** the exit code is 2

### Requirement: Reports on request

`--json <path>` SHALL write the JSON report to the path, and `--json -` SHALL write it to standard
output in place of the summary. `--html <path>` SHALL write the HTML report to the path in place
of the one a run writes without being asked, and `--html -` SHALL end the run with code 2. Both
MAY be given in one run. The JSON report SHALL be valid against the schema in the repository.
Neither report SHALL be written when the run ends with exit code 2.

#### Scenario: JSON to a file and HTML

- **WHEN** a user runs `seizurecheck --json report.json --html report.html video.mp4`
- **THEN** both files are written, the summary goes to standard output and ends with "Full
  report:      report.html", and the exit code is the verdict's

#### Scenario: JSON to standard output

- **WHEN** a user runs `seizurecheck --json - video.mp4`
- **THEN** standard output holds the JSON report and nothing else

### Requirement: A verdict for a time range says so

When the command checks a time range, the summary SHALL follow its first line with lines that
name the range, say where the check began to read, and say that each verdict covers this time
range only, says nothing about the rest of the file, and can differ from what a check of the
whole file finds in the range.

#### Scenario: The first line of the summary

- **WHEN** a user checks a video with `--to 2.5`
- **THEN** the first line gives the counts and the exit code, and the lines after it are "Only part of the file was checked: from 0:00.00 to
  0:02.50.", "seizurecheck read from 0:00.00, so that the flashes and patterns just before the
  range count.", "Each verdict covers this time range only and says nothing about the rest of the
  file." and "A check of the whole file can give another result in this time range."

### Requirement: The summary gives the share of balanced transitions

Where a failure for luminance flashes that the summary shows names an interpretation, the summary
SHALL give, in two lines under the failure, the share of its transitions that are balanced in the words of the HTML
report, that the failure may be a false alarm if motion alone made these transitions, that it is
real if an area flashes, that they count as flashing either way, and that the report's stills
show which. Refer to ADR 0289.

#### Scenario: Lights that are lit in turn

- **WHEN** a video of lights in two groups that are lit in turn, 4 changes per second over half
  of the frame, is checked with `--standard itu-r-bt1702-3`
- **THEN** the last two lines of the failure are "100% of the transitions of this failure are
  balanced, so it may be a false alarm if motion alone made them." and "It is real if an area
  flashes. Either way they count as flashing; the report's stills show which."
- **AND** the summary does not hold the words of `motion-counts-as-flashing`, which the reports
  hold

#### Scenario: A flash of the whole frame

- **WHEN** a video whose whole frame flashes 4 times per second is checked
- **THEN** the summary does not say "are balanced"

### Requirement: Standard output holds no control character from the file

The summary SHALL quote no file name but the path of the HTML report on its last line, with each
control character written as its escape. The JSON report SHALL write each control character
inside a string as a JSON escape, U+007F to U+009F included. Why:
`docs/adr/0335-messages-printed-to-a-terminal-replace-control-characters.md` and
`docs/adr/0356-a-run-writes-the-html-report-without-being-asked.md`.

#### Scenario: A video whose name holds control characters

- **WHEN** a user on Unix checks a video that fails a selected rule set, under a UTF-8 name
  that holds control characters
- **THEN** the exit code is 1
- **AND** the summary but its last line is the one the same video gets under a plain name, and
  its last line gives the report's name with each control character as its escape
- **AND** the JSON report on standard output holds no control character but line feeds and
  gives the file's name

### Requirement: A time range keeps the area of a failure for scene changes

When a failure for scene changes reaches into a time range from the margin before it, the JSON
report, the HTML report and, when it shows the failure, the summary SHALL give the largest scene
change of its frames in the margin too. A failure for scene changes that began more than 3 s
before the range can give a different area from the whole file's, as ADR 0173 records.

#### Scenario: A range that holds only the end of a failure for scene changes

- **WHEN** a video flashes from 3 s to 4 s and a user checks it against the NHK/JBA guideline with
  `--from 4.7 --to 8`, after the last scene change of its failure
- **THEN** the exit code is 1
- **AND** the JSON report holds one failure for scene changes, from 4.7 s, over the whole frame
- **AND** the summary and the HTML report say "Largest scene change: 100% of the frame"

## REMOVED Requirements

### Requirement: The photometric model in the summary

**Reason**: The photometric model is a fixed reference a user cannot set, and the summary leaves it
to the reports (ADR 0355).

**Migration**: The HTML report says "Light measured with ..." under each rule set, and the JSON
report gives `photometric_model`.

### Requirement: The summary says what the lenient readings do

**Reason**: martinfrancois directed that the summary hold no interpretation list and no
lenient-reading sentences (ADR 0355).

**Migration**: The HTML and JSON reports say what the lenient readings do to each failure and
whether a rule set would pass under them, as the report capability requires.
