## MODIFIED Requirements

### Requirement: Each rule set gets its own verdict and the report gives none across them

The report SHALL give one entry per analysed rule set, in the order the command passes them, which
is the order of `RULE_SETS`: WCAG 2.3.1,
Trace 2024 proposal, ISO 9241-391, ITU-R BT.1702-3, Ofcom, NHK/JBA. Each SHALL have its identifier, its
short name, its name, its edition, whether it is a standard or a proposal, and its verdict `pass`
or `fail`. Each rule set SHALL appear at most once. The report SHALL NOT hold a verdict across rule
sets.

#### Scenario: Two rule sets disagree

- **WHEN** a video fails WCAG 2.2 Success Criterion 2.3.1 and passes ITU-R BT.1702-3
- **THEN** the report has one entry with verdict `fail` and one with verdict `pass`
- **AND** the report has no field that combines the two

#### Scenario: Every rule set

- **WHEN** a video is checked under every rule set
- **THEN** the entries' identifiers are `wcag-2-3-1`, `trace-2024`, `iso-9241-391`,
  `itu-r-bt1702-3`, `ofcom-annex-1` and `nhk-jba-2020`, in this order, with the short names "WCAG
  2.3.1", "Trace 2024 proposal", "ISO 9241-391", "ITU-R BT.1702-3", "Ofcom" and "NHK/JBA"
- **AND** the Ofcom entry's edition is "issue of 18 July 2017", and the HTML report shows it next
  to the name

#### Scenario: A rule set is given twice

- **WHEN** the same rule set is given twice
- **THEN** no report is written and the error names the rule set

### Requirement: The first screen says what failed and why

The HTML report SHALL open with a summary that gives, before any detail, the number of rule sets
that pass and fail and, for each rule set in the order analysed, by its short name, its verdict and, for a fail, its
first failure in numbers: what failed, the measurement against the limit, the share of the area
and the time span.

#### Scenario: Two rule sets fail and one passes

- **WHEN** a video fails ITU-R BT.1702-3 with 8 luminance transitions in one second over 25.2%
  of the frame, fails WCAG 2.2 Success Criterion 2.3.1, and passes the NHK/JBA guideline
- **THEN** the summary comes before the first rule set's details and says "2 fail, 1 passes"
- **AND** the ITU-R line says the video fails with 8 transitions in one second against a limit of
  more than 6, over 25.2% of the frame

### Requirement: The report names what seizurecheck does not check

The report SHALL list what seizurecheck does not check yet in the video, and the HTML report SHALL say
so next to the verdicts. Every report SHALL name flashes on an object that moves across the picture. A stored-picture report of a video
with a frame that holds two interlaced fields, or whose stream says it does, SHALL also name flashes
between the two fields of an interlaced frame. Refer to ADR 0159
(`docs/adr/0159-the-report-names-moving-flashes-and-interlaced-fields-as-not-checked.md`).

#### Scenario: Patterns not checked

- **WHEN** a report is given regular patterns as not checked
- **THEN** it lists them as not covered by any verdict, and the HTML report says that a pass says
  nothing about them

#### Scenario: A progressive video

- **WHEN** the command writes a report of a video whose frames are all progressive
- **THEN** its list of what seizurecheck does not check yet is `flashes on an object that moves across the picture`

#### Scenario: An interlaced video

- **WHEN** the command writes a stored-picture report of a video whose first frame holds two fields
- **THEN** its list is `flashes on an object that moves across the picture` and `flashes between the two fields of an
  interlaced frame`

#### Scenario: A progressive video with interlaced frames later

- **WHEN** stored-picture measurement is selected and the first frame of a video is progressive and the decoder counts later frames of
  another field order
- **THEN** its list also names flashes between the two fields of an interlaced frame

#### Scenario: A stream that says it is interlaced

- **WHEN** stored-picture measurement is selected and every frame of a video is flagged progressive and the stream's parameters say it is
  interlaced
- **THEN** its list also names flashes between the two fields of an interlaced frame

#### Scenario: An explicit supported field presentation

- **WHEN** the command successfully measures spatial-bob-repeat
- **THEN** it does not list field flashes as unchecked within that declared model
- **AND** the report names the reconstruction assumption and its unknown-player limitation

### Requirement: The HTML report says what a flash is

The HTML report SHALL say, before the details of the rule sets, that two transitions, one up and
one down in luminance or into and out of saturated red, make one flash, and how many
interpretations the verdicts rest on, each counted once. The summary leaves both to the reports.

#### Scenario: The sentence on flashes

- **WHEN** an HTML report is written
- **THEN** it says "Two transitions, one up and one down in luminance or into and out of
  saturated red, make one flash."

#### Scenario: The count of interpretations

- **WHEN** an HTML report is written for rule sets whose verdicts rest on 51 interpretations
- **THEN** it says "The verdicts rest on 51 interpretations, each listed under its rule set."
