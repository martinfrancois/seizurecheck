## ADDED Requirements

### Requirement: A red flash that moves is counted over the whole frame

Every rule set SHALL also link the sampled red transitions of the whole frame, by the steps that link the luminance
transitions and within the area, window and transition limits of its red flash rule. A change to a saturated red SHALL be
one direction and a change away from it the other. A row over the limit SHALL be a failure for red flashes with the
clause of that rule. This is an interpretation, recorded in ADR 0601.

#### Scenario: A red patch that flashes and moves

- **WHEN** a patch over 300 of 1,000 columns changes seven times between sRGB (255, 0, 0) and the grey (127, 127, 127), at
  every second frame at 30 frames per second, and moves 30 columns a frame
- **THEN** ITU-R BT.1702-3, Ofcom, ISO 9241-391 and the NHK/JBA guideline fail for a red flash with an area of 30% of the
  frame
- **AND** with six changes they pass

#### Scenario: A quarter of the frame

- **WHEN** the patch goes on for eleven changes and covers 250 of the 1,000 columns
- **THEN** the four rule sets pass, and with 251 columns they fail

#### Scenario: A red object that slides

- **WHEN** the patch moves and stays red
- **THEN** the four rule sets pass

#### Scenario: Red areas lit in turn

- **WHEN** areas over 30% of the frame turn red one after the other and each shares no more than half of its area with the
  last
- **THEN** the four rule sets pass

### Requirement: Red flashes that move are counted apart

The count of red flashes that move SHALL be apart from the count of luminance flashes that move, and apart for each red
test. No relaxed tier SHALL allow it more changes. See ADR 0601.

#### Scenario: A red of BT.709 primaries alone

- **WHEN** content in BT.2020 primaries shows the patch in a red whose share is 0.8 or more in BT.709 primaries alone
- **THEN** the four rule sets fail for a red flash

## MODIFIED Requirements

### Requirement: A flash that both counts find is reported once

A failure of the count over the whole frame SHALL be left out of the result where a failure of the rule set for
flashes of single pixels of the same kind, luminance or red, lasts from its start to its end.

#### Scenario: A patch that stands still

- **WHEN** the patch flashes in one place
- **THEN** the rule set has one failure, for the flash limit

#### Scenario: A patch that stands still and then moves

- **WHEN** a patch over 30% of the frame flashes 3.75 times a second in one place for a second and goes on flashing
  while it moves away
- **THEN** every rule set has a failure for flashes that move that lasts until the patch has left, and draws no warning
  of a possible flash on a moving object

#### Scenario: A red patch that stands still

- **WHEN** a patch flashes between red and an equally bright grey in one place
- **THEN** the rule set has one failure, for red flashes and the flash limit
