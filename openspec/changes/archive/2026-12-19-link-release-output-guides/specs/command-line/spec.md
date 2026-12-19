## ADDED Requirements

### Requirement: Help links the guide to reading the output

Near the end of the help, seizurecheck MUST print the URL of `docs/reading-the-output.md` on
its own line. The link MUST use the same Git reference as the summary.

#### Scenario: Help from a release archive

- **WHEN** a user runs `seizurecheck --help` from the archive of version 1.2.3
- **THEN** the help includes `https://github.com/martinfrancois/seizurecheck/blob/v1.2.3/docs/reading-the-output.md` on its own line

#### Scenario: Help from a development build

- **WHEN** a user runs `seizurecheck --help` from a local build without a release tag
- **THEN** the help includes `https://github.com/martinfrancois/seizurecheck/blob/main/docs/reading-the-output.md` on its own line
