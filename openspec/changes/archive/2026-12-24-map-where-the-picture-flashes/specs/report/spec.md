## ADDED Requirements

### Requirement: The flash map in the HTML report

For each rule set that counted transitions the HTML report SHALL show a flash map: one still image
with a white square in each cell that has transitions, larger for more transitions per pixel, over
a darkened frame of the video when the caller gives one, and a legend with the numbers of each size.
The squares SHALL keep a contrast of at least 7 to 1 on every frame.

#### Scenario: A failing rule set

- **WHEN** the report has a rule set that counted transitions
- **THEN** its section has a flash map with a legend in transitions per pixel

#### Scenario: A rule set without transitions

- **WHEN** a rule set counted no transition
- **THEN** its section has no flash map

### Requirement: The caption of a flash map

The caption of a flash map SHALL say when the frame below it is shown, how many cells have
transitions, that the map shows where flashing happened and not where the video fails, and which
flashing is not in it.

#### Scenario: The caption of a map

- **WHEN** 113 of 576 cells have transitions
- **THEN** the caption says "113 of 576 parts have some."
- **AND** it says that the map shows where flashing happened, not where the video fails
- **AND** it says that a cut to a brighter or darker scene adds transitions too
- **AND** it says that the separate counts of scene changes, moving flashes and red areas are not in it

### Requirement: The flash map in the JSON report

The JSON report SHALL give the flash map of a rule set in `flash_map`: the side of a cell in pixels,
the columns, the rows, and the luminance and the red transitions of each cell, row by row. The field
SHALL be null for a rule set that counted no transition. A map whose grid does not fit the
picture SHALL be refused.

#### Scenario: A map of luminance flashes alone

- **WHEN** a rule set counted luminance transitions and no red ones
- **THEN** `luminance_transitions` has one number for each cell
- **AND** `red_transitions` is null

#### Scenario: A grid of another picture

- **WHEN** the cells of a map cover more or less than the picture
- **THEN** no report is written and the error names the rule set

### Requirement: Maps of several measurements

Where a file was measured on several displays, or in its frames and its fields, each cell of the
report's flash map SHALL hold the largest number of any measurement.

#### Scenario: Frames and fields

- **WHEN** a cell has 5 transitions in the frames and 3 in the fields
- **THEN** the report gives 5 for it
