# Tasks

## 1. Tests first

- [x] 1.1 `crates/seizurecheck-core/tests/rule_set.rs`: the interpretations that are a stricter
      side, and the ADR 0165 table read with the interpretation the analysis adds
- [x] 1.2 `crates/seizurecheck-report/tests/html.rs`: the words, the cases that name nothing, and
      the sentence under both verdicts of the HTML report
- [x] 1.3 `crates/seizurecheck-cli/tests/findings.rs`: the summary and the HTML report of a fail
      that rests on the stricter side, of a failure that remains, and of a flash that moves beside
      the failure

## 2. Implementation

- [x] 2.1 `LenientReading::takes_the_stricter_side` and `RuleSet::takes_the_stricter_side`
- [x] 2.2 The report's field, `RuleSetResult::stricter_sides_in_words`, the view and the template
- [x] 2.3 `RuleSetResult::moving_flashes_elsewhere` in the core and the report
- [x] 2.4 The summary row and the mapping of each interpretation

## 3. Records

- [x] 3.1 ADR 0453, its notes in ADR 0165, ADR 0355 and ADR 0362, the ADR 0165 table row for
      `leading-edge-spacing-on-synchronized-red`, `docs/README.md`, `CONTEXT.md` and
      `docs/reading-the-output.md`
