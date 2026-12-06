# Design

## Context

`Timeline::end_of_newest` in `crates/seizurecheck-core/src/pattern/timeline.rs` and
`ExtendedFlashingState::finish` in `crates/seizurecheck-core/src/flash/extended.rs` let the last frame
last as long as the time between the last two frames. `VideoFile::end` in
`crates/seizurecheck-decode/src/video_file.rs` gives the end the file states. The command
(`crates/seizurecheck-cli/src/run.rs`) used it only for the duration in the report.

## Goals / Non-Goals

- Goal: the last frame counts for as long as the file shows it.
- Goal: no change for a caller that knows no end.
- Non-goal: a frame duration inside the video. A frame lasts until the next one begins, as before.

## Decisions

- `Analyzer::finish_at(end)` next to `Analyzer::finish()`; both run `finish_with`, which takes the
  end the video states or none.
- `Clock::end_of_newest(end)` checks the time base and gives the end in ticks only when it comes
  after the newest frame's start. An end in another time base is `AnalysisError::TimeBaseChanged`.
- When `Analyzer::offer` meets a frame after a time range's margin, it keeps the end of that
  margin, from `Limits::end_of_margin`, rounded up to a whole tick. It ends the last frame read and
  takes precedence over an end the caller gives, so the result is that of a video holding only the
  frames read.
- `Timeline::end_at` stores the end, and `end_of_newest` returns it. `ExtendedFlashingState::finish`
  takes it.
- The command passes `VideoFile::end` only when decoding reached the end of the file.

## Risks / Trade-offs

- Two calls end an analysis; a caller with an end has to know of the second.
- Real footage whose last packet states another duration than the last frame interval can change
  its pattern verdict or extended-flashing warning near the end.
