## MODIFIED Requirements

### Requirement: Versioned JSON document

The JSON report SHALL be one JSON object whose `schema_version` field holds the version of the
report schema as `MAJOR.MINOR`. The repository SHALL hold the JSON Schema of that version, and
every JSON report SHALL be valid against it.

#### Scenario: A report is written

- **WHEN** a report is written as JSON
- **THEN** its `schema_version` is `1.2`
- **AND** the document is valid against the JSON Schema in the repository

#### Scenario: The model changes without the schema

- **WHEN** a field of the report changes and the checked-in schema is not regenerated
- **THEN** the tests fail and name the command that regenerates the schema

### Requirement: The photometric model of a verdict

Each rule set's entry SHALL name the photometric model its verdict measured the video with: the
curve from code values to light and the white or peak of that curve in cd/m2, and for the curve
`png_gamma` the value of the `gAMA` chunk in `stated_gamma`. For a file measured on several
displays it is the display the file states, and the entry SHALL list the others. The HTML report
SHALL show them with the verdict.

#### Scenario: SDR video under ITU-R BT.1702-3

- **WHEN** an SDR video is analysed under ITU-R BT.1702-3
- **THEN** the entry names the BT.1886 curve with white at 200 cd/m2

#### Scenario: A stated display gamma of 2.2

- **WHEN** a file that states a display gamma of 2.2 is analysed
- **THEN** the entries of ITU-R, WCAG, the Trace proposal and NHK/JBA name the curve `gamma22`
  with white at 200 cd/m2, which the HTML report shows as a display with a gamma of 2.2
- **AND** they list the BT.1886 curve in `also_measured_with`
- **AND** the entries of Ofcom and ISO 9241-391 name Ofcom's voltage table with white at
  200 cd/m2 and list no other display

#### Scenario: A stated display gamma of 2.8

- **WHEN** a file that states a display gamma of 2.8 is analysed
- **THEN** the entries of ITU-R, WCAG, the Trace proposal and NHK/JBA name the curve `gamma28`
  with white at 200 cd/m2 and list the BT.1886 curve in `also_measured_with`

#### Scenario: A PNG that states a gamma

- **WHEN** an animated PNG that states 55,556 in its `gAMA` chunk is analysed
- **THEN** every entry names the curve `png_gamma` with white at 200 cd/m2 and `stated_gamma`
  55,556, which the HTML report shows as a display with a power of 1.8, for the gamma 0.55556
  the PNG states
- **AND** it lists the sRGB curve in `also_measured_with`

#### Scenario: PQ content

- **WHEN** PQ content is analysed under any rule set
- **THEN** the entry names the PQ curve with its peak at 10,000 cd/m2
