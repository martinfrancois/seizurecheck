# Spec Delta

## MODIFIED Requirements

### Requirement: Versioned JSON document

The JSON report SHALL be one JSON object whose `schema_version` field holds the version of the
report schema as `MAJOR.MINOR`. The repository SHALL hold the JSON Schema of that version, and
every JSON report SHALL be valid against it.

#### Scenario: A report is written

- **WHEN** a report is written as JSON
- **THEN** its `schema_version` is `2.1`
- **AND** the document is valid against the JSON Schema in the repository

#### Scenario: The model changes without the schema

- **WHEN** a field of the report changes and the checked-in schema is not regenerated
- **THEN** the tests fail and name the command that regenerates the schema

### Requirement: Each failure carries its evidence

Each failure SHALL give what failed (luminance flash, red flash, scene change, stationary pattern
or changing pattern), the clause it broke and whether that clause is a recommendation, its start
and end time, every measured value next to its limit and the comparison that fails, and the flash
area or pattern area in pixels and as a share of the region it was measured in, with the window
position when the region is a window. A time SHALL be given in seconds and as an exact fraction
of seconds.

#### Scenario: A luminance flash fails ITU-R BT.1702-3

- **WHEN** a video has 8 luminance transitions within one second over 25.19% of the frame
  from 67/30 s (about 2.23 s) to 3.5 s
- **THEN** the failure names the clause, the flash limit, 8 transitions against a limit of more
  than 6, and the flash area in pixels and as the share 0.2519 of the frame, against a limit of
  more than 0.25

#### Scenario: A failure inside a WCAG window

- **WHEN** a failure is measured inside a 341 x 256 window at column 800 and row 400
- **THEN** the failure gives the window's position and size and the share of the window

### Requirement: Warnings are apart from the verdict

Each rule set's entry SHALL list its warnings apart from its failures, such as extended flashing,
the use of the NHK/JBA relaxed tier and the pattern warnings, each with its clause, time span and
the area it is about against the limit that area is over. An uncounted pattern SHALL also give
its pixels whose stripes do not continue to the next line and those whose stripes cross like a
checkerboard. A warning SHALL NOT change the verdict, as ADR 0035 decides.

#### Scenario: Extended flashing in a passing video

- **WHEN** a video passes ITU-R BT.1702-3 and flashes near the limit for 6 s
- **THEN** the entry has verdict `pass` and one warning of kind extended flashing with its time
  span

#### Scenario: A pass through the relaxed tier

- **WHEN** 100% of the frame flashes 4 times per second under the NHK/JBA guideline and stays
  within every limit of the relaxed tier
- **THEN** the entry has verdict `pass` and one warning of kind relaxed tier, clause
  "rule 1 (3)", with 100% of the frame against the limit of more than 25%

### Requirement: Transition count over time

Each rule set's entry SHALL give, per kind of flash, the stretches of time in which the count the
rule set compares with its limit was above zero, with that count. The count is the number of
transitions within the last second that the rule set's flash area reached. The entry SHALL also
give, per kind it counts, the count above which the rule set fails and, for a kind with a relaxed
tier, the count above which the tier applies.

#### Scenario: A stretch of flashing

- **WHEN** the count of luminance transitions is 4 from 1 s to 2 s and zero elsewhere
- **THEN** the entry lists one luminance stretch from 1 s to 2 s with the count 4

#### Scenario: The limit of a passing rule set

- **WHEN** ITU-R BT.1702-3 passes and counts luminance and red flashes
- **THEN** its entry gives the count limit 6 for luminance flashes and 6 for red flashes, each
  with the effect `fails`

#### Scenario: The relaxed tier of the NHK/JBA guideline

- **WHEN** an entry of the NHK/JBA guideline is written
- **THEN** it gives for luminance flashes the limit 6 with the effect `relaxed_tier` and the
  limit 10 with the effect `fails`, for red flashes 6 with `fails`, and for scene changes 3 with
  `fails`

#### Scenario: One count for two limits

- **WHEN** an entry of the NHK/JBA guideline is drawn as a chart
- **THEN** the chart has one line at 6, labelled as the start of the relaxed tier for luminance
  flashes and the limit for red flashes

## ADDED Requirements

### Requirement: Failures of one kind that overlap make one count line

Where the stretches of the transition count are the failures, and two failures of one kind
overlap in time, the command SHALL split them at every start and end and give each part the
highest count of the failures that cover it.

#### Scenario: Too strong and too fast at once

- **WHEN** a failure of the relaxed tier's strength with at least 7 transitions runs from 1 s to
  3 s and one of its flashes with at least 11 runs from 2 s to 2.5 s
- **THEN** the luminance stretches are 1 s to 2 s with 7, 2 s to 2.5 s with 11, and 2.5 s to 3 s
  with 7

### Requirement: The limit and the warnings in words

The HTML report SHALL say, for a failure whose limit is not the flash limit or the area limit of
a pattern, which limit it broke, in words such as "Limit: the strength of the relaxed tier, a run
of more than 40 cd/m2". It SHALL say of a failure whose clause is a recommendation that the
clause is one. It SHALL show each warning with its kind, time span, area and clause, and draw the
limit above which a relaxed tier applies as its own line in the chart.

#### Scenario: A failure of the tier's duration

- **WHEN** a failure breaks the duration of the relaxed tier from a transition at 0:00.50 to one
  at 0:02.75
- **THEN** the report says "Limit: the duration of the relaxed tier, flashing from 0:00.50 to
  0:02.75" and "lasted 2.25 s (the limit is 2 s; more than 2 s fails)"

#### Scenario: A recommendation

- **WHEN** a stationary pattern fails ISO 9241-391 5.3.1
- **THEN** the report says that the clause is a recommendation

### Requirement: A pattern failure says what the pattern check found

A pattern failure SHALL also give when the pattern came on screen, its shortest and longest
stripe period, and its pixels with even stripes.

#### Scenario: What the pattern check found

- **WHEN** a stationary pattern of upright stripes with a period of 10 pixels fails
- **THEN** the failure gives the stripe period of 10 pixels as its shortest and its longest, the
  pixels with even stripes, and when the pattern came on screen

### Requirement: The limit a failure broke

Each failure SHALL name the limit it broke: the flash limit, the flashes, strength or duration of
a relaxed tier, the limit on scene changes, or the area limit of a pattern rule. A failure of a
tier's strength SHALL give the strength limit, and one of its duration the times of the two
transitions the duration runs between.

#### Scenario: The duration of the relaxed tier

- **WHEN** flashing under the relaxed tier of the NHK/JBA guideline runs from a transition at
  0.5 s to one at 2.75 s
- **THEN** the failure names the tier's duration limit with those two times and a measured 2.25 s
  against a limit of more than 2 s

### Requirement: Clashing counts are refused

The report SHALL refuse to be written when an entry gives two count limits with the same kind and
effect, or two stretches of one kind that overlap.

#### Scenario: Two limits for one kind

- **WHEN** an entry gives two count limits for luminance flashes, both with the effect `fails`
- **THEN** no report is written and the error names the rule set

#### Scenario: Overlapping stretches

- **WHEN** an entry gives a luminance stretch from 1 s to 2.5 s and another from 2 s to 4 s
- **THEN** no report is written and the error names the rule set
