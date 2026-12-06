# Design

## Context

`docs/architecture/analysis-model.md` is the design of the whole analysis. Its sections "Red
flashes", "What photometry produces per pixel", "Transition detection", "Counting" and
"Boundaries as encoded" say what a red flash is and how it is counted. `seizurecheck-core` has the
stages for luminance flashes: photometry per photometric model, detection, counting with run
rings, the flash area and failures. This change adds the red transition next to the luminance
transition and reuses every stage after detection. This page says how the code is laid out and
which points the analysis model left to it.

## Goals / Non-Goals

**Goals:**

- A verdict that covers red flashes on SDR content under ITU-R BT.1702-3, Ofcom and
  ISO 9241-391, identical on every platform.
- The verdict Trace's lists expect on `broadcast_30fps_red01`, `broadcast_30fps_red02` and all of
  `broadcast_30fps_combo01`.
- Tests on both sides of every red limit: the red share, the chromaticity distance, black, the
  count and the area.
- The two boundaries of the distance, "more than 0.2" and "0.2 or more", as data.
- A result from which a report can say that 0.2 rests on thin evidence.
- A video without red costs about what it cost before.

**Non-Goals:**

- WCAG, the Trace 2024 proposal and NHK/JBA. `Comparison::OrMore` exists for the Trace
  proposal, whose rule set comes with another change.
- HDR content, regular patterns, the warning for extended flashing.
- Decoding, the command and the report.
- A luminance floor for the chromaticity of very dark pixels. It stays an open point of the
  analysis model: only a pixel with no light at all is black.

## Decisions

- A red flash rule holds its clause, its chromaticity distance and the evidence note. The
  lookback, the count, the merge interval, the admission rule and the area limit come from the
  rule set's luminance rule, see ADR 0068.
- The chromaticity distance is a fraction with a comparison, `1/5` and "more than" for the three
  rule sets. The squared distance is compared by cross-multiplication in 128 bits. No two
  points are exactly 0.2 apart in units of 1/65,536, so the two comparisons agree at 0.2 and a
  test tells them apart at 1/4.
- Photometry gives luminance and the saturated-red flag per pixel. The analysis keeps the
  R'G'B' code values of the frames inside the lookback once, and red detection computes the
  chromaticity of a pixel from them only when its flag differs from an earlier sample. This
  differs from the table of the analysis model, which lists the chromaticity as a plane. The
  results are the same, and the measurement that decided it is in ADR 0067.
- Red detection is a stage per photometric model, chromaticity distance and lookback. Its
  transitions use the two directions of luminance transitions, "into red" as rising, so the
  counting stage, the run rings and the flash area are the ones of luminance flashes, with one
  counting stage per kind.
- Each rule set has two kinds of flash with a counting stage and a list of failures each. A
  result merges the two lists by the first frame of each failure.
- Detection reports whether it found any transition, and counting skips a frame without one.
  The counter remembers the newest run that ever reached the last place of a ring, and the pass
  for the flash area is skipped while that run is older than the counting window. Both were
  added because the red stages doubled the time per frame of a still picture, and both are
  measured in ADR 0067.
- The frames inside the lookback are held by one type for luminance, the flag and the code
  values. A buffer has room for exactly one frame.
- What a result says about the red rule: an evidence note on the rule, the interpretation
  `red-flash-by-the-iso-definition` under ITU-R and Ofcom, `red-on-linear-light-counted-apart`
  under all three, and `red-against-black-counts` when a red transition against black was found,
  see ADR 0069.

## Risks / Trade-offs

- Memory per pixel about doubles, because the red run rings exist for every video: 151 bytes per
  pixel for sRGB content under the three rule sets at 30 frames per second, 226 for SDR video.
  Allocating them at the first red transition would save 29 bytes per pixel and counting stage
  for a video without red and make the memory need depend on the content.
- A frame in which every pixel flashes red computes chromaticity for every pixel: 44 ms per
  1920 by 1080 frame under one rule set, against 16 ms for black and white frames.
- `red-against-black-counts` can appear on a verdict that did not depend on it.
- The WCAG and Trace 2024 rule sets are built in parallel. If they reach `main` first, this
  change adds their red rules, with "0.2 or more" for the Trace proposal. If not, the change
  that adds them does.
