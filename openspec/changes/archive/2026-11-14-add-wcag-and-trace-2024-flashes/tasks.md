# Tasks

## 1. Rule sets and the viewing condition

- [x] 1.1 Extend `crates/seizurecheck-core/tests/rule_set.rs`: the labels, clauses and limits of
      WCAG 2.3.1 and the Trace Center 2024 proposal, each limit at its boundary
- [x] 1.2 Add the two rule sets, the new limit types and the `viewing_condition` module

## 2. Threshold tests

- [x] 2.1 Work out, outside the code base, the code values around a Michelson contrast of 1/17,
      the window sizes under stated viewing conditions in 60-digit decimal arithmetic, and a
      model of the fine pattern test for checkerboards, bars and noise
- [x] 2.2 Write the tests under `crates/seizurecheck-core/tests/flash/`: windows at 1920 by 1080,
      1280 by 720, 3840 by 2160, 4:3 and portrait with exactly 25% for both comparisons, a
      stated viewing condition, fine patterns, the synchrony gate at 30, 49, 50 and 60 frames
      per second, a small area between two large ones, fast flashes at 144 and 240 frames per
      second and at 15 ms, and what a failure holds
- [x] 2.3 Widen the existing tests from three to five rule sets

## 3. Trace's test media

- [x] 3.1 Extend `tests/flash/trace.rs` to the eight sets for WCAG and the Trace proposal, and
      the list of expectations that are not met, with a reason per entry

## 4. The engine

- [x] 4.1 Add the windows, the admission rules and the area test per rule set
- [x] 4.2 Run the tests of groups 2 and 3 against an area stage that finds nothing in a window,
      and see every test that expects a fail under the two rule sets fail
- [x] 4.3 Make `cargo test -p seizurecheck-core` pass
- [x] 4.4 Date a transition at the frames in which its pixel changes, after the synchrony tests
      at 49 and 60 frames per second failed, and check that the three pinned digests stay
- [x] 4.5 Pin the digests of the two new rule sets

## 5. Red flashes under the two rule sets

- [x] 5.1 Rebase onto the red flash change and give both rule sets a red flash rule: "more than
      0.2" for WCAG 2.3.1, "0.2 or more" for the Trace Center 2024 proposal
- [x] 5.2 Count red transitions through the admission rule and in the window of the rule set
- [x] 5.3 Write `tests/flash/red_windows.rs`: a red area of exactly a quarter of each window,
      red areas in and out of step, a luminance area and a red area in step, and a fine
      checkerboard of grey and red
- [x] 5.4 Run the red tests against a red detector without the dating rule, see the test with
      two red areas two frames apart at 60 frames per second fail, and add the rule
- [x] 5.5 Add a test in which a distance of exactly the limit decides, under both rule sets
- [x] 5.6 Extend `tests/flash/trace.rs` to the red sets and the red columns of the combined
      sets, and pin the digests again

## 6. Measurement and records

- [x] 6.1 Extend the example `analysis_speed` to five rule sets and measure time per frame and
      peak memory
- [x] 6.2 Write the decision records on the stated viewing condition and on the date of a
      transition, and run `cargo xtask check-adr`

## 7. Documents

- [x] 7.1 Update `README.md`, `CONTEXT.md`, the crate documentation, `docs/agents/rust-style.md`
      and `docs/architecture/analysis-model.md` to say what exists now, and check each against
      the code

## 8. Finish

- [x] 8.1 Run `ci/run` until it prints "All checks passed."

## Workflow follow-up

- Archive this change in the same pull request:
  `openspec archive add-wcag-and-trace-2024-flashes --yes`
- Run `ci/run` again after archiving
