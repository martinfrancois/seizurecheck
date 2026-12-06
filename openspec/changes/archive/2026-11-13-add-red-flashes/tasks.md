# Tasks

## 1. Threshold colours

- [x] 1.1 Search colours on both sides of the red share of 0.8 and of the chromaticity distance
      of 0.2 for each photometric model, with 60-digit decimal arithmetic outside the code base
- [x] 1.2 Find the nearest squared distances on both sides of 2^32 / 25 that two points of the
      diagram can have, and colours that have them

## 2. Rule sets

- [x] 2.1 Extend `crates/seizurecheck-core/tests/rule_set.rs`: the red clauses, the distance at its
      boundary under both comparisons, black, the evidence note and analysis version 2
- [x] 2.2 Add `RedFlashRule`, `ChromaticityDistance`, `EvidenceNote`, `Comparison::OrMore` and
      `FlashKind::Red`, and give each rule set its red rule and its interpretations

## 3. Tests of the analysis

- [x] 3.1 Write `tests/flash/red.rs`: the share, the distance, black, the count, the window
      edge, the area, the lookback, fast flashes, both kinds apart and together, what a red
      failure holds and the order of failures
- [x] 3.2 Write `tests/flash/red_video.rs`: SDR video on both displays, video black, and 4:2:0
      chroma
- [x] 3.3 Extend `tests/flash/trace.rs` to the seven sets with 138 videos, with the verdict per
      kind of flash on the combined set, and take the two red-only videos off the list of
      expectations that are not met

## 4. Red detection

- [x] 4.1 Wire the red stages into the `Analyzer` with a detection that finds nothing, and see
      the tests of group 3 fail on every video that expects a red failure
- [x] 4.2 Implement red detection until `cargo test -p seizurecheck-core` passes
- [x] 4.3 Check that the luminance results on the 90 earlier Trace videos did not change: the
      digests pinned at version 1 still match when red failures and red interpretations are
      left out
- [x] 4.4 Raise the three analysis versions to 2 and pin the three digests over 138 videos

## 5. Measurement and records

- [x] 5.1 Add black and red frames in turn to the example `analysis_speed`, and measure time per
      frame and peak memory before and after
- [x] 5.2 Skip counting on frames without a transition and the flash area pass while no pixel is
      over the count, and measure again
- [x] 5.3 Write the decision records on red detection, on the red flash rule and on what a
      result says about the red rule, and run `cargo xtask check-adr`

## 6. Documents

- [x] 6.1 Update `README.md`, the crate documentation, `CONTEXT.md` and
      `docs/architecture/analysis-model.md` to say what exists now, and check each against the
      code

## 7. Finish

- [x] 7.1 Run `ci/run` until it prints "All checks passed."

## Workflow follow-up

- Archive this change in the same pull request: `openspec archive add-red-flashes --yes`
- Run `ci/run` again after archiving
