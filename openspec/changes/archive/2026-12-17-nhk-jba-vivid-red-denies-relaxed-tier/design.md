## Context

NHK/JBA rule 1 (3) states that the relaxed tier applies only having met rule 1 (1). The luminance
flash area and red transition counters are tracked per pixel across bit-sliced, packed
`heads + spill`, unpacked direct, and twin-parent counter layouts.

## Goals / Non-Goals

- Goal: deny the relaxed tier whenever at least one pixel in the luminance flash area has a red
  transition in the current counting window, across both streaming and `batch_all6` paths.
- Goal: preserve ongoing `TierUse` tracking so red pixels outside the flash area never reset
  `RelaxedDuration`, `RelaxedFlashes`, or `RelaxedStrength`.
- Non-Goal: change the separate rule 1 (1) red flash rule or any other standard's rules.

## Decisions

- Implemented `Counter::has_overlap_in_window_at` and `BitSlicedBand::has_overlap_in_window_at`
  with band and block short-circuiting so clean frames pay zero overhead.
- Captured `RedOverlap { own, bt709 }` in `prepare_all6_p1b` before the next batch mutates
  counters, and in `Analysis::take_counted` after blocking tiered rules from Set-B so red counters
  are always at the same frame.
- Tracked `denied_by_red: Spans` inside `TierState` with lenient-reading handling for
  `RedShareInOwnPrimariesAlone` and `DirectionNeverExpires`.
