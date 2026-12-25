## ADDED Requirements

### Requirement: A summary without room beside the HTML report

When the summary goes to a regular file whose disk has no room for all of it, and the run placed an HTML
report it was not asked for, the command SHALL remove that report and write the rest of the summary. The
last value labelled "Report" SHALL say that the report was removed. The command SHALL NOT change or
remove what the file already holds. Why:
`docs/adr/0606-the-report-nobody-asked-for-leaves-the-summary-its-room.md`.

#### Scenario: The HTML report takes the last room

- **WHEN** a user runs `seizurecheck video.mp4 >> log.txt` on a disk that has room for the HTML report
  and only for the first line of the summary, and no failure of the video has balanced transitions
- **THEN** the exit code is the verdict's, and there is no HTML report
- **AND** `log.txt` holds what it held before and one whole summary, whose value labelled "Report" says
  that the report was removed again, as its disk has no room for it and the summary

#### Scenario: The path of the HTML report is already written

- **WHEN** the disk has room for all of the summary but its last line
- **THEN** the rest of the summary follows, and after it a second value labelled "Report" that says that
  the report was removed again
- **AND** a warning on standard error says so too

#### Scenario: An HTML report that was asked for

- **WHEN** a user runs `seizurecheck --html report.html video.mp4 > summary.txt` on such a disk
- **THEN** the exit code is 3, and the run leaves no report

## MODIFIED Requirements

### Requirement: A reader that stops early

When the program that reads standard output stops before it has read everything, the command SHALL
print no message about it, keep the reports it wrote and exit with the code it would give had
everything been read: the code of the verdict for a check, and 0 for `--help` and `--version`.
This SHALL hold on Linux, macOS and Windows. See ADR 0520
(`docs/adr/0520-a-reader-that-stops-early-changes-nothing-about-the-run.md`).

#### Scenario: A reader that takes the first lines only

- **WHEN** a user runs `seizurecheck --json report.json video.mp4` into a program that exits
  without reading, and the video fails a rule set
- **THEN** standard error is empty
- **AND** the exit code of seizurecheck is 1
- **AND** `report.json` and the HTML report stay

#### Scenario: The JSON report without a reader

- **WHEN** a user runs `seizurecheck --json - video.mp4` into a program that exits without reading,
  and the video passes every rule set
- **THEN** standard error is empty and the exit code of seizurecheck is 0

#### Scenario: The help without a reader

- **WHEN** a user runs `seizurecheck --help` into a program that exits without reading
- **THEN** standard error is empty and the exit code of seizurecheck is 0

#### Scenario: Standard output on a full disk

- **WHEN** standard output goes to a file on a disk that has no space left, even without the HTML report
  nobody asked for
- **THEN** the exit code is 3, standard error says that standard output cannot be written, and the
  run leaves no report

### Requirement: No complete report without a verdict

When a run that checks a file exits with code 2 or 3, standard output SHALL NOT hold a complete JSON
report or a complete summary. It SHALL be empty, except when writing to it failed partway: then it
MAY hold the start of what was being written, or a summary without the line after it that the HTML
report was removed (ADR 0606). A JSON report ends with a line feed. Without that last
byte it is not complete, although a parser can read it.

#### Scenario: The disk fills up during the JSON report

- **WHEN** a user runs `seizurecheck --json - video.mp4 > report.json`, and the disk takes only the
  first part of the report
- **THEN** the exit code is 3 and standard error says that standard output cannot be written
- **AND** `report.json` does not hold a complete report
