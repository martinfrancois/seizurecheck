# Proposal

## Why

The HTML report shows a warning's area the way it shows a failure's: "100% of the frame (the
limit is 25%; more than 25% fails)". Under a warning that reads as a failure, though a warning
changes no verdict ([ADR 0007](../../../../docs/adr/0007-definite-verdict-per-standard-and-version.md)).
For extended flashing it also misnames the area. A frame is near the limit when its pixels with
four or more runs in the last second cover more than the area limit (`CONTEXT.md`), and the area
shown is the share of the frame near the limit, not an area that broke a limit.

The report links each interpretation and evidence note to its decision record on `main`. A report
is kept and passed on, and `main` moves, so a link from an old report can show a record that a
later change superseded.

## What Changes

- A warning's area reads "Area: 100% of the frame (the area limit is 25%)", without "more than
  25% fails".
- The area of an extended-flashing warning reads "Area near the limit: ...".
- A failure's area keeps its wording.
- A release archive links the decision records at its release tag `v<version>`. Every other
  build links `main`.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `report`: the warning's area in words, and where the decision-record links point.

## Impact

- `seizurecheck-report`: `crates/seizurecheck-report/src/html/view.rs` and the checked-in example
  report.
- `xtask`: `cargo xtask dist` sets `SEIZURECHECK_RECORDS_AT` when it builds the program.
- No JSON field, schema version, verdict or analysis version changes.
