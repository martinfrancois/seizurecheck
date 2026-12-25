## ADDED Requirements

### Requirement: A disk without room for the pictures of the report

When a picture for the HTML report or a report can't be written while pictures wait on the disk,
the command SHALL give their room back and write the report again. When they need more memory than
`--memory` or the system leaves and no folder takes the HTML report with them, that report SHALL have
no still frames, and standard error SHALL say so. An HTML report nobody asked for SHALL never take
the room of the JSON report. Why: `docs/adr/0605-the-pictures-of-the-report-leave-a-full-disk.md`.

#### Scenario: Room for the reports alone

- **WHEN** a video with failures is checked with `--html` and `--json`, or with `--json` alone, on a
  disk that has room for both reports but not for the pictures beside them
- **THEN** the exit code is the verdict's
- **AND** both reports are the same as on a disk with room

#### Scenario: No room for the HTML report

- **WHEN** a video with failures is checked with `--json` alone on a disk that has room for the JSON
  report but not for the HTML report, and the temporary directory takes no file
- **THEN** the exit code is the verdict's and the JSON report is written
- **AND** the summary's value labelled "Report" says that the HTML report was not written

#### Scenario: Neither room nor memory

- **WHEN** the pictures find no room on the disk and need more memory than the check may take
- **THEN** the HTML report is written without still frames, and the verdict stays
- **AND** a warning on standard error says that the report has none
