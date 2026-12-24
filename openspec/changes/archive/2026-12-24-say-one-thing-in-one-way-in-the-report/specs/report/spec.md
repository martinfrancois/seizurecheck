# Report

## ADDED Requirements

### Requirement: The report says which frame an end is

In the JSON report `end` SHALL be the last frame of a failure or a warning, which is part of it. A stretch of
a count SHALL give the first frame after it in `until`, or the end of the last frame of the video. Where a stretch
goes on at the end of a time range, `until` SHALL be that end. Both ends of a time range SHALL be part of it. The
schema SHALL say in which cases the frame at `until` can be part of the stretch.

#### Scenario: A failure in one frame

- **WHEN** a video of 30 frames fails at its frame 26 alone
- **THEN** `start` and `end` of the failure are frame 26
- **AND** the count goes from `start` 26 to `until` 27

#### Scenario: A range that ends in a failing frame

- **WHEN** the same video is checked with `--to 26f`
- **THEN** the last count starts at frame 26, and its `until` is the end of the range, which is in frame 26

#### Scenario: Flashing over the duration limit of the relaxed tier

- **WHEN** a failure of the NHK/JBA guideline is for flashing that went on for too long
- **THEN** its limit gives the time of the first transition in `first_transition` and of the last in `last_transition`

### Requirement: Every field is in every report

Every field SHALL be in every JSON report: null, or an empty list, where there is nothing to give. An object that
comes in several forms SHALL have every field of the form that its `type`, `source` or `status` names. The schema
SHALL require each one.

#### Scenario: A file measured in its frames alone

- **WHEN** a progressive file is checked
- **THEN** `presentation` is null and each failure has `found_in` with null

### Requirement: Names that a program can compare

The values of a fixed list SHALL be spelled with underscores, and identifiers of rule sets, interpretations and
entries of `not_covered` with hyphens. From version 1.0.0 on both SHALL keep their meaning in every later
release. The schema SHALL say which texts are identifiers, which are FFmpeg's names and which are for people.

#### Scenario: The field order of an interlaced file

- **WHEN** the fields of a file whose top field comes first are measured
- **THEN** `video.scan` and `presentation.source_field_order` are both `top_field_first`

## MODIFIED Requirements

### Requirement: Versioned JSON document

The JSON report SHALL be one JSON object whose `schema_version` field holds the version of the
report schema as `MAJOR.MINOR`. The repository SHALL hold the JSON Schema of that version, and
every JSON report SHALL be valid against it.

#### Scenario: A report is written

- **WHEN** a report is written as JSON
- **THEN** its `schema_version` is `4.0`
- **AND** the document is valid against the JSON Schema in the repository

#### Scenario: The model changes without the schema

- **WHEN** a field of the report changes and the checked-in schema is not regenerated
- **THEN** the tests fail and name the command that regenerates the schema

#### Scenario: H.264 sequence timing in a transport stream

- **WHEN** a report describes fields measured at the rate in the H.264 video usability
  information
- **THEN** the JSON interval origin is `h264_vui`
- **AND** the HTML report names the H.264 sequence timing

### Requirement: Schema changes are versioned

From the first release on, a change that removes or renames a field, changes its type or meaning,
or narrows the values it may hold SHALL raise the major number of `schema_version` and reset the
minor number, and a change that only adds a field or an enumeration value SHALL raise the minor
number. Before it, `schema_version` stays 1.0, as ADR 0329 records. Readers SHALL be able to
ignore fields and enumeration values they don't know.

#### Scenario: A field is added

- **WHEN** a release adds a field to the report
- **THEN** `schema_version` goes from `1.0` to `1.1`

#### Scenario: A field is renamed

- **WHEN** a release renames a field of the report
- **THEN** `schema_version` goes from `1.1` to `2.0`

### Requirement: Transition count over time

Each rule set's entry SHALL give, per kind of flash, the stretches of time in which the count the
rule set compares with its limit was above zero, with that count. The count is the number of
transitions within the last second that the rule set's flash area reached. The entry SHALL also
give, per kind it counts, the count above which the rule set fails and, for a kind with a relaxed
tier, the count above which the tier applies.

#### Scenario: A stretch of flashing

- **WHEN** the count of luminance transitions is 4 from 1 s to 2 s and zero elsewhere
- **THEN** the entry lists one luminance stretch with `start` 1 s, `until` 2 s and the count 4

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

### Requirement: The window of a rule set

A rule set's entry SHALL give its main window in frame pixels, or none for the whole frame.
It SHALL list extra windows of a stated screen in `other_windows`, which is empty where there are none.
Each window SHALL give its 10 degree field's area in whole pixels as `field_pixels`. The
area limit SHALL express the rule's share of that field as a share of the window's pixels.
HTML SHALL give each window's size and the pixel count of its field.

#### Scenario: WCAG under the default viewing condition

- **WHEN** a 1920 by 1080 video is analysed under WCAG 2.3.1 without a stated screen or a size
  shown at
- **THEN** the entry gives a window of 341 by 256 pixels that holds a field of 87,296 pixels
- **AND** the HTML report says "Window of the area limit: 341 x 256 pixels of the frame, holding
  a 10 degree field of 87,296 pixels that the limit is a share of."

#### Scenario: A window larger than its field

- **WHEN** a 64 by 36 video flashes in every pixel under WCAG 2.3.1 without a stated screen or a
  size shown at, so that the field is 11.37 by 8.53 pixels, 96.996 in all
- **THEN** the entry gives a window of 12 by 9 pixels that holds a field of 96 pixels
- **AND** the failure's area is 100% of the window's 108 pixels against a limit of 24 of them,
  and the summary reads "100% of a 12×9 px window (max 22.222222%)"

#### Scenario: A rule set on the whole frame

- **WHEN** a report holds an ITU-R BT.1702-3 entry
- **THEN** the entry gives no window

#### Scenario: WCAG on a stated screen

- **WHEN** a 1920 by 1080 video is analysed under WCAG 2.3.1 for a screen of 509 by 286 mm seen
  from 711 mm
- **THEN** the entry gives a window of 469 by 352 pixels with `field_pixels` of 164,660
- **AND** `other_windows` holds a window of 369 by 470 pixels with `field_pixels` of 173,343
- **AND** the HTML report names both windows and says a frame fails when it fails in any of them

### Requirement: Each failure names the measurement that found it

In a report of a file measured as frames and as fields, every failure and every warning SHALL
name the measurement that found it, the frames or the fields: the JSON report as `found_in`, the
HTML report in a sentence under the failure. A report of a file measured once SHALL name none,
and `found_in` SHALL be null in its JSON report. A rule set SHALL fail when either measurement
fails.

#### Scenario: A failure in each measurement

- **GIVEN** a rule set whose frames fail on a stationary pattern and whose fields fail on a
  luminance flash
- **WHEN** the report is written
- **THEN** the rule set fails with both failures, the frames' first, each naming its measurement

#### Scenario: A failure without its measurement

- **WHEN** a report with a field measurement holds a failure that names no measurement
- **THEN** the report is refused as inconsistent

#### Scenario: Transition counts of both measurements

- **WHEN** the frames count 4 transitions over a span and the fields 7 over part of it
- **THEN** the report's count over that part is 7 and elsewhere 4

### Requirement: Each failure names the display it was measured on

In an entry that lists another display in `also_measured_with`, every failure and every warning
SHALL name the display it was measured on: the JSON report as `measured_with`, the HTML report in
a sentence under the failure or at the end of the warning. An entry measured on one display SHALL
name none: in its JSON `also_measured_with` SHALL be empty and each `measured_with` null. The JSON
report keeps these fields from ADR 0433 in schema version 2.0.

#### Scenario: A failure on each display

- **GIVEN** a rule set whose result on the stated display and whose result on the BT.1886 display
  each hold a failure
- **WHEN** the two are combined
- **THEN** the rule set fails with both failures, the stated display's first, each naming its
  display

#### Scenario: A failure without its display

- **WHEN** an entry that lists another display holds a failure that names no display, or one
  that names a display the entry does not list
- **THEN** the report is refused as inconsistent

#### Scenario: The fields of a file measured on two displays

- **WHEN** an interlaced file whose frames were measured on two displays has its fields measured
  on one of them
- **THEN** each failure of the fields names that display

#### Scenario: Fields measured on a display the frames were not measured on

- **WHEN** the fields of a rule set were measured on a display its frames do not list
- **THEN** the two results do not combine

#### Scenario: Failures in fields measured on both displays

- **WHEN** a rule set finds a failure on each display in the fields
- **THEN** the combined result names the fields and the correct display on each failure
- **AND** a failure missing its display prevents the results from combining

### Requirement: A red flash failure describes the light at both endpoints

The HTML and JSON reports SHALL give both endpoint luminances in cd/m² for a red
flash failure with an identified pair. Otherwise they SHALL say why no pair is given.
The JSON field `red_transition` SHALL be null for every other failure.

#### Scenario: One unit above black

- **WHEN** one endpoint has a luminance of 1/65536 cd/m²
- **THEN** the JSON report gives 0.0000152587890625 cd/m² and HTML distinguishes it from zero

#### Scenario: No single pair

- **WHEN** only the gradual count fails at the start, sampled transitions disagree,
  the WCAG exemption for two small bursts just ended, an ISO count fell below the upper bound
  through expiry or a requested range may have cut off the start
- **THEN** the reports describe the limitation without giving a guessed luminance
