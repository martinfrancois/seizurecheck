# Tasks

## 1. Counting

- [x] 1.1 Test that a rise exactly one second after the last rise starts a run, that one frame
      less continues it, and that rises less than a second apart stay one run, in
      `crates/seizurecheck-core/tests/flash/transitions.rs`, and the same edge for scene changes in
      `nhk_jba/scene_changes.rs`; watch them fail, then keep the frame of each pixel's last
      transition in the counter
- [x] 1.2 Raise the analysis version of every rule set and check the pinned digests with
      `cargo test -p seizurecheck-core --test flash --test rule_set --test documented_cases`
- [x] 1.3 Update the flash tests' memory estimate for the larger counter

## 2. Time ranges

- [x] 2.1 Test the case of issue 66 as a whole video and as a range, and ranges of that video
      against the whole video, in `crates/seizurecheck-core/tests/flash/time_range.rs`; then add a
      counting window to the margin before and pin the new margins
- [x] 2.2 Test that the case of issue 66 gives the same analysis on 1, 2, 3 and 16 threads, on a
      frame of three bands of rows
- [x] 2.3 Give the margin for the span of the extended-flashing warning the second counting window
      too, and pin it in `the_margins_come_from_the_rule_sets`
- [x] 2.4 Update the command's tests of a range and the help of `--from` and `--to`, and
      regenerate the report schema after the changed comment

## 3. Real footage

- [x] 3.1 Record the results again with `cargo xtask real-footage --offline --record`, for the
      ranges and for the whole files
- [x] 3.2 Compare every range with the whole file failure by failure, and the whole files with
      their reports from before, and write down what moved

## 4. Records

- [x] 4.1 ADR 0157, the status of ADR 0044 and ADR 0153, the index and the glossary; check with
      `cargo xtask check-adr`
- [x] 4.2 `docs/architecture/analysis-model.md`, `docs/reading-the-output.md`,
      `docs/performance.md` and `docs/reference-set/real-footage.md`

## Workflow follow-up

- The full `ci/run` runs after the review of the pull request, before the merge.
- Archive the change in the pull request that implements it.
