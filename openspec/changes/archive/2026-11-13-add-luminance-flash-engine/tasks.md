# Tasks

## 1. Rule sets

- [x] 1.1 Write `crates/seizurecheck-core/tests/rule_set.rs`: names, editions, clauses, the
      provisional flag, and each limit at its boundary
- [x] 1.2 Add the `rule_set` module with one module per standard until the tests pass

## 2. Threshold tests

- [x] 2.1 Search code values on both sides of 20 and 160 cd/m2 for each photometric model with
      60-digit decimal arithmetic outside the code base
- [x] 2.2 Write `crates/seizurecheck-core/tests/flash/`: the glue from test generator frames to the
      `Analyzer`, and tests on both sides of the luminance limits, the count, the window edge at
      24 to 60 frames per second, the lookback at 10 to 120 frames per second, the area limit,
      the pacing allowances and the merge of fast flashes
- [x] 2.3 Add the colour encoding for SDR video to `seizurecheck-testgen`, with a test

## 3. Trace's test media

- [x] 3.1 Write `tests/flash/trace.rs`: every definition of the five sets against the verdict
      its list expects, with the list of expectations that are not met

## 4. The engine

- [x] 4.1 Add `analysis` and `flash` with a detection stage that finds nothing, and see the
      tests of groups 2 and 3 fail on every video that expects a fail
- [x] 4.2 Implement detection, counting and the flash area until
      `cargo test -p seizurecheck-core` passes
- [x] 4.3 Write `tests/flash/analyzer.rs` for what the `Analyzer` refuses, what a failure holds,
      which interpretations a result lists and how many stages run, and make it pass
- [x] 4.4 Write `tests/flash/result_digest.rs` and pin the three digests

## 5. Measurement and records

- [x] 5.1 Add the example `analysis_speed`, measure time per frame and peak memory, and measure
      the test run with and without optimisation of `seizurecheck-core` in the development profile
- [x] 5.2 Write the decision records on the lookback at low frame rates, on the run rings and on
      failures, and run `cargo xtask check-adr`

## 6. Documents

- [x] 6.1 Update `README.md`, the crate documentation, `docs/agents/rust-style.md` and
      `docs/architecture/analysis-model.md` to say what exists now, and check each against the
      code

## 7. Finish

- [x] 7.1 Run `ci/run` until it prints "All checks passed."

## Workflow follow-up

- Archive this change in the same pull request: `openspec archive add-luminance-flash-engine --yes`
- Run `ci/run` again after archiving
