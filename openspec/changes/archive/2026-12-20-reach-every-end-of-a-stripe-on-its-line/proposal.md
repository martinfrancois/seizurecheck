## Why

The frame map held the distance from a pixel to each end of its stripe in one byte and the mean
period of its chain in 16 bits of 1/16 pixel. Since the default band takes its coarse end from 9
picture heights, stripes wider than 510 pixels are in the band in frames wider than about 4,700
pixels. A still grating of such stripes got a changing-pattern failure, so ISO 9241-391 failed
it where its nine pairs pass six, and a period above 4,095.9375 pixels was reported as 4,095.9375
(issue 518).

## What Changes

- The distances to the ends of a stripe take 16 bits and reach 65,534 samples.
- A chain's mean period takes 20 bits and reaches 65,535.9375 pixels. Its top 4 bits sit in the
  unused top of the flags byte, so a sample of the scan and a pixel of the frame map take 8
  bytes, up from 6.
- The rule of ADR 0167 for a pixel whose stripe has no end in reach stays.
- The analysis versions of ITU-R, Ofcom and ISO go from 2 to 3 and that of NHK/JBA from 3 to 4.
  The pinned digests stay.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `pattern-analysis`: a requirement says how far the frame map reaches, and the requirement for
  changing tiles names the new reach.

## Impact

`crates/seizurecheck-core/src/pattern` (scan, frame map, motion, level, area, detector), the
rule sets' analysis versions, the pattern model, ADR 0167 and `docs/README.md`.
