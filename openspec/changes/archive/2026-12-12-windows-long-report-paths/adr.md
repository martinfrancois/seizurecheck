# Decision review

## Does this change make a lasting decision?

No. ADR 0336's decision stands: the side file is created new with `tempfile` and moved onto the
destination with `persist`. The change corrects that record's sentence about what `persist` does
on Windows and gives it the verbatim paths it needs there, without changing the decision.

## Decision records of this change

None.

## Records in force that this change relies on

- `docs/adr/0336-the-report-is-written-to-a-new-temporary-file-beside-its-destination.md`: the side
  file, its creation and its move into place
- `docs/adr/0107-a-run-that-does-not-finish-its-check-exits-with-2-and-writes-no-report.md`: a run
  without a verdict leaves no report, narrowed by ADR 0336
