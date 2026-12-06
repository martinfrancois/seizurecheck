## ADDED Requirements

### Requirement: The command offers the rule sets whose results the report can show

The command SHALL offer each rule set of the analysis whose results the report can show. A rule
set with a relaxed tier or a rule for scene changes is not offered yet, which leaves out the
NHK/JBA guideline. This is recorded in ADR 0088.

#### Scenario: The NHK/JBA guideline is not offered yet

- **WHEN** a user runs `seizurecheck --help`
- **THEN** standard output does not list `nhk-jba-2020`

## MODIFIED Requirements

### Requirement: Help lists the rule sets

`seizurecheck --help` SHALL print the usage to standard output and exit with code 0. The usage SHALL
list every rule set the command offers, each with the identifier `--standard` takes, its name and
its edition, taken from the rule sets themselves, and SHALL name the FFmpeg version built into the
program and its licence. When `--help` comes with any other argument, the command SHALL check no
file and exit with code 2.

#### Scenario: Help is requested

- **WHEN** a user runs `seizurecheck --help`
- **THEN** standard output lists `itu-r-bt1702-3` with "ITU-R BT.1702-3" and each other rule set
  the command offers with its identifier, name and edition
- **AND** the exit code is 0

#### Scenario: Help with a file

- **WHEN** a user runs `seizurecheck --help video.mp4`
- **THEN** the exit code is 2
- **AND** standard output is empty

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
- **THEN** the output holds one verdict for each of the five rule sets the command offers and
  none for the NHK/JBA guideline

### Requirement: An unknown rule set is refused

An identifier of no rule set the command offers SHALL end the run with exit code 2 before any file
is read, with a message that lists the identifiers the command offers.

#### Scenario: An unknown identifier

- **WHEN** a user runs `seizurecheck --standard wcag-2-2 video.mp4`
- **THEN** the exit code is 2
- **AND** standard error lists the identifiers the command offers

#### Scenario: A rule set the command does not offer yet

- **WHEN** a user runs `seizurecheck --standard nhk-jba-2020 video.mp4`
- **THEN** the exit code is 2
- **AND** standard error lists the five identifiers the command offers
