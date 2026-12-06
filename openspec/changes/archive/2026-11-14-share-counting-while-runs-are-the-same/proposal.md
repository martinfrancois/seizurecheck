# Proposal

## Why

[Issue 54](https://github.com/martinfrancois/seizurecheck/issues/54) asks for 3840 by 2160 frames within 2 GB, and the run rings of the counting stages are
most of the memory and, on flashing content, most of the time. Two pairs of rule sets kept rings
of their own although their runs are the same: ISO 9241-391 next to ITU-R BT.1702-3 and Ofcom
below 65 frames per second, and the NHK/JBA guideline next to ITU-R BT.1702-3 on PQ and HLG
content.

## What Changes

- A counting stage that merges fast flashes counts through the stage that is the same without a
  merge interval, until a frame comes within its merge interval of an earlier frame. From that
  frame on it counts on its own, starting from a copy of the runs counted so far. This applies
  when the admission rule decides each frame as it arrives, which is every rule set but the Trace
  Center 2024 proposal.
- Counting stages that differ only in the highest limit a rule set asks about share one ring with
  the places of the highest. On PQ and HLG content ITU-R BT.1702-3 and the NHK/JBA guideline count
  in one set of rings.
- The stage counts that `Analyzer::stages` reports change accordingly. No verdict, failure,
  warning, window or interpretation changes, so no analysis version moves.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `flash-analysis`: the requirement "Rule sets with equal limits share their work" says when a
  counting stage serves more than one rule set, with the new stage counts.

## Impact

- `crates/seizurecheck-core/src/analysis.rs`: the stand-in and the shared ring.
- Tests in `crates/seizurecheck-core/tests/flash/analyzer.rs` and `nhk_jba/`.
- `docs/architecture/analysis-model.md` and ADR 0123.
