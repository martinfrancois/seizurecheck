## ADDED Requirements

### Requirement: The reports give the largest flash area within the limit

Each rule set of the JSON report SHALL list in `largest_flash_areas`, per kind of flash that has one,
the largest flash area within the area limit, with the time of its frame and the area limit. The HTML
report SHALL give each in a sentence with the area, the limit and the time. Refer to ADR 0531
(`docs/adr/0531-a-pass-says-how-large-a-flash-came-within-the-area-limit.md`).

#### Scenario: A pass close to the limit

- **WHEN** a white box over 23.98% of the frame flashes on black more often than the flash limit
  allows and ITU-R BT.1702-3 passes
- **THEN** its entry lists one largest flash area for luminance flashes with the share 23.98% and the
  limit 25%, and the HTML report gives the same with the time

#### Scenario: No flash

- **WHEN** a video never changes
- **THEN** `largest_flash_areas` is empty and the HTML report has no sentence about it

#### Scenario: An area over its limit

- **WHEN** an entry gives a largest flash area over its area limit or beside a failure of its kind
- **THEN** no report is written and the error names the rule set

### Requirement: Several measurements give one largest flash area

Where a file is measured in several ways, the entry SHALL give the larger flash area, at the earlier
time where two are equal, and none for a kind that fails in any of them.

#### Scenario: Fields and frames

- **WHEN** an interlaced file has a flash area of 10% of the frame in its frames and 12% in its fields,
  both within the limit
- **THEN** its entry lists the 12%
