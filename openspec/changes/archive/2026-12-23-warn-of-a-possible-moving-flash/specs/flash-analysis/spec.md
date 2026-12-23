# Spec Delta

## ADDED Requirements

### Requirement: A possible flash on a moving object draws a warning

Under every rule set the analysis SHALL warn of a possible flash on a moving object when the lit
area of the frame has more swings within the counting window than the rule set's transition limit.
The warning SHALL NOT change the verdict. See ADR 0463.

#### Scenario: A flashing object crosses the picture

- **WHEN** a patch over 30% of a 480 by 270 frame moves 15 columns a frame at 30 frames per second
  and changes between white and black every two frames
- **THEN** all six rule sets pass, each with a warning of a possible flash on a moving object

#### Scenario: The object never disappears

- **WHEN** the same patch changes between white and a mid grey on black
- **THEN** all six rule sets pass, each with the warning

#### Scenario: A steady object

- **WHEN** the same patch stays white
- **THEN** no rule set warns of a possible flash on a moving object

#### Scenario: Three flashes a second

- **WHEN** the same patch changes every five frames
- **THEN** no rule set warns of a possible flash on a moving object

#### Scenario: Movement without a flash

- **WHEN** a random texture or stripes of 30, 120 or 240 pixels move across the frame
- **THEN** no rule set warns of a possible flash on a moving object

### Requirement: The lit area and its swings

A pixel SHALL turn up or down when its luminance reaches the rule set's critical difference from its
last turning point. The lit area SHALL be the pixels that turned up less those that turned down,
since the first frame. A swing SHALL be a change of the lit area over the area of the warning, up and
down in turn.

#### Scenario: The background moves too

- **WHEN** a patch that flashes crosses a random texture that moves the other way
- **THEN** all six rule sets warn of a possible flash on a moving object

### Requirement: The area of a possible flash on a moving object

A swing SHALL exceed the area limit of a rule set that measures the whole frame, and a tenth of the
frame under one that measures a window, whose own limit it SHALL exceed too. The area is measured
on a sample of the pixels, one in each cell of a grid.

#### Scenario: Between a tenth and a quarter of the frame

- **WHEN** a moving patch that covers 11% or 24% of the frame flashes 7.5 times a second
- **THEN** WCAG 2.3.1 and the Trace Center 2024 proposal warn, and the other four rule sets do not

#### Scenario: A window whose own limit is larger

- **WHEN** the video is shown at 480 by 270 CSS pixels, where the limit of WCAG 2.3.1 is 17% of the
  frame, and the patch covers 14% or 20% of the frame
- **THEN** WCAG 2.3.1 warns for 20% and does not for 14%

#### Scenario: Under a tenth of the frame

- **WHEN** the patch covers 9% of the frame
- **THEN** no rule set warns of a possible flash on a moving object

### Requirement: Flashing the verdict has judged draws no warning of a moving flash

A frame where the pixels that turned more often than the transition limit within the counting window
are over the area themselves SHALL NOT start or extend a warning of a possible flash on a moving
object. A warning that begins at most one second before a failure of the rule set for luminance
flashes, or before its warning of flashes that stay within the relaxed tier, and ends at most one
second after it SHALL be dropped. A failure for scene changes SHALL NOT drop one.

#### Scenario: The object stands still

- **WHEN** a patch over 30% of the frame flashes 7.5 times a second and does not move
- **THEN** all six rule sets fail, and none warns of a possible flash on a moving object

#### Scenario: The object stands still and then moves

- **WHEN** the same patch flashes for one second where it is, and then goes on flashing for more than
  two seconds while it moves
- **THEN** all six rule sets fail, and each warns of a possible flash on a moving object that ends
  more than a second after its last failure

#### Scenario: A small light fails during the whole passage

- **WHEN** a light over 3.2% of the frame flashes in one place, and a patch flashes while it moves
  during that time
- **THEN** WCAG 2.3.1 and the Trace Center 2024 proposal fail without the warning, and the other four
  rule sets pass with it

#### Scenario: Flashes in the relaxed tier

- **WHEN** an area over a quarter of the frame flashes 3.5 times in a second within every limit of
  the relaxed tier of the NHK/JBA guideline, and one of its pixels changed once more before that
- **THEN** the NHK/JBA guideline passes and warns of the relaxed tier alone

#### Scenario: Flashes that merge

- **WHEN** a whole frame changes between black and white on every frame at 144 frames per second
- **THEN** ISO 9241-391 passes and does not warn of a possible flash on a moving object

### Requirement: The warning of a possible moving flash gives its time, area and place

The warning SHALL start at the first swing it counts and end at the last frame whose counting
window holds more swings than the transition limit. It SHALL give the largest swing as its area,
and the rectangle around the pixels that turned in the frame that took each swing over the area. A
time range SHALL cut the warning to the part that lies in it, before a failure in the range can drop
it.

#### Scenario: A range inside the flashing

- **WHEN** a patch flashes while it moves from 2 s to 4 s, and the time range is 3 s to 3.5 s
- **THEN** the warning starts and ends with the range
