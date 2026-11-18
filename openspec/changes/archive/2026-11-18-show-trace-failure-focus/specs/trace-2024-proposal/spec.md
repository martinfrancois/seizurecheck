## ADDED Requirements

### Requirement: A Trace failure has a display focus at its first reported frame

A reported Trace failure SHALL carry a display focus: the scaled Trace window containing
the greatest number of pixels over the transition-count limit at its first reported frame.
Ties SHALL use row order and the window size SHALL be clipped to the frame. The focus SHALL
remain unchanged as the span grows and SHALL NOT affect verdicts or measurements.
ADR 0253 records this display choice, not a rule of the proposal.

#### Scenario: Two separated clusters

- **WHEN** a 192 by 108 frame has 441 failing pixels in columns 10 through 30 and rows 10 through 30, and 484 in columns 130 through 151 and rows 60 through 81
- **THEN** the default-viewing focus starts at column 111, row 41 and is 41 by 41 pixels
- **AND** the total area remains 925 pixels and the full bounds include both clusters

#### Scenario: Equal maxima

- **WHEN** several positions contain the same greatest number of failing pixels
- **THEN** the focus uses the topmost position and then the leftmost

#### Scenario: A window larger than the frame

- **WHEN** a Trace failure has a 41 by 41 window on a 20 by 108 frame
- **THEN** the focus width is 20 and its height is 41, without changing the region used by the rule

#### Scenario: A later cluster becomes larger

- **WHEN** a later frame in one failure span has a larger remote failing cluster
- **THEN** the first reported frame's focus remains and the existing peak area and union bounds still update

#### Scenario: A time range begins inside a failure

- **WHEN** an analysis reports a range starting after the whole video's failure began
- **THEN** its focus describes the first reported failing frame, not an unreported context frame

#### Scenario: Other rule sets

- **WHEN** a failure belongs to a rule set other than Trace
- **THEN** its display focus is absent and its existing window and bounds are unchanged
