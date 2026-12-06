# Design

## Context

`Clock::stamp` in `crates/seizurecheck-decode/src/timing.rs` places a frame whose stored time does not
rise one frame after the frame before, by ADR 0171, and remembers in `placed_last` that it did.
The frame after a placed frame must then carry the next frame time itself. See proposal.md for
why the frame after a placed repeat may be placed too.

## Goals / Non-Goals

- Goal: place the frame after a placed repeat when its decoding time fixes its place and the
  frame after it confirms the place.
- Non-goal: any change after a placed step back, or for a gap, a time one tick after the frame
  before, or a third frame in a row.

## Decisions

- `placed_last` becomes an `Option<Placement>` that says why the frame before was placed: a
  repeat, a step back, or a frame after a placed repeat. Only `Repeat` lets the next frame take
  its decoding time too, so at most two frames in a row are placed.
- The frame after a placed repeat goes through the same check as any frame whose time does not
  rise, measured against the place the repeat got: its stored time on the grid is not after that
  place, and `Clock::fits` says whether its best-effort timestamp is at the next slot. That frame
  does not repeat the timestamp the repeat carries, so only a best-effort timestamp exactly one
  frame on places it.
- When the frame after a placed frame fails, the error stays
  `TimestampProblem::NotOneFrameAfterAPlacedFrame`, also when it failed the second check: its
  message says that the frame before was placed and this frame is not one frame after it, which
  is what went wrong. A new error would tell the user nothing more.
- A second placed frame that is the last frame of the file keeps its place, as a single placed
  last frame does (ADR 0169). With FFmpeg 9.0.2, a last frame has no later packet to take its
  best-effort timestamp from, so the shape at the end of a file stays refused, which
  `times-early-frame-after-a-near-repeat-at-the-end.mp4` pins.

## Risks / Trade-offs

- [A file whose stored times lag one frame behind from some point on] → the third frame in a row
  is refused, so the lag is never placed.
- [The times differ from mpv's at the frame after the repeat] → mpv shows it one frame earlier
  for two frame durations; every frame mpv shows is still analysed, and ADR 0168 says what it can
  change.
- [A later FFmpeg works out best-effort timestamps differently] → the pinned digests of the
  `times-` fixtures change, and the record says to look again.
