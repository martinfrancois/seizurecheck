# Design

## Context

`Clock::stamp` in `crates/seizurecheck-decode/src/timing.rs` holds the rule of ADR 0169: a frame whose
stored time does not rise takes its best-effort timestamp, moved onto the frame grid, when that is
exactly one frame duration after the frame before, and the frame after a placed frame must carry
the next frame time itself. See proposal.md for why the near repeat joins it.

## Goals / Non-Goals

- Goal: one place that decides where a frame whose time does not rise goes, for both shapes.
- Non-goal: any change for a stored time that steps back, a gap, or a time one tick after the
  frame before.

## Decisions

- The decision moves into `Clock::fits`, which takes the best-effort timestamp, the time of the
  frame before, the slot one frame after it, and whether the timestamp repeats, and says whether
  the frame goes to the slot. The check on the frame after a placed frame stays where it is and
  covers both kinds, so the near repeat needs no state of its own.
- "Repeats" compares the timestamps the two frames carry themselves, in ticks of the stream, not
  the times on the grid: on a coarse time base two different stored times can land on one grid
  point, and the earlier of them is a step back. A time FFmpeg or the clock worked out for the
  frame before is no repeat the file stores.
- The best-effort timestamp is compared after it is moved onto the grid, as ADR 0169 does. On a
  coarse time base a best-effort timestamp less than one stream tick after the frame before lands
  on the frame before and is refused.
- The placed frame keeps its best-effort timestamp as the stored time the next frame is compared
  with, as a frame placed by ADR 0169 does.
- Both kinds count in `Notes::placed_frames`, and the interpretation keeps its id
  `frame-times-from-the-decoding-times`. Its sentence names what both kinds share: the decoder
  placed the frame one frame after the frame before by the decoding times.

## Risks / Trade-offs

- [The times differ from both tested players' at the repeat] → the interpretation in the report
  gives where the placed frames are; ADR 0171 says what it can change.
- [A later FFmpeg works out best-effort timestamps differently] → the pinned digests of the
  `times-` fixtures change, and the record says to look again.
