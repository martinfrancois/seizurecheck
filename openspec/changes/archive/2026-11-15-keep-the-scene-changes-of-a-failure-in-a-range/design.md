# Design

## Context

`Analyzer::track_scene_changes` in `crates/seizurecheck-core/src/analysis.rs` records each frame's
scene change, asks whether the count is over the limit, and hands a failure for the frame to the
rule set's spans. The failure's area was the frame's own scene change, or 0 for a frame without
one, and a span keeps the largest area of its frames. A time range reads a margin before the range
and passes only the range's frames through the gate
([ADR 0157](../../../../docs/adr/0157-a-pixels-last-direction-expires-after-the-counting-window.md)),
so the margin's scene changes never reached the span.

## Goals and non-goals

- Goal: a failure that reaches into a range gives the largest scene change of its frames, those in
  the margin included.
- Goal: the whole file's results stay identical, so no analysis version and no digest moves.
- Non-goal: the whole file's area for failures that began more than 3 s before the range, early in
  the margin or before it. ADR 0173 says how their area can differ.

## Decisions

- `SceneState` gets `largest`: the most pixels of one scene change since the count last went over
  the limit, and 0 while it is not over. `SceneState::track_area` updates it at every
  frame the analysis reads, before the gate.
- The failure of a frame over the limit carries `largest` as its area. In the whole file a span
  starts at the frame whose scene change pushed the count over the limit, so the running maximum
  over the span equals the span's maximum of its frames' own areas, frame for frame.
- In a range, the margin before is longer than the counting window. The newest scene change the
  first window of the range counts lies in the margin, and the count is over the limit from that
  frame to the range, so `largest` holds at least that scene change, and with it at least 80% of
  the frame.

ADR 0173 records the options weighed.

## Risks and trade-offs

- One `u64` more per rule set with a rule for scene changes.
- The time-range tests require that a cut failure is never larger than the whole file's. With the
  margin of ADR 0157 the range's count is the whole file's from 3 s before the range when NHK/JBA
  is checked alone, and from further back with more rule sets. For a failure that began after
  that, `largest` covers the same scene changes as the whole file's span or fewer. The time-range
  tests pass.
