# Decision review

## Does this change make a lasting decision?

Yes. It fixes how the JSON report is described and versioned, and what the report crate takes as
input. Neither choice can be read off the code alone, and the obvious cleanup of either would undo
it.

## Decision records of this change

- Added docs/adr/0060-json-report-is-a-versioned-contract-with-a-generated-schema.md: the JSON
  Schema is generated from the types and checked in, `schema_version` is `MAJOR.MINOR`, and the
  record says what counts as a breaking change.
- Added docs/adr/0061-report-crate-has-its-own-input-model.md: the report takes a model of its
  own, refuses contradictions, and writes times as exact fractions with seconds beside them.

## Records in force that this change relies on

- docs/adr/0007-definite-verdict-per-standard-and-version.md
- docs/adr/0014-fill-gaps-with-named-interpretations.md
- docs/adr/0021-viewing-condition-default-with-override.md
- docs/adr/0022-pattern-viewing-distance-default.md
- docs/adr/0027-command-defaults-exit-codes-and-report.md
- docs/adr/0032-tool-version-and-analysis-version-per-standard.md
- docs/adr/0035-extended-flashing-is-a-warning.md
- docs/adr/0050-nhk-jba-limits-in-candela-with-a-relaxed-tier-and-scene-changes.md
- docs/adr/0054-one-pass-core-with-rule-sets-as-data.md
