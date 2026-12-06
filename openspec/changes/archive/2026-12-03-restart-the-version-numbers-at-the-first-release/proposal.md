## Why

The report's `schema_version` stood at 2.9, the analysis versions at 37 for ITU-R, Ofcom and
ISO, 36 for NHK/JBA, 18 for WCAG and 14 for the Trace proposal, and the release results format at
2, though no release, tag or report outside the repository carries any of them. The first public
report would point to versions no user can see. The tool is renamed to seizurecheck in the same
change (issue 391), the last broad change before the first release.

## What Changes

- `schema_version` becomes 1.0, every rule set's analysis version 1 and the release results
  format 1.
- The schema's field descriptions no longer say in which earlier schema version a field was
  added.
- The rule-set specs no longer list what earlier analysis versions covered, and the report spec's
  scenarios name schema 1.0.
- The recorded real-footage results take analysis version 1 and their new report digests; no
  verdict changes.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `report`: the written `schema_version` is 1.0 and stays 1.0 until the first release, and two
  requirements no longer name an earlier schema version.
- `flash-analysis`: a changed Trace digest is pinned with the analysis version that ADR 0032 and
  ADR 0329 give.
- `itu-r-bt1702`, `ofcom-annex-1`, `iso-9241-391`, `nhk-jba-guideline`, `wcag-2-3-1`,
  `trace-2024-proposal`: what earlier analysis versions covered goes, and the numbers stay at 1
  until the first release.

## Impact

`crates/seizurecheck-core/src/rule_set/*.rs`, `tests/rule_set.rs` and the version column of
`tests/flash/result_digest.rs`; `crates/seizurecheck-report/src/model.rs`, the generated schema and
the example reports; `xtask/src/results.rs` and `xtask/src/smoke.rs`; the recorded real-footage
results; ADR 0329 with notes in ADR 0032, ADR 0060 and ADR 0238; `docs/releasing.md`;
`docs/agents/default-workflow.md`. The Trace digests stay
the same.
