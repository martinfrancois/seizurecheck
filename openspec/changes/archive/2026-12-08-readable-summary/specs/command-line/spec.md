## MODIFIED Requirements

### Requirement: Help lists the rule sets

`seizurecheck --help` SHALL print the usage to standard output and exit with code 0. The usage SHALL
list every rule set the command offers in the order of the summary, each with the identifier
`--standard` takes, its short name, its name and its edition, taken from the rule sets
themselves, and SHALL name the FFmpeg version built into the program and its licence. When
`--help` comes with any other argument, the command SHALL check no file and exit with code 2.

#### Scenario: Help is requested

- **WHEN** a user runs `seizurecheck --help`
- **THEN** standard output lists `wcag-2-3-1` first and `nhk-jba-2020` last, `itu-r-bt1702-3`
  with "ITU-R BT.1702-3", and each rule set the command offers with its identifier, short name,
  name and edition
- **AND** the exit code is 0

#### Scenario: Help with a file

- **WHEN** a user runs `seizurecheck --help video.mp4`
- **THEN** the exit code is 2

### Requirement: Summary on standard output

After a complete analysis, unless the JSON report goes to standard output, the command SHALL print
a plain-text summary to standard output. Its first line SHALL say whether the check fails or
passes with a symbol and a word, how many of the rule sets checked fail or pass, and the exit
code. One row per analysed rule set, in the order of `RULE_SETS`, SHALL give its short name and
its verdict as a symbol and a word. The summary SHALL NOT
call a video safe.

#### Scenario: A failing video

- **WHEN** a video whose whole frame flashes between black and white 10 times per second is
  checked with `--standard itu-r-bt1702-3`
- **THEN** the first line of standard output starts with "✘ Fails 1 of 1 rule set" and ends with
  "exit code 1"
- **AND** a row starts with "✘ ITU-R BT.1702-3  fail" and gives the luminance flash with its time
  span, "7+ transitions a second (max 6)" and "100% of the frame (max 25%)"

#### Scenario: A video that passes fits one screen

- **WHEN** a grey video that never changes is checked under every rule set without a stated
  viewing condition
- **THEN** the summary takes 15 lines, each but the address lines at most 100 columns wide, and
  starts with "✔ Passes 6 of 6 rule sets"

### Requirement: Each finding in the summary

On a rule set's row the summary SHALL give the first failure with its time span, its kind, "relaxed
tier" for a failure under that tier, and each value it measured with the limit it broke, an area
with its region. Each warning SHALL take a row of its own with its time span and its area against
the limit it is over. The values come from the report crate, formatted as in the HTML report;
"max N" SHALL stand only where more than N fails.

#### Scenario: A pass through the relaxed tier

- **WHEN** a video whose whole frame flashes 4 times per second for 1 s with a change of 30 cd/m2
  is checked with `--standard nhk-jba-2020`
- **THEN** the NHK/JBA row says "pass"
- **AND** a row gives the warning with its time span, "flashing within the limits only under the
  relaxed tier" and "100% of the frame (limit 25%)"

#### Scenario: A relaxed-tier warning under a fail

- **WHEN** a video at 8 frames per second flashes 4 times per second over the whole frame with a
  change within the relaxed tier, and later 4 times per second over half of the frame with a
  change above 40 cd/m2, and is checked with `--standard nhk-jba-2020`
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

### Requirement: What the verdicts rest on, in the summary

After the rule sets the summary SHALL give, each as a value after its label, what about the file
the verdicts do not cover, such as other video streams, under "Note", the viewing condition where a
verdict depends on it under "Screen", and what seizurecheck does not check yet under "Not
checked". The summary SHALL leave the interpretations and their count to the reports.

#### Scenario: What a pass does not cover

- **WHEN** any video is checked
- **THEN** the value labelled "Not checked" starts with "flashes on an object that moves across
  the picture; a pass says nothing about them"

#### Scenario: An interlaced file

- **WHEN** a video whose frames hold two interlaced fields is checked
- **THEN** the same value also names flashes between the two fields of an interlaced frame

#### Scenario: The interpretations

- **WHEN** a grey video that never changes is checked under every rule set
- **THEN** the summary neither lists nor counts the interpretations, and the reports list each,
  the JSON report with its lenient reading

#### Scenario: The evidence notes

- **WHEN** a video fails ITU-R BT.1702-3 on luminance flashes alone
- **THEN** the HTML and JSON reports hold its evidence notes, such as the one on the red
  distance, and the summary does not

#### Scenario: A frame missing from the grid

- **WHEN** an H.264 video at 25 frames per second lacks the frame at 0.2 s
- **THEN** a value labelled "Note" gives the note about the empty slot

### Requirement: The summary points to what a pass does not cover

The summary SHALL give, under "Not checked", the address of the page that lists every known case a
pass does not cover, then under "Report" where the HTML report is, and on its last line under
"Help" the address of `docs/reading-the-output.md`, both addresses at the same Git reference as
the HTML report's links to decision records, whatever the verdicts. Refer to ADR 0193
(`docs/adr/0193-a-pass-names-its-limits-on-one-page-that-a-test-ties-to-the-code.md`).

#### Scenario: A pass and a fail

- **WHEN** a video that passes and one that fails are each checked by a development build
- **THEN** both summaries end with
  "https://github.com/martinfrancois/seizurecheck/blob/main/docs/what-a-pass-does-not-cover.md"
  on the line after "Not checked", "Report       " followed by the file's name and
  `.seizurecheck.html`, and the value labelled "Help",
  "https://github.com/martinfrancois/seizurecheck/blob/main/docs/reading-the-output.md"

### Requirement: Colour only on a terminal

With `--color auto`, the default, the command SHALL style the summary only when standard output is
a terminal and the environment variable `NO_COLOR` is unset or empty; `--color always` and
`--color never` SHALL decide it for any output. The styles SHALL be bold for the first line and
the names of the rule sets, and red for ✘ and green for ✔ alone. A verdict SHALL always be a
symbol and a word, so the summary reads the same without styles.

#### Scenario: Output to a pipe

- **WHEN** standard output is a pipe and `--color` is not given
- **THEN** the summary holds no terminal escape sequence

#### Scenario: CLICOLOR_FORCE on a pipe

- **WHEN** standard output is a pipe, `--color` is not given and `CLICOLOR_FORCE` is set
- **THEN** the summary holds no terminal escape sequence

#### Scenario: Colour asked for

- **WHEN** a user runs `seizurecheck --color always` with `NO_COLOR` set, and standard output is
  a pipe
- **THEN** the summary holds the styles, and without them it is the summary of `--color never`

### Requirement: A stated viewing condition

The command SHALL take a stated viewing condition as `--screen-mm <width>x<height>` together
with `--viewing-distance-mm <distance>`, in whole millimetres above 0; one without the other SHALL
end the run with exit code 2. Under "Screen" the summary SHALL give the stated condition, or what
a rule set with a window or a pattern rule assumed and an example of both options. Refer to ADRs
0021, 0070 and 0339.

#### Scenario: A stated screen

- **WHEN** a user runs `seizurecheck --screen-mm 509x286 --viewing-distance-mm 711 video.mp4`
- **THEN** the reports record a stated viewing condition of 509 by 286 mm seen from 711 mm
- **AND** the value labelled "Screen" is "509×286 mm, seen from 711 mm, as you stated"

#### Scenario: The default

- **WHEN** a user checks a video under WCAG 2.3.1 without stating a screen
- **THEN** the value labelled "Screen" starts with "assumed 1920×1080 full screen" and its next
  line is "set yours (example): --screen-mm 509x286 --viewing-distance-mm 711"

#### Scenario: A rule set with a pattern rule

- **WHEN** a user checks a video under ITU-R BT.1702-3 alone without stating a screen
- **THEN** the value labelled "Screen" says "patterns seen from 3.2–9 screen heights away"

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
- **THEN** both files are written, the summary goes to standard output and its value labelled
  "Report" is "report.html", and the exit code is the verdict's

#### Scenario: JSON to standard output

- **WHEN** a user runs `seizurecheck --json - video.mp4`
- **THEN** standard output holds the JSON report and nothing else

### Requirement: A verdict for a time range says so

When the command checks a time range, the summary SHALL follow its first line with a value
labelled "Checked" that names the range, says where the check began to read, and says that the
verdicts say nothing about the rest of the file and that a check of the whole file can differ in
the range.

#### Scenario: The first line of the summary

- **WHEN** a user checks a video with `--to 2.5`
- **THEN** the first line gives the answer and the exit code, and the value labelled "Checked" on
  the lines after it is "0:00.00–0:02.50 only, read from 0:00.00; the verdicts say nothing about
  the rest of the file, and a check of the whole file can differ in this range"

### Requirement: A pattern finding is a verdict

A pattern finding SHALL reach the reports and the summary like any other, and the run SHALL end
with exit code 0 or 1 by the verdicts. A pattern failure SHALL give in the reports its kind,
clause, whether the clause is a recommendation, time span, stripe pairs and area against their
limits, onset, stripe periods and even stripes, and in the summary its time span, stripe pairs
and area against their limits. A pattern warning SHALL give its time span and area against the
limit it is over.

#### Scenario: A stationary pattern over the whole frame

- **WHEN** upright black and white stripes with a period of 10 pixels fill a 640 by 360 frame for
  1 s and the file is checked with every rule set
- **THEN** the exit code is 1
- **AND** ITU-R BT.1702-3, Ofcom, ISO 9241-391 and the NHK/JBA guideline fail with a stationary
  pattern over 100% of the frame, and WCAG 2.3.1 and the Trace Center 2024 proposal pass

### Requirement: The summary gives the share of balanced transitions

Where a failure for luminance flashes that the summary shows names an interpretation, the summary
SHALL give, after the values of the failure, the share of its transitions that are balanced, that
the failure may be a false alarm if motion alone made them, real if an area flashes, that they
count as flashing either way, and that the report's stills show which. Refer to ADR 0289.

#### Scenario: Lights that are lit in turn

- **WHEN** a video of lights in two groups that are lit in turn, 4 changes per second over half
  of the frame, is checked with `--standard itu-r-bt1702-3`
- **THEN** the failure's row ends with "100% of the transitions of this failure are balanced: it
  may be a false alarm if motion alone made them, real if an area flashes; they count as flashing
  either way, and the report's stills show which"
- **AND** the summary does not hold the words of `motion-counts-as-flashing`, which the reports
  hold

#### Scenario: A flash of the whole frame

- **WHEN** a video whose whole frame flashes 4 times per second is checked
- **THEN** the summary does not say "are balanced"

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
- **AND** the HTML report says "Largest scene change: 100% of the frame" and the summary
  "largest scene change 100% of the frame"

### Requirement: Standard output holds no control character from the file

The summary SHALL quote no file name but the path of the HTML report on its line labelled
"Report", with each control character written as its escape. The JSON report SHALL write each
control character inside a string as a JSON escape, U+007F to U+009F included. Why:
`docs/adr/0335-messages-printed-to-a-terminal-replace-control-characters.md` and
`docs/adr/0356-a-run-writes-the-html-report-without-being-asked.md`.

#### Scenario: A video whose name holds control characters

- **WHEN** a user on Unix checks a video that fails a selected rule set, under a UTF-8 name
  that holds control characters
- **THEN** the exit code is 1
- **AND** the summary but its line labelled "Report" is the one the same video gets under a plain
  name, and that line gives the report's name with each control character as its escape
- **AND** the JSON report on standard output holds no control character but line feeds and
  gives the file's name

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
- **AND** the summary's value labelled "Report" is "flashing.apng.seizurecheck.html"

#### Scenario: A working directory that takes no report

- **WHEN** the working directory holds a directory named `flashing.apng.seizurecheck.html`
- **THEN** the report is written to the temporary directory, and the summary's value labelled
  "Report" gives that path

#### Scenario: No directory takes the report

- **WHEN** neither the working directory nor the temporary directory takes the report
- **THEN** the exit code is the verdict's
- **AND** the summary's value labelled "Report" says that the report was not written, as no
  directory took it, and names `--html PATH`

#### Scenario: The JSON report on standard output

- **WHEN** a user runs `seizurecheck --json - video.mp4`
- **THEN** no HTML report is written

### Requirement: No HTML report on request

`--no-html` SHALL write no HTML report, and the summary's value labelled "Report" SHALL say so.
Given with `--html`, it SHALL end the run with exit code 2.

#### Scenario: No HTML report

- **WHEN** a user runs `seizurecheck --no-html video.mp4`
- **THEN** no HTML report is written, and the summary's value labelled "Report" starts with "not
  written, as --no-html asked"
- **AND** `seizurecheck --no-html --html report.html video.mp4` ends with exit code 2

### Requirement: How many failures the summary shows

For a rule set that fails, the summary SHALL show its first failure in time and, when there are
more, "+N more failures" after it. Without an HTML report and with failures left out, the value
labelled "Report" SHALL say how to list them all. The JSON and the HTML report SHALL keep every
failure.

#### Scenario: A rule set that fails four times

- **WHEN** a video flashes over the whole frame 10 times per second in four bursts of 1 s, after
  5 s of black and then 3 s apart, and is checked with `--standard itu-r-bt1702-3`
- **THEN** the rule set's one failure row starts at 0:05 and ends with "+3 more failures"
- **AND** the JSON report lists four failures

#### Scenario: A rule set that fails once

- **WHEN** such a video with one burst is checked with `--standard itu-r-bt1702-3`
- **THEN** the rule set has one failure row, and nothing says there are more

#### Scenario: More failures than the summary shows, and no HTML report

- **WHEN** such a video with two bursts is checked with `--standard itu-r-bt1702-3 --no-html`
- **THEN** the failure ends with "+1 more failure", and the value labelled "Report" is "not
  written, as --no-html asked; run again with --json - to list every failure"

### Requirement: The summary leaves the details to the reports

The summary SHALL leave to the reports the full name, edition and analysis version of each rule
set, the clause of each finding, what a flash is, the list and the count of interpretations, what
their lenient readings do, the readings not evaluated, the evidence notes and the photometric
model of each verdict. Why:
`docs/adr/0362-the-summary-is-one-aligned-line-per-rule-set-in-the-readers-order.md`.

#### Scenario: What the summary leaves to the reports

- **WHEN** a video fails Ofcom only because its leading edges are 9 frames apart at 30 frames per
  second
- **THEN** the HTML report says the failure rests on one interpretation alone, and the summary
  does not
