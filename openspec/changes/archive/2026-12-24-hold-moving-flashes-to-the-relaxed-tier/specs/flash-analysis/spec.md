## ADDED Requirements

### Requirement: A flash that moves is held against the relaxed tier

Where a rule set has a relaxed tier, a row of more changes than the transition limit SHALL be a failure of the count
over the whole frame only when any of these holds:

- the row has more changes within one second than the tier allows
- a change that leads to it is too strong for the tier on pixels over the area limit
- an unbroken span of such rows lasts too long for the tier
- a red transition within the second lies in a cell of a change that leads to the row

See ADR 0600.

#### Scenario: Batches

- **WHEN** a moving flash is analysed in batches and frame by frame
- **THEN** both give the same failures and warnings

### Requirement: Strength and red are read where the moving flash is

The strength and the red of a change SHALL be read in its pieces of touching cells that lie on the change before or
after it in a row, or in a cell beside it, in place or where the object has moved to. See ADR 0600.

#### Scenario: A light that comes on elsewhere

- **WHEN** a gentle flash moves, and another part of the frame turns white or red once at the same moment as one of its
  changes
- **THEN** that part does not refuse the relaxed tier

#### Scenario: A red lamp on the moving object

- **WHEN** an object over 30% of the frame flashes gently while it moves, and a small lamp beside it moves along and
  turns red at the same moments
- **THEN** the rule set fails for a flash that moves

### Requirement: A moving flash that breaks the tier names the limit that applies

A failure of a flash that moves under a relaxed tier SHALL name the clause of the tier. Its transitions SHALL be those
that break the limit of the tier when it breaks that limit alone, and those that break the transition limit otherwise.

#### Scenario: Two limits broken in one span

- **WHEN** a gentle flash that moves has more than ten changes a second and lasts longer than 2 seconds
- **THEN** the NHK/JBA guideline has one failure, for more than six changes

### Requirement: A moving flash within the tier draws the warning of the tier

Each unbroken span of rows of a flash that moves over the transition limit SHALL draw the warning of the relaxed tier
when no frame of it breaks a limit of the tier. The warning SHALL be left out where one for single pixels covers it, and
joined with one that overlaps it. A span of either count in which a frame breaks a limit SHALL remove every warning
that overlaps it. See ADR 0600.

#### Scenario: A gentle flash that stands still

- **WHEN** a flash that uses the tier stands still, so that both counts find it
- **THEN** the result has one warning, with the area and the bounds of the pixels over the limit

#### Scenario: A flash that stands still and then moves for too long

- **WHEN** a gentle flash stands still for 1.5 seconds and then goes on for 1.4 seconds while it moves
- **THEN** the rule set fails for a flash that moves and the result has no warning

## MODIFIED Requirements

### Requirement: A possible flash on a moving object draws a warning

Under every rule set the analysis SHALL warn of a possible flash on a moving object when the lit
area of the frame has more swings within the counting window than the rule set's transition limit.
The warning SHALL NOT change the verdict. It is left for the flashes that the count over the whole frame does
not find, and for one that broke a limit of a relaxed tier only in the margin of a time range. See ADRs 0463, 0465
and 0600.

#### Scenario: A flashing object crosses the picture

- **WHEN** a patch over 30% of a 480 by 270 frame changes between white and black every two frames at 30 frames per
  second and jumps 156 columns, more than its own width, before each flash
- **THEN** all six rule sets pass, each with a warning of a possible flash on a moving object

#### Scenario: A flashing object that moves slower

- **WHEN** the same patch moves 15 columns a frame instead
- **THEN** all six rule sets fail, and none warns of a possible flash on a moving object

#### Scenario: The object never disappears

- **WHEN** the patch that jumps changes between white and a mid grey on black
- **THEN** all six rule sets pass, each with the warning

#### Scenario: A steady object

- **WHEN** the patch moves 15 columns a frame and stays white
- **THEN** no rule set warns of a possible flash on a moving object

#### Scenario: Three flashes a second

- **WHEN** the patch changes every five frames
- **THEN** no rule set warns of a possible flash on a moving object

#### Scenario: Movement without a flash

- **WHEN** a random texture or stripes of 30, 120 or 240 pixels move across the frame
- **THEN** no rule set warns of a possible flash on a moving object

### Requirement: A pass through a relaxed tier draws a warning

A result SHALL list warnings in start order. A warning never changes the verdict. Each unbroken
span above the luminance area limit SHALL draw one warning if the relaxed tier applies and all
its limits hold throughout, and none if any frame breaks a limit or a red transition refuses
the tier. A rule set with a tier SHALL list `relaxed-tier-above-three-flashes` exactly when
that area limit was exceeded or a flash that moves needed the tier. See ADR 0087 and ADR 0407.

#### Scenario: Flashing that breaks the tier

- **WHEN** the same pixels change between black and white
- **THEN** the rule set fails for the strength and the result has no warning

#### Scenario: Three flashes

- **WHEN** a video never has more than three flashes within one second
- **THEN** the result has no warning and does not list `relaxed-tier-above-three-flashes`

### Requirement: A flash that moves is counted over the whole frame

Besides the count of each pixel, every rule set SHALL count the changes of the whole frame. A change SHALL go on from
an earlier one in the other direction within one second when more than half of the pixels of each lie in the cells of the other. A
row of more such changes within one second than the transition limit SHALL be a failure with the smallest area of the
row. This is an interpretation, recorded in ADR 0465.

#### Scenario: A flashing patch that moves

- **WHEN** a white patch over 300 of 1,000 columns flashes against black, changes at every second frame at 30 frames per
  second and moves 30 columns a frame, for 23 frames
- **THEN** ITU-R BT.1702-3, Ofcom, ISO 9241-391 and the NHK/JBA guideline fail with an area of 30% of the frame

#### Scenario: The same frames from a sheet under steady light

- **WHEN** a sheet with white and black bands slides past so that it gives the frames of that patch
- **THEN** it gets the same result

#### Scenario: A quarter of the frame

- **WHEN** the patch covers 250 of the 1,000 columns
- **THEN** the four rule sets pass, and with 251 columns they fail

#### Scenario: Seven changes in one second

- **WHEN** the last of seven changes of a patch that moves comes less than a second after the first
- **THEN** ITU-R BT.1702-3, Ofcom and ISO 9241-391 fail, and when it comes a second after the first they pass

#### Scenario: Lights in turn

- **WHEN** lights over 30% of the frame come on one after the other and each shares less than half of its area with the
  last
- **THEN** the count over the whole frame finds nothing

#### Scenario: An object under steady light

- **WHEN** the patch moves and stays white
- **THEN** the four rule sets pass

### Requirement: A flash that both counts find is reported once

A failure of the count over the whole frame SHALL be left out of the result where a failure of the rule set for
luminance flashes of single pixels lasts from its start to its end.

#### Scenario: A patch that stands still

- **WHEN** the patch flashes in one place
- **THEN** the rule set has one failure, for the flash limit

#### Scenario: A patch that stands still and then moves

- **WHEN** a patch over 30% of the frame flashes 3.75 times a second in one place for a second and goes on flashing
  while it moves away
- **THEN** every rule set has a failure for flashes that move that lasts until the patch has left, and draws no warning
  of a possible flash on a moving object

### Requirement: No largest flash area beside a failure or without a flash

The result SHALL give no largest flash area for a kind with a flash failure, for a kind whose largest
area is over the area limit, for any luminance flash where one used the relaxed tier in a reported
frame, also where that use broke a limit, and for a kind without a pixel over the flash limit. A scene
change failure SHALL leave the largest luminance flash area in place. Red flashes that only a reading
of gradual changes finds SHALL NOT enter.

#### Scenario: Three flashes

- **WHEN** the whole frame changes six times within a second and never again
- **THEN** the result gives no largest flash area

#### Scenario: A failure of the same kind

- **WHEN** 24% of the frame flash with seven changes and 30% of the frame do so two seconds later
- **THEN** the rule set fails and gives no largest luminance flash area

#### Scenario: Too many scene changes beside a small flash

- **WHEN** 24% of the frame flash with seven changes, and later the scene changes too often for the
  NHK/JBA guideline
- **THEN** the guideline fails for its scene changes and gives a largest luminance flash area of 24%
  of the frame

#### Scenario: A gentle flash that moves slowly

- **WHEN** a gentle flash on 30% of the frame moves and changes seven times within a second, and 23.6%
  of the frame see all of its changes
- **THEN** the NHK/JBA guideline passes with the warning of the relaxed tier for 30% of the frame, and
  gives no largest luminance flash area

#### Scenario: A time range after a moving flash broke the tier

- **WHEN** a gentle flash that moves changes too often for the relaxed tier before a time range, and in
  the first frame of the range seven of its changes are within the last second
- **THEN** the range passes with the warning of a possible flash on a moving object, and gives neither
  the warning of the relaxed tier nor a largest luminance flash area
