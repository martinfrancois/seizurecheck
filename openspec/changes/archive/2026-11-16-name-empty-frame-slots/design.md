# Design

## Approach

- `FrameSlots` holds one frame duration of `r_frame_rate` in ticks of the clock as an exact
  fraction. Each step between two yielded frames is rounded to the nearest whole number of frame
  durations; a step that differs from it by one tick of the stream or more is off the grid.
- The slots are given only when no step is off the grid, some step spans two frame durations or
  more, and more than half of the steps are exactly one.
- `Notes::empty_frame_slots` holds the count, the rate and the first and last empty slot. An
  animated image gets none.
- The report crate has its own `EmptyFrameSlots` and `FrameRate`; `EmptyFrameSlots::in_words`
  gives the sentence both reports print.

## Why not other rates

`avg_frame_rate` moves with a missing frame, and FFmpeg states no constant rate for any container.
ADR 0206 has the trial behind the choice.
