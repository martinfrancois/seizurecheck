## Context

`ChainSample` in `pattern/scan.rs` is what a chain writes to each sample of its line, and
`MapPixel` in `pattern/frame_map.rs` what the frame map keeps per pixel. Both held `to_start` and
`to_end` in a byte and the period in 16 bits, 6 bytes in all. The motion stage, the level stage
and the area stage read the distances and the period.

## Goals / Non-Goals

**Goals:** a still grating of stripes wider than 510 pixels is a stationary pattern; a period up
to 65,535.9375 pixels is reported in full; the oscillating stripes of issue 139 still fail; no
result changes on the frames the reference media hold.

**Non-Goals:** a change to the rule of ADR 0167; lines of 65,536 samples or more.

## Decisions

- The distances become `u16`, with `OUT_OF_REACH` at 65,535.
- The period becomes 20 bits: the low 16 in a field of their own, the high 4 in bits 4 to 7 of
  the flags, which no flag used. `ChainSample::period` and `MapPixel::period` join them, and
  `new` and `set_stripe` split them. Both types stay at 8 bytes with no padding.
- The motion stage computes the ends of a stripe in `i32` and `isize` from `steps`, so no sum of
  two distances overflows.
- The compact planes of the fast scan keep 14 bits of the period. They serve only a band whose
  coarse end is shorter than 1,024 pixels a pair (`short_periods`), and `compact_period` caps
  the value there.

## Risks / Trade-offs

- 2 bytes more per sample and per pixel of each frame map: 8 bytes per pixel under one rule set
  with a pattern rule and 20 under all four, within the 10% margin of the memory estimate.
