# Design

## Context

ADR 0051 put a frame near the limit when its pixels with four or more luminance runs in the last
second covered more than the rule set's area limit. The extended-flashing state took luminance
frames only, from the generic path and from the two batched paths. A counting stage of red
transitions was asked about the flash limit alone.

## Goals / Non-Goals

Count red flashes toward the warning and count flashing over the count limit on a small area.
Change no verdict. Settling whether the share should follow the viewing condition is a non-goal:
issues 448 and 555 decide that in one record.

## Decisions

- One extended-flashing state per kind of flash in each rule state. The counting stages of
  luminance and of red transitions deliver their frames in their own order, so one state per kind
  keeps each state's frames in time order. The warnings of the two states are joined as the
  warnings of two joined states are.
- The state of the second red test (ADR 0334) has a red state of its own. A state that joins for
  its reading of luminance transitions shares the red flashes of the state before it and has none.
- A frame is near the limit for a kind when its pixels with four or more runs of that kind are
  over the area limit, or its pixels over the count limit are over 1.5% of the frame. The warning's
  area is the pixels with four or more runs.
- Where the batched paths decide whether to measure the area near the limit, they use the smaller
  of the area limit and the 1.5%, so every frame that can be near the limit has its area.

ADR 0448 records the options and the reasons.

## Risks / Trade-offs

More frames have their area near the limit measured in the batched paths, and the red stages of
the three rule sets keep one more ring limit. The gradual red readings of ADR 0280 do not feed the
warning; only the sampled red transitions do.
