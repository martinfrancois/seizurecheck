## MODIFIED Requirements

### Requirement: Versioned JSON document

The JSON report SHALL be one JSON object whose `schema_version` field holds the version of the
report schema as `MAJOR.MINOR`. The repository SHALL hold the JSON Schema of that version, and
every JSON report SHALL be valid against it.

#### Scenario: A report is written

- **WHEN** a report is written as JSON
- **THEN** its `schema_version` is `2.0`
- **AND** the document is valid against the JSON Schema in the repository

#### Scenario: The model changes without the schema

- **WHEN** a field of the report changes and the checked-in schema is not regenerated
- **THEN** the tests fail and name the command that regenerates the schema

### Requirement: A pattern failure says what the pattern check found

A pattern failure SHALL also give when the pattern came on screen, its shortest and longest
stripe period, and its pixels with even stripes. Each stripe period SHALL be given in pixels, in
cycles per degree where the fine end of the band is taken, and in
`cycles_per_degree_at_coarse_end` where the coarse end is taken, which SHALL be null for a screen
stated by its width and height.

#### Scenario: What the pattern check found

- **WHEN** a stationary pattern of upright stripes with a period of 10 pixels fails
- **THEN** the failure gives the stripe period of 10 pixels as its shortest and its longest, the
  pixels with even stripes, and when the pattern came on screen

#### Scenario: Two figures under the default viewing condition

- **WHEN** a report under the default viewing condition holds a pattern failure whose periods
  of 9.9375 and 20 pixels are 6.070 and 3.016 cycles per degree from the nearest distance and
  17.071 and 8.482 from the farthest
- **THEN** the JSON report gives the four figures, the farthest as
  `cycles_per_degree_at_coarse_end`
- **AND** the HTML report says "3.02 to 6.07 cycles per degree from the nearest viewing
  distance, 8.48 to 17.07 from the farthest"

#### Scenario: Two figures on a screen stated by its diagonal

- **WHEN** a 640 by 360 video with stripes of 10 pixels a pair is checked with
  `--screen 24in --distance 70cm`
- **THEN** the JSON report gives 1.472 cycles per degree and 2.616 as
  `cycles_per_degree_at_coarse_end`
- **AND** the HTML report says "1.47 cycles per degree on the picture of the video's shape,
  2.62 on a 16:9 screen turned the other way"

#### Scenario: One figure under a stated viewing condition

- **WHEN** a pattern fails for a screen stated by its width and height
- **THEN** `cycles_per_degree_at_coarse_end` is null and the HTML report gives one figure in
  cycles per degree

#### Scenario: Periods that do not fit the viewing condition

- **WHEN** a stripe period of a pattern failure lacks the figure at the coarse end under the
  default viewing condition, at a size shown at or for a screen stated by its diagonal, or gives
  one for a screen stated by its width and height
- **THEN** the report is refused
