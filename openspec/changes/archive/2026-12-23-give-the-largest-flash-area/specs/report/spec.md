## ADDED Requirements

### Requirement: The reports give the largest flash area within the limit

Each rule set of the JSON report SHALL list in `largest_flash_areas`, per kind of flash that has
one, the largest flash area within the area limit, with the time of its frame and the area limit.
For a rule set that does not measure it the value SHALL be null. The HTML report SHALL give each in
a sentence with the area, the limit and the time. Refer to ADR 0531
(`docs/adr/0531-a-pass-says-how-large-a-flash-came-within-the-area-limit.md`).

#### Scenario: A pass close to the limit

- **WHEN** a white box over 23.98% of the frame flashes on black more often than the flash limit
  allows and ITU-R BT.1702-3 passes
- **THEN** its entry lists one largest flash area for luminance flashes with the share 23.98% and the
  limit 25%, and the HTML report gives the same with the time

#### Scenario: No flash

- **WHEN** a video never changes
- **THEN** ITU-R BT.1702-3 has an empty `largest_flash_areas`, WCAG 2.3.1 and the Trace Center 2024
  proposal have null, and the HTML report has no sentence about it

#### Scenario: An area over its limit

- **WHEN** an entry gives a largest flash area over its area limit or beside a failure of its kind
- **THEN** no report is written and the error names the rule set

### Requirement: The schema says what the largest flash areas leave out

The JSON Schema SHALL say that `largest_flash_areas` is null where the rule set does not measure the
area. It SHALL say that the list leaves out a kind that fails and luminance flashes under the
relaxed tier, and name the list that gives their area. It SHALL say too that the list leaves out
luminance flashes over the area limit that broke a limit of the relaxed tier only outside the time
range, and red flashes that build up over several frames.

#### Scenario: A pass with an empty list

- **WHEN** a program reads an empty list of a rule set that passes without a warning, for a file
  checked without a time range
- **THEN** the schema tells it that no pixel had more transitions than the flash limit allows, and
  that red flashes that build up over several frames are not included

### Requirement: Several measurements give one largest flash area

Where a file is measured in several ways, the entry SHALL give the larger flash area, at the earlier
time where two are equal, and none for a kind that fails in any of them.

#### Scenario: Fields and frames

- **WHEN** an interlaced file has a flash area of 10% of the frame in its frames and 12% in its fields,
  both within the limit
- **THEN** its entry lists the 12%
