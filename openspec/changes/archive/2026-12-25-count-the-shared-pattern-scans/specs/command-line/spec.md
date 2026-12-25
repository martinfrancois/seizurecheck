## ADDED Requirements

### Requirement: Counts of the shared pattern scan

With `--count-shared-pattern-scans`, which the help SHALL leave out, the command SHALL write one line
to standard error after a verdict. It SHALL count the pattern scans that serve two rule sets at once
and read part of the lines first, knew of unchanged lines, left such lines out, and compared the lines
of both rule sets, each among the ones before. Reports and exit codes SHALL stay the same. Why:
`docs/adr/0497-the-release-check-sees-the-shared-pattern-scan-run.md`.

#### Scenario: A run on one thread

- **WHEN** a video is checked with `--threads 1 --count-shared-pattern-scans --json -`
- **THEN** standard error says "shared pattern scan: part of the lines first 0, unchanged lines
  known 0, left out 0, lines of two rule sets compared 0"
- **AND** the report and the exit code are the same as without the option

#### Scenario: A regular pattern at the area limit on four threads

- **WHEN** all six rule sets check a progressive 8-bit SDR video with a little colour, of 120 frames of
  320 by 180 pixels at 24 frames a second, with
  `--threads 4 --memory 1GB --count-shared-pattern-scans --json -`
- **AND** light and dark bars change places over a quarter of the frame, on a ground that stands still
- **AND** two columns hold the same bars, too thin for a pattern
- **AND** a patch that never changes has two bright halves that only NHK/JBA tells apart
- **THEN** each of the four counts is above 0
- **AND** the report is the same as on one thread
