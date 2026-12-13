# Spec Delta

## MODIFIED Requirements

### Requirement: A report is written to a file the run creates

The command SHALL write each report that goes to a file first to a file it creates new in the
destination's directory, named `.`, six random characters and `.seizurecheck-partial`, and then
rename it to the destination, never writing through a file or link already there. Why:
`docs/adr/0336-the-report-is-written-to-a-new-temporary-file-beside-its-destination.md`.

#### Scenario: A link beside the report

- **WHEN** the directory of `report.json` holds a link `.report.json.seizurecheck-partial` to
  another file, and a user on Unix runs `seizurecheck --json report.json video.mp4`
- **THEN** the other file and the link are unchanged
- **AND** `report.json` is a file that holds the report

#### Scenario: Two report paths that come to name one file

- **WHEN** the path of the HTML report names the JSON report's file once that report is in place,
  as `--json REPORT` and `--html report` do on a file system that ignores case
- **THEN** the exit code is 2, and the run tries to remove the JSON report it placed, as after any
  failure

#### Scenario: A link at a report's path

- **WHEN** a user gives `--html report.html` where `report.html` is a link to the path given to
  `--json`, and no file is at that path yet
- **THEN** both reports are written, and `report.html` is a file in place of the link

#### Scenario: The permissions of a report

- **WHEN** a user on Unix, in a directory without a default ACL, with the umask 077 runs `seizurecheck --json report.json video.mp4`
- **THEN** `report.json` has the mode 0600
- **AND** under the umask 002 it has the mode 0664

#### Scenario: A report name of 255 bytes

- **WHEN** a user on Unix gives `--json` a path whose file name is 255 bytes long, on a file
  system that allows names of that length
- **THEN** the report is written there

#### Scenario: A report path over the Windows path limit

- **WHEN** a user on Windows gives `--json` a path longer than 260 UTF-16 code units
- **THEN** the report is written there
