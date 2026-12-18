## ADDED Requirements

### Requirement: A report path that takes no file is refused before the file is read

Before it reads the file to check, for each report to a file (`--json PATH` other than `-`,
`--html PATH`) the command SHALL create the side file the final write makes in the report's
directory and remove it. On failure it SHALL exit 2, print nothing to standard output, and say
on standard error the option, the report path, the reason in words, that nothing was checked,
and that there is no verdict.

#### Scenario: A JSON report in a missing directory

- **WHEN** a user runs `seizurecheck --json <missing directory>/report.json missing.mp4` and
  neither the directory nor the file to check exists
- **THEN** the exit code is 2, standard output is empty, and standard error names `--json`
  and the report path, says the directory does not exist and that nothing was checked, and
  does not name `missing.mp4`

#### Scenario: An HTML report in a missing directory

- **WHEN** a user runs `seizurecheck --html <missing directory>/report.html missing.mp4` and
  neither the directory nor the file to check exists
- **THEN** the exit code is 2, standard output is empty, and standard error names `--html`
  and the report path, says the directory does not exist and that nothing was checked, and
  does not name `missing.mp4`

#### Scenario: A report under a regular file

- **WHEN** a user runs `seizurecheck --json <regular file>/report.json missing.mp4`, or the
  same with `--html` and `report.html`, where no file can be created in place of the regular
  file
- **THEN** the exit code is 2, standard output is empty, and standard error names the option,
  the report path and the regular file, says that no file can be created in it and that
  nothing was checked

### Requirement: No message names the side file of a report

No message of the command SHALL name a `.seizurecheck-partial` file. A report that cannot be
written, before the file is read or at the end after the analysis, SHALL name the report path
and the reason in words, and not the side file written beside it.

#### Scenario: A report that cannot be written at the end

- **WHEN** a report cannot be moved into place at the end of a run, because a directory stands
  at the HTML report's path
- **THEN** the exit code is 2, and standard error names the report path and no
  `.seizurecheck-partial` file

#### Scenario: A report under a regular file

- **WHEN** a user runs `seizurecheck --json <regular file>/report.json missing.mp4`
- **THEN** standard error names no `.seizurecheck-partial` file
