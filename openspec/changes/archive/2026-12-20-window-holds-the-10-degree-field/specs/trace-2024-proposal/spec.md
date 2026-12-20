## MODIFIED Requirements

### Requirement: A Trace failure has a display focus at its first reported frame

A reported Trace failure SHALL carry a display focus: the scaled Trace window containing
the greatest number of pixels over the transition-count limit at its first reported frame.
Ties SHALL use row order and the window size SHALL be clipped to the frame. The focus SHALL
remain unchanged as the span grows and SHALL NOT affect verdicts or measurements.
ADR 0253 records this display choice, not a rule of the proposal.

#### Scenario: Two separated clusters

- **WHEN** a 192 by 108 frame has 441 failing pixels in columns 10 through 30 and rows 10 through 30, and 484 in columns 130 through 151 and rows 60 through 81
- **THEN** the default-viewing focus starts at column 110, row 40 and is 42 by 42 pixels, the
  window that holds the Trace field of 41.6 by 41.6 pixels
- **AND** the total area remains 925 pixels and the full bounds include both clusters

#### Scenario: Equal maxima

- **WHEN** several positions contain the same greatest number of failing pixels
- **THEN** the focus uses the topmost position and then the leftmost

#### Scenario: A window larger than the frame

- **WHEN** a Trace failure has a 42 by 42 window on a 20 by 108 frame
- **THEN** the focus width is 20 and its height is 42, without changing the region used by the rule

#### Scenario: A later cluster becomes larger

- **WHEN** a later frame in one failure span has a larger remote failing cluster
- **THEN** the first reported frame's focus remains and the existing peak area and union bounds still update

#### Scenario: A time range begins inside a failure

- **WHEN** an analysis reports a range starting after the whole video's failure began
- **THEN** its focus describes the first reported failing frame, not an unreported context frame

#### Scenario: Other rule sets

- **WHEN** a failure belongs to a rule set other than Trace
- **THEN** its display focus is absent and its existing window and bounds are unchanged

### Requirement: A transition counts when 25% or more of a window changes in step with it

Under the Trace Center 2024 proposal, definitions of the potentially hazardous area threshold
and of sufficiently synchronized transitions, a transition of a pixel SHALL count only when the
pixels with a transition in its direction within 20 ms of it, in a window holding the pixel, are
25% or more of that window's 10 degree field. By default the field is 416 by 416 CSS pixels,
scaled to the frame. This is an interpretation, recorded in ADR 0046, ADR 0049 and ADR 0444.

#### Scenario: Exactly 25% of the window on a 1920 by 1080 frame

- **WHEN** 43,264 pixels inside one window of 416 by 416 pixels have seven transitions within one
  second, all in step
- **THEN** the rule set fails

#### Scenario: One pixel less

- **WHEN** 43,263 pixels have them
- **THEN** the rule set passes

#### Scenario: Two areas in step

- **WHEN** two areas of 21,632 pixels each, inside one window, change in the same frames seven
  times within one second
- **THEN** the rule set fails

#### Scenario: Two areas 33.3 ms apart

- **WHEN** the second area changes one frame after the first at 30 frames per second, or two
  frames after it at 60 frames per second
- **THEN** the rule set passes, and WCAG 2.3.1 fails

#### Scenario: Two areas exactly 20 ms apart

- **WHEN** the second area changes one frame after the first at 50 frames per second
- **THEN** the rule set fails
- **AND** at 49 frames per second, 20.4 ms apart, it passes

#### Scenario: Opposite directions in the same frame

- **WHEN** one area rises in the frames in which the other falls
- **THEN** the two do not add up and the rule set passes

#### Scenario: A small area in step with two large areas in turn

- **WHEN** two areas of 45,760 pixels each change four times within one second at frames of
  their own, and an area of 100 pixels between them changes in each of those eight frames in the
  direction of the large area that changes with it
- **THEN** the rule set fails with a flash area of 100 pixels
- **AND** every other rule set passes
- **AND** the small area alone passes, and the two large areas alone pass

### Requirement: A red transition counts when 25% or more of a window changes in step with it

A red transition of a pixel SHALL be counted only when the pixels with a red transition in the
same direction within 20 ms of it, in a window of the rule set that holds the pixel, are 25% or
more of the window's field. Red
transitions in the same direction within 15 ms SHALL merge like luminance transitions. Red
transitions and luminance transitions SHALL not add up to one area.

#### Scenario: Exactly 25% of the window on a 1920 by 1080 frame

- **WHEN** 43,264 pixels inside one window of 416 by 416 pixels have seven red transitions
  within one second, all in step
- **THEN** the rule set fails with a red flash failure that names no window

#### Scenario: One pixel less

- **WHEN** 43,263 pixels have them
- **THEN** the rule set passes

#### Scenario: Two red areas in step

- **WHEN** two areas of 21,632 pixels each, inside one window, change between grey 127 and the
  red primary in the same frames seven times within one second
- **THEN** the rule set fails
- **AND** with the second area one frame late at 30 frames per second, or two frames late at 60
  frames per second, 33.3 ms, it passes

#### Scenario: A luminance area and a red area in step

- **WHEN** one of the two areas changes between black and white and the other between grey 127
  and the red primary, in the same frames
- **THEN** the rule set passes

#### Scenario: Alternating frames at 144 frames per second

- **WHEN** the whole frame alternates between grey 127 and the red primary at 144 frames per
  second
- **THEN** the rule set passes, because the red transitions merge
- **AND** at 120 frames per second it fails
