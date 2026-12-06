# Spec Delta

## ADDED Requirements

### Requirement: A failure for luminance flashes counts its balanced transitions

For each failure for luminance flashes the analysis SHALL add up over its frames the admitted
transitions of the pixels with more runs within one second than the flash limit allows, on the
whole frame, and those of them that are balanced. Under a relaxed tier these SHALL be the pixels
over the flash limit. This is a measurement of seizurecheck's own, recorded in ADR 0158
(`docs/adr/0158-a-luminance-flash-failure-says-how-many-of-its-transitions-balance.md`).

#### Scenario: A flash of the whole frame

- **WHEN** a frame of 240 by 135 black pixels changes to white and back at every frame for 20
  frames at 30 frames per second
- **THEN** the failure under ITU-R BT.1702-3 runs from frame 7 to frame 19 and has 421,200
  transitions, none of them balanced

#### Scenario: Lights in two groups that are lit in turn

- **WHEN** squares of 4 pixels in two groups on a frame of 240 by 135 are lit in turn, with a
  change every two frames for 40 frames
- **THEN** the failure runs from frame 14 to frame 39 and has 210,600 transitions, all balanced

#### Scenario: A time range

- **WHEN** lights that are lit in turn fail from frame 14 to frame 59 of a video with 372,600
  transitions, and the analysis is limited to the time from 1 s to 1.5 s
- **THEN** the failure of the time range runs from frame 30 to frame 45 and has the 129,600
  transitions of those frames

### Requirement: Balanced transitions lie in boxes that balance

The analysis SHALL cut the frame into boxes on a fixed grid from its top left corner, 128 pixels
a side at 1920 by 1080 and scaled with the frame like a window (ADR 0049). The transitions of a
box at a frame SHALL be balanced when the rising and the falling ones differ by a quarter of their
number or less. The counts of a box SHALL be the same on any number of threads.

#### Scenario: A box at the balance limit

- **WHEN** 160 pixels of each box of 256 turn one way and the other 96 the other way at each
  change
- **THEN** all transitions of the failure are balanced

#### Scenario: A box past the balance limit

- **WHEN** 161 pixels of each box of 256 turn one way and the other 95 the other way at each
  change
- **THEN** no transition of the failure is balanced

#### Scenario: A box that lies in two bands of rows

- **WHEN** on a frame of 480 by 270 the upper half of each box of 32 pixels is lit when the lower
  half is dark, and the frames are analysed on 1, 2, 3 and 16 threads
- **THEN** each analysis finds all 1,490,944 transitions of the failure balanced

### Requirement: Some failures have no balanced transitions

Under every rule set, a failure whose flash area has fewer transitions over its frames than one
box has pixels, a failure for red flashes and a failure for scene changes SHALL have no balanced
transitions.

#### Scenario: As many transitions as one box has pixels

- **WHEN** under the Trace Center 2024 proposal on a frame of 1920 by 1080 a failure's flash area
  has 16,384 transitions over its frames, the pixels of one box of 128 by 128
- **THEN** the failure has 16,384 transitions, none of them balanced

#### Scenario: One transition fewer

- **WHEN** such a failure's flash area has 16,383 transitions
- **THEN** the failure has no balanced transitions and names no interpretation

#### Scenario: A red flash and a scene change

- **WHEN** a video fails for red flashes alone, or for scene changes alone
- **THEN** the failure has no balanced transitions

### Requirement: A failure names that motion counts as flashing from one eighth on

A failure SHALL name the interpretation `motion-counts-as-flashing` when at least an eighth of its
transitions are balanced, and its rule set's result SHALL list the interpretation exactly when
one of its failures names it. The interpretation SHALL point at ADR 0140
(`docs/adr/0140-motion-stays-in-the-flash-count.md`). One eighth is the point from which a report
says so and no line between motion and flashing, as ADR 0158 records.

#### Scenario: Exactly one eighth

- **WHEN** a failure has 212,992 transitions of which 26,624 are balanced
- **THEN** the failure names the interpretation and its rule set lists it

#### Scenario: Just under one eighth

- **WHEN** a failure has 213,005 transitions of which 26,624 are balanced
- **THEN** the failure names no interpretation and its rule set does not list it

### Requirement: The words of the interpretation claim no cause

The words of `motion-counts-as-flashing` SHALL say that motion, lights that are lit in turn and
noise all make balanced transitions, that seizurecheck counts all of them as flashing, and that the
still frames show which it is. They SHALL NOT say that a failure is motion.

#### Scenario: The words

- **WHEN** a failure names `motion-counts-as-flashing`
- **THEN** its words name motion, lights that are lit in turn and noise, and the still frames
- **AND** they do not say that the failure is motion

### Requirement: Balanced transitions change no result

Counting balanced transitions SHALL NOT change a verdict, a failure's span, limit, count or
area, a warning or a window, and it SHALL NOT raise an analysis version.

#### Scenario: The digests of the results

- **WHEN** the test videos whose results are pinned by a digest are analysed, and
  `motion-counts-as-flashing` is left out of the lists of interpretations they digest
- **THEN** every digest has the value it had before balanced transitions were counted
