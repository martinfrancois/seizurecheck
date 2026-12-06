# Spec Delta

## MODIFIED Requirements

### Requirement: Every rule set unless the user selects some

Without `--standard` the command SHALL analyse the file under every rule set it offers. With
`--standard` it SHALL analyse it under the selected rule sets only, in the order seizurecheck lists
them, each once. `--standard` SHALL take a rule set's identifier or several separated by commas,
and MAY be given more than once.

#### Scenario: One rule set selected

- **WHEN** a user runs `seizurecheck --standard wcag-2-3-1 video.mp4`
- **THEN** the output and the reports hold the WCAG 2.3.1 verdict and no other

#### Scenario: Several rule sets in two ways

- **WHEN** a user runs `seizurecheck --standard ofcom-annex-1,itu-r-bt1702-3 --standard ofcom-annex-1
  video.mp4`
- **THEN** the output holds the ITU-R BT.1702-3 verdict, then the Ofcom verdict, once each

#### Scenario: No selection

- **WHEN** a user runs `seizurecheck video.mp4`
- **THEN** the output holds one verdict for each of the six rule sets, the NHK/JBA guideline
  last

### Requirement: Summary on standard output

After a complete analysis, unless the JSON report goes to standard output, the command SHALL print
a plain-text summary to standard output: one line per analysed rule set with its name, edition,
analysis version and verdict in words, marked provisional where it is, and no verdict across
rule sets. The summary SHALL NOT call a video safe.

#### Scenario: A failing video

- **WHEN** a video whose whole frame flashes between black and white 10 times per second is
  checked with `--standard itu-r-bt1702-3`
- **THEN** standard output has one line that names ITU-R BT.1702-3 with the verdict "fail"
- **AND** a line under it gives the luminance flash with its time span, "Annex 1, Guideline 1",
  at least 7 transitions in one second against the limit of 6, and 100% of the frame

## ADDED Requirements

### Requirement: An identifier of no rule set is refused

An identifier of no rule set the command offers SHALL end the run with exit code 2 before any file
is read, with a message that lists the identifiers the command offers.

#### Scenario: An unknown identifier

- **WHEN** a user runs `seizurecheck --standard wcag-2-2 video.mp4`
- **THEN** the exit code is 2
- **AND** standard error lists the six identifiers the command offers

### Requirement: Every limit of the NHK/JBA guideline is reported

The command SHALL report each failure of the NHK/JBA guideline with the limit it breaks, and each
pass through its relaxed tier as a warning. The decision is recorded in ADR 0147.

#### Scenario: A pass through the relaxed tier under the NHK/JBA guideline

- **WHEN** the whole frame flashes 4 times per second for 1 s with a change of 30 cd/m2 under the
  NHK/JBA guideline
- **THEN** the run exits with 0 and the report has a warning of the relaxed tier

### Requirement: A pattern finding is a verdict

A failure or a warning of the pattern check SHALL reach the reports and the summary like any
other finding, and the run SHALL end with exit code 0 or 1 by the verdicts. A pattern failure
SHALL give its kind, clause, whether the clause is a recommendation, time span, stripe pairs
against the pairs that count, pattern area against the area limit, onset, stripe periods and
even stripes. A pattern warning SHALL give its kind, clause, time span and area against the
limit it is over.

#### Scenario: A stationary pattern over the whole frame

- **WHEN** upright black and white stripes with a period of 10 pixels fill a 640 by 360 frame for
  1 s and the file is checked with every rule set
- **THEN** the exit code is 1
- **AND** ITU-R BT.1702-3, Ofcom, ISO 9241-391 and the NHK/JBA guideline fail with a stationary
  pattern over 100% of the frame, and WCAG 2.3.1 and the Trace Center 2024 proposal pass

### Requirement: Each finding in the summary

Under a rule set the summary SHALL give each failure with its kind, time span, clause, the limit
it breaks where that is not the flash limit or the area limit of a pattern, its measurements and
its area against their limits, what the pattern check found for a pattern failure, and whether
its clause is a recommendation. It SHALL give each warning with its kind, time span, clause and
area. Both SHALL be in the words of the HTML report.

#### Scenario: A pass through the relaxed tier

- **WHEN** a video whose whole frame flashes 4 times per second for 1 s with a change of 30 cd/m2
  is checked with `--standard nhk-jba-2020`
- **THEN** the NHK/JBA line says "pass"
- **AND** a line under it gives the warning of the relaxed tier with its time span, "rule 1 (3)"
  and 100% of the frame against the limit of 25%

### Requirement: The measurements of each NHK/JBA limit

A failure of the tier's flashes SHALL give the count against 10 transitions in one second; one of
the tier's strength SHALL give the strength limit and the pixels with a stronger run against 25%
of the frame; one of the tier's duration SHALL give how long the flashing lasted against 2 s; one
for scene changes SHALL give the count of scene changes against 3 in one second and the pixels of
the largest scene change against 80% of the frame.

#### Scenario: Flashing too strong for the relaxed tier

- **WHEN** the whole frame flashes 4 times per second for 1 s between 0 and 50 cd/m2 under the
  NHK/JBA guideline
- **THEN** the run exits with 1 and the failure names the tier's strength limit of 40 cd/m2 and
  100% of the frame with a stronger run

#### Scenario: Scene changes

- **WHEN** the whole frame changes between black and white 8 times in one second under the
  NHK/JBA guideline
- **THEN** the report has a failure of kind `scene_change` with at least 4 scene changes in one
  second against the limit of 3

## REMOVED Requirements

### Requirement: The command offers the rule sets whose results the report can show

**Reason**: The report can show every result of every rule set, so the command offers all six.
ADR 0147 supersedes ADR 0088.

**Migration**: A script that left out `nhk-jba-2020` because the command refused it can now pass
it. A run without `--standard` gives one more verdict, which can turn exit code 0 into 1.

### Requirement: An unknown rule set is refused

**Reason**: Its second scenario, a rule set the command does not offer yet, no longer exists: the
command offers every rule set. The requirement is now "An identifier of no rule set is refused".

**Migration**: None. An identifier of no rule set still ends the run with exit code 2.
