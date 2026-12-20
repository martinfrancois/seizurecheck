# Design

## Context

ADR 0051 put a frame near the limit when its pixels with four or more luminance runs in the last
second covered more than the rule set's area limit. The extended-flashing state took luminance
frames only, from the generic path and from the two batched paths. A counting stage of red
transitions was asked about the flash limit alone.

## Goals / Non-Goals

Count red flashes toward the warning and change no verdict. Flashing on a small area is issue 444.

## Decisions

- One extended-flashing state per kind of flash in each rule state. The counting stages of
  luminance and of red transitions deliver their frames in their own order, so one state per kind
  keeps each state's frames in time order. The warnings of the two states are joined as the
  warnings of two joined states are.
- The state of the second red test (ADR 0334) has a red state of its own. A state that joins for
  its reading of luminance transitions shares the red flashes of the state before it and has none.

ADR 0448 records the options and the reasons.

## Risks / Trade-offs

The red stages of the three rule sets keep one more ring limit. The gradual red readings of
ADR 0280 do not feed the warning; only the sampled red transitions do. The count of flashes that
move (ADR 0465) does not feed it either.
