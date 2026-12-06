# The last frame lasts as long as the file says

## Why

The last frame of a video lasted as long as the time between the last two frames, because
`Analyzer::finish` took no end time, although the decoder knows when the file says the last frame
ends ([issue 51](https://github.com/martinfrancois/seizurecheck/issues/51)). A pattern held in the
last frame of a video file counted for one frame interval and could pass, and a short last frame
after a long one counted as long as the long one.

## What Changes

- `Analyzer::finish_at(end)` ends the video where the file says. Verdicts can change, not the
  calls that exist. The pattern timeline
  and the span of extended flashing end the last frame there. `Analyzer::finish()` keeps the time
  between the last two frames.
- The command passes the end the file states when decoding reached the end of the file. After a
  time range stopped the run, the last frame read lasts until the end of the margin after the
  range.
- The analysis versions of ITU-R BT.1702-3, Ofcom, ISO 9241-391 and NHK/JBA rise.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `pattern-analysis`: when the last frame ends, for the time on screen.
- `flash-analysis`: when the last frame ends, for the span of extended flashing.

## Impact

- `seizurecheck-core`: `analysis.rs` (`finish_at`, the frame after the last one read),
  `pattern/timeline.rs`, `flash/extended.rs`, `flash/clock.rs`, the analysis versions.
- `seizurecheck-cli`: `run.rs` passes `VideoFile::end`.
- Verdicts: a pattern in the last frame of a video file, and a warning of extended flashing near
  the end of one, where the file's end differs from the time between the last two frames.
  Animated images change only in their last frame read.
- Docs: ADR 0214, the pattern and analysis models, the page of what a pass does not cover.
