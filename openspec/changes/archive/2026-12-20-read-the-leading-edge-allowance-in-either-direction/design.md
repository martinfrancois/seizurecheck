## Context

Each counting stage keeps a ring of runs per pixel. Ofcom's stages already kept the newest close
pair of leading edges per direction, with close meaning fewer than 9 frames apart, so that the
lenient reading of `nine-frames-are-360-ms` could be evaluated. ITU-R's stages kept none.

## Goals / Non-Goals

**Goals:** a failure that the allowance in either direction would remove names the
interpretation it rests on; the time is exact at every frame rate and on variable frame times;
the verdict stays the stricter one.

**Non-Goals:** a pass for such flashes; a second count of the leading edges in frames of the
video; a change in what the count does.

## Decisions

- Close means less than the rule set's time apart on the frames' times. The clock gives, for each
  frame, the oldest frame within that time, and the counting stage keeps one such frame per recent
  frame. Two runs are close when the older one starts at or after the oldest frame within reach of
  the newer one.
- A pixel with eight or more runs in the window has a close pair in some direction, because three
  times 334 ms is more than a second, so the stage needs no frame lookup for it. A stage asserts
  that its time is at least a third of the counting window.
- A counting stage keeps the time apart as part of its key. ITU-R at 334 ms and Ofcom at 360 ms
  no longer share a stage, and a snapshot cache is kept per time.

## Risks / Trade-offs

- On sRGB and HDR content with both rule sets the analysis keeps two more counting stages for
  luminance and one more for red. On BT.709 content ITU-R and Ofcom already used different
  photometry, so the count of stages stays.
- A frame where ITU-R is over its count now also works out which pixels are paced. The
  `Benchmark` workflow measures the cost on the feature film.
