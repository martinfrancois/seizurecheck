## ADDED Requirements

### Requirement: A failure gives its highest count

The transition count of a flash failure SHALL be the largest count of its kind at any of its frames:
the most runs within the counting window that more pixels than the area limit allows have, in the
region the area limit is a share of. No verdict SHALL depend on a count above the limit. Refer to ADR
0532 (`docs/adr/0532-a-failure-reports-its-highest-count.md`).

#### Scenario: Four, eight and twelve flashes a second

- **WHEN** the whole frame flashes between black and white 4, 8 or 12 times a second for two seconds
  at 25, 50 or 60 frames per second
- **THEN** the luminance failure of every rule set gives 8, 16 or 24 transitions, and none can be
  higher

#### Scenario: A faster flash on a smaller area

- **WHEN** 20% of the frame flash 10 times a second and 50% flash 5 times a second
- **THEN** the rule sets with an area limit of a quarter of the frame give 10 transitions

#### Scenario: Flashing that speeds up

- **WHEN** the whole frame flashes 4 times a second and goes over into 9 times a second
- **THEN** the one failure gives 18 transitions

### Requirement: A failure says whether its real count can be higher

A flash failure SHALL say that its real count can be higher where a synchronized reading of red
flashes counted as far as it goes, and above 255 runs. For any other flash failure the count SHALL be
the same whether the rule set runs alone or with others and whether frames come in batches. For scene
changes and for flashes that move, the count SHALL be one more than the limit, and SHALL be given as
one that can be higher.

#### Scenario: Five scene changes a second

- **WHEN** the whole picture changes at five cuts within a second
- **THEN** the NHK/JBA guideline gives 4 scene changes and says that the real count can be higher

## MODIFIED Requirements

### Requirement: A failure is an unbroken span of frames

A failure SHALL cover one unbroken span of frames at which the rule set's limits are broken. It
SHALL hold the kind of flash, the clause, the position and timestamp of its first and last frame,
its transition count, the largest flash area of the span in pixels, the pixel count of the region
the area limit is a share of, and the smallest rectangle around that area. A failure SHALL be dated
by its frames also when the rule set decides them later. This is recorded in ADR 0066.

#### Scenario: One stretch of flashing

- **WHEN** 8 of the 30 pixels of a 6 by 5 frame, the top row and the first two pixels of the
  second row, change between black and white at each of the frames 2 to 8 of a video at 30 frames
  per second
- **THEN** each rule set that measures the whole frame has one failure from frame 8 to frame 31
- **AND** it reports 7 transitions, an area of 8 of 30 pixels, the bounds of columns 0 to 5
  and rows 0 to 1, and no window

#### Scenario: Flashing that stops and starts again

- **WHEN** the same flashing happens again 100 frames later
- **THEN** a rule set has two failures, from frame 8 to 31 and from frame 108 to 131

#### Scenario: A seventh transition in the last frame

- **WHEN** a video ends with the frame of its seventh transition
- **THEN** every rule set fails with a failure at that frame
