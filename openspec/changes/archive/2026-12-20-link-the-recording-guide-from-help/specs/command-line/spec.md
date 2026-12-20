## ADDED Requirements

### Requirement: Help links the guide to recording what a web page draws

Near the end of the help, below the link to the guide to reading the output, seizurecheck MUST
print the line `Recording what a web page draws` and below it the URL of
`docs/recording-web-content.md` on its own line. The link MUST use the same Git reference as the
summary.

#### Scenario: Help from a release archive

- **WHEN** a user runs `seizurecheck --help` from the archive of version 1.2.3
- **THEN** the help includes `https://github.com/martinfrancois/seizurecheck/blob/v1.2.3/docs/recording-web-content.md` on its own line, below the line `Recording what a web page draws`

#### Scenario: Help from a development build

- **WHEN** a user runs `seizurecheck --help` from a local build without a release tag
- **THEN** the help includes `https://github.com/martinfrancois/seizurecheck/blob/main/docs/recording-web-content.md` on its own line, below the line `Recording what a web page draws`
