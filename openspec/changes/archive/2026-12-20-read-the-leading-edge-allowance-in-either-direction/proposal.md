## Why

ITU-R BT.1702-3 accepts flashes whose leading edges are 360 ms or more apart, 334 ms at 60 Hz,
and Ofcom flashes whose leading edges are 9 frames or more apart. seizurecheck has no test for
either and held that such flashes never put seven transitions within one second. That holds only
when the rises and the falls are both that far apart. Rises 360 ms apart, with each fall one
frame before the next rise, put seven transitions within 960 ms at 25 frames per second, and the
video fails ITU-R. The failure named no interpretation it rests on, although a leading edge can
be a rise or a fall and a reader of the text could pass it (issue 418).

## What Changes

- The verdict stays the stricter one: a pixel fails on its count alone.
- `pacing-follows-from-the-count` is ITU-R's alone and its lenient reading is evaluated: a pixel
  whose runs in either direction are each at least 334 ms apart within the counting window is
  acceptable. The time comes from the frames' times, not from a number of frames.
- Ofcom gets `ofcom-pacing-follows-from-the-count`, the same reading at 360 ms.
- `nine-frames-are-360-ms` stays for the frame count against the time. Its lenient reading, 9
  frames of the video, would need a second count of the leading edges, so a report names it among
  the readings not evaluated.
- ITU-R's counting stages keep the close leading edges, as Ofcom's did. On sRGB and HDR content,
  ITU-R and Ofcom no longer share a counting stage.
- The analysis versions of ITU-R and Ofcom go from 3 to 4, and their pinned digests move.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `itu-r-bt1702`: the allowance applies only when both directions are far enough apart, and its
  lenient reading is evaluated.
- `ofcom-annex-1`: the same at 360 ms; `nine-frames-are-360-ms` is not evaluated.
- `flash-analysis`: the scenario of a failure that two Ofcom readings remove only together.
- `command-line`: the scenario of a failure that rests on one interpretation alone.

## Impact

`crates/seizurecheck-core` (the interpretations, the rule sets, the counting stages and the
batch paths that count leading edges, the analysis versions), the CLI's findings test and the
report's mapping test, ADR 0449, the notes in ADR 0157 and ADR 0165, `docs/README.md`, the
analysis model and the user pages on lenient readings and on what a pass does not cover.
