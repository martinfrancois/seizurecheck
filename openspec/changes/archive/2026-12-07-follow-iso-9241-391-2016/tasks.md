# Tasks

## 1. Tests first

- [x] 1.1 The ISO pattern failure expects clause 5.3 in `tests/pattern/rule_sets.rs`,
      `seizurecheck-cli/tests/findings.rs` and the Trace results file
- [x] 1.2 `tests/rule_set.rs`, `seizurecheck-cli/tests/cli.rs` and `tests/reports.rs` expect the
      name "ISO 9241-391:2016", the edition "first edition of 1 February 2016" and no provisional
      mark; the schema and the example report, which the report crate compares byte for byte,
      have no field for it

## 2. Implementation

- [x] 2.1 The rule set's name, edition, pattern clause and comments cite the 2016 text
- [x] 2.2 The printed interpretations cite 5.3, note 2 to 5.3 and 5.3 d)
- [x] 2.3 The `provisional` field goes from `RuleSet`, the report model, the schema, the mapping,
      the summary and the HTML notes
- [x] 2.4 Code comments cite the 2016 items and annexes
- [x] 2.5 The ISO digest of the Trace results, the smoke digest, the schema and the example report
      are pinned again, each checked to differ only by this change's words

## 3. Records and docs

- [x] 3.1 ADR 0351, the notes in ADR 0009, ADR 0016, ADR 0042, ADR 0048, ADR 0287, ADR 0333,
      ADR 0334 and ADR 0339, the row in ADR 0165, `docs/README.md`
- [x] 3.2 The digest moves to `docs/standards/iso-9241-391-2016.md`, with every link
- [x] 3.3 `CONTEXT.md`, the README and the docs that name the label or the draft's numbers
- [x] 3.4 `openspec validate follow-iso-9241-391-2016 --strict`

## Workflow follow-up

The change is archived in the same pull request. The report digests of the real footage are
recorded again with `cargo xtask real-footage --record`, and the full `ci/run` runs on the archived
tree before merge.
