## Why

The ISO 9241-391 rule set was built from the 2014 draft, so every ISO verdict carried the label
"provisional", and the report cites the draft's clause numbers. The published text,
ISO 9241-391:2016, has now been read in full and compared with the rule set: every number and
comparison word that decides a verdict is the same; the numbering changed, and the new notes add
no limit. A pattern
failure names clause 5.3.1, which the 2016 text does not have. ADR 0009 said the label can come
off once the rule set is checked against the 2016 edition.

## What Changes

- The rule set is named "ISO 9241-391:2016", edition "first edition of 1 February 2016". The
  command-line name `iso-9241-391` stays.
- A pattern failure under ISO names clause 5.3. The printed interpretations cite 5.3, note 2 to 5.3
  and 5.3 d).
- **BREAKING** The `provisional` field goes from the rule set, the analysis result, the JSON report
  and its schema. The HTML report loses its provisional note, and the summary line no longer ends with
  ", provisional".
- Specs, code comments and docs cite the 2016 items and annexes: 5.2.1 a) to c), 5.2.3 a) to c),
  Annex D for viewing distances, Annex E for saturated red, Annex F for the luminance table.
- No limit, measurement or verdict changes, and every analysis version stays 1. The digests that
  hold the clause or the rule set's name are pinned again.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `iso-9241-391`: the requirements cite ISO 9241-391:2016; the provisional requirement becomes
  one that names the 2016 edition.
- `report`: no entry carries a provisional mark; a recommendation cites 5.3.
- `command-line`: the summary line has no provisional mark.
- `flash-analysis`: a result holds no provisional flag; extended flashing cites the 2016 text.
- `pattern-analysis`: ISO is no longer called provisional.
- `photometry`: the saturated red cites Annex E of the 2016 text.
- `itu-r-bt1702`, `ofcom-annex-1`, `wcag-2-3-1`, `nhk-jba-guideline`: their requirements stop
  saying that their verdicts are not provisional.

## Impact

`crates/seizurecheck-core/src/rule_set/iso_9241_391.rs`, `rule_set.rs`, `interpretation.rs` and
the other rule sets; `crates/seizurecheck-report/src/model.rs`, `html/view.rs` and the schema;
`crates/seizurecheck-cli/src/summary.rs` and `mapping.rs`; the tests that pin the name, the clause
and the label; the ISO digest in `crates/seizurecheck-core/tests/flash/result_digest.rs`, the Trace
results file, the smoke digest in `xtask/src/smoke.rs` and the report digests of the real footage;
ADR 0351 with notes in ADR 0009, ADR 0016, ADR 0042, ADR 0048, ADR 0287, ADR 0333, ADR 0334 and
ADR 0339; the digest moves to
`docs/standards/iso-9241-391-2016.md`; `CONTEXT.md`, the README and the docs that name the label.
