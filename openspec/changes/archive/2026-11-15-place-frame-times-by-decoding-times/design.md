# Design

## Where the rule lives

`Clock::stamp` in `crates/seizurecheck-decode/src/timing.rs` already turns each frame's stored time
into the time of the yielded frame and refuses one that does not rise. The rule goes there, so that
it sees the time on the finer grid of ADR 0077 and the frame before. It needs the frame's
best-effort timestamp, which `StoredTime` already carries, and one frame duration in ticks of the
yielded time base: `exact_frame` when the clock uses a finer time base, else `stated_duration`.

## Order of the checks for one frame

1. If the frame before was placed, the frame must have a timestamp of its own, else
   `NoTimestampAfterAPlacedFrame`, and its stored time on the grid must be exactly one frame
   duration after the placed one, else `NotOneFrameAfterAPlacedFrame`. This comes first, so that
   two placed frames in a row are refused.
2. If the stored time is not after the time of the frame before, the best-effort timestamp, moved
   onto the grid in the same way, must differ from the stored time and be exactly one frame
   duration after the frame before. Then the frame takes it, and the best-effort timestamp becomes
   the stored time the next frame is compared with. Else `NotIncreasing`.

No frame is held back: a placed frame is yielded at once, and a frame after it that contradicts
the place ends the decoding, which takes the verdict away.

## What the report gets

`Notes` gains `placed_frames`, with the count and the timestamps of the first and the
last placed frame. `crates/seizurecheck-cli/src/decoder.rs` writes them as the interpretation
`frame-times-from-the-decoding-times`, with the times from the first frame as `m:ss.hh`, rounded
down as the HTML report writes a time. `interpretations` takes the command's clock for that.
