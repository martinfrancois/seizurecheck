## ADDED Requirements

### Requirement: The flash map of a rule set

When the caller asks for it, the result of a rule set SHALL give how many luminance and how many
red transitions it took into account for its flash limits in each square cell of the picture, added
up over the video or the time range, and none when there was no such transition. The side of a cell SHALL be the
longer side of the picture divided by 32, rounded up.

#### Scenario: A flash confined to one corner

- **WHEN** a video of 320 by 180 pixels flashes in its top left corner alone
- **THEN** the cells of that corner hold its transitions
- **AND** every other cell holds 0

#### Scenario: A video without transitions

- **WHEN** a rule set counts no transition in the video
- **THEN** its result has no flash map

### Requirement: What a flash map counts

Changes of a pixel that go on in one direction SHALL be one transition of the flash map, as they are
against the flash limit. Fast flashes that a rule set merges SHALL each be in the map. Transitions
the rule set leaves out of its count SHALL stay out of it. Where a verdict rests on several readings, a cell SHALL hold the largest number of any. The
choice is recorded in
`docs/adr/0591-a-map-adds-up-the-counted-transitions-of-each-part-of-the-picture.md`.

#### Scenario: A change in steps

- **WHEN** a pixel brightens in three steps within one second, each of them a transition
- **THEN** the map counts one transition for it
