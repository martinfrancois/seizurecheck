# Design

## Context

`FlashRule::critical_difference_for`, `RelaxedTier::strength_for` and
`SceneChangeRule::strength_for` in `crates/seizurecheck-core/src/rule_set.rs` picked the numbers for
HDR content from the transfer function alone. The analysis learns the brightest pixel of a video
only at its end, takes one frame at a time and keeps no frames (ADR 0054). See proposal.md for the
band where the two sets of numbers differ.

## Goals / Non-Goals

- Goal: the verdict an analysis would give that knew the brightest pixel from the first frame.
- Goal: no new work for the other rule sets or for SDR content.
- Non-goal: a size for the bright region. One pixel counts, as ADR 0211 records.
- Non-goal: the metadata of a file, such as its maximum content light level (ADR 0090).

## Decisions

- `Numbers { Sdr, Hdr }` replaces the transfer function as the input of the numbers.
  `Numbers::of(transfer)` gives the numbers a rule set without a level uses.
- `Analyzer::new` adds NHK/JBA on PQ and HLG content with the numbers for HDR content in its
  place, and after every rule set a second state with the numbers for SDR content. The two share
  every stage with equal limits. The second adds a detection of luminance transitions with the
  critical difference for SDR content, its count, and a pattern detector.
- The photometry stage watches a level in units of 1/65,536 cd/m2 per state and, after it
  measures a frame, scans the frame for a luminance above it until one is found. `finish` keeps
  the state whose numbers that picks.
- The second states and the stages only they read come after all others. Once every level is
  exceeded, the lists are cut back to their lengths before them. A stage of the other states
  never counts through a stage that goes.
- `finish` orders the results by the rule set's place in the selection, so a result keeps its
  place whichever state gives it.

## Risks / Trade-offs

- NHK/JBA on PQ and HLG content runs a second detection, count and pattern detector until a pixel
  goes above 200 cd/m2, and on content that never does, to its end. ADR 0211 has the cost.
- One bright pixel brings the looser numbers. A larger region would fail more videos but has no
  source for its size.
