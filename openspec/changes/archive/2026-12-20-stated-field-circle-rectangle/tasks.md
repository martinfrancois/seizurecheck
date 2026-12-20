# Tasks

## 1. Tests first

- [x] 1.1 `crates/seizurecheck-core/tests/flash/stated_viewing.rs`: the column and band boundaries
      of WCAG and Trace on a stated screen and by default, the other windows of a result, the
      interpretation
- [x] 1.2 `crates/seizurecheck-core/tests/rule_set.rs`: the fields of the two rule sets

## 2. Implementation

- [x] 2.1 The fields `TEN_DEGREE_CIRCLE_STANDING` and `TEN_DEGREE_CIRCLE_LYING` and
      `Region::Window::also_stated`; verified by 1.2
- [x] 2.2 The joined states of the other windows, their admission, counting stages and red cohorts,
      and the join of failures across windows; verified by 1.1
- [x] 2.3 `RuleSetResult::other_windows` and the command's mapping of a failure's area; verified by
      1.1 and the command's tests
- [x] 2.4 The interpretation `ten-degree-field-also-as-tall-as-the-circle` and the analysis versions;
      verified by `tests/rule_set.rs` and the result digests

## 3. Records and docs

- [x] 3.1 ADR 0445, the notes in ADR 0367 and ADR 0070, the row in ADR 0165, `docs/README.md`;
      verified by `cargo xtask check-adr`
- [x] 3.2 `CONTEXT.md` and `docs/what-a-pass-does-not-cover.md`

## 4. Review fixes

- [x] 4.1 A join of two fields takes the focus that holds more pixels, and a window only with its
      region; a failure with no window keeps the larger area; the second red test still orders
      the counts; verified by the unit test in `analysis/join.rs` and
      `tests/flash/red_primaries.rs`
- [x] 4.2 `other_windows` in the JSON report, `schema_version` 1.1, the HTML words; verified by
      the report's JSON, HTML and schema tests

## Workflow follow-up

- The change is archived in the same pull request.
