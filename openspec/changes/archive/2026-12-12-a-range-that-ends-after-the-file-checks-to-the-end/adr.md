# Decision review

## Does this change make a lasting decision?

Yes. It decides that a time range that ends after the end of the file checks to the end instead
of giving no verdict, which narrows ADR 0154. The issue says the record must narrow it, because
the old record does not say why such a range counts as one the file does not have.

## Decision records of this change

- Added docs/adr/0409-a-range-that-ends-after-the-file-checks-to-the-end.md: a `--to` after the
  end checks to the end and every output states the end of the file, while a `--from` at or after
  the end still gives no verdict. It narrows
  [ADR 0154](../../../../docs/adr/0154-the-command-checks-a-time-range-given-with-from-and-to.md).

## Records in force that this change relies on

- docs/adr/0154-the-command-checks-a-time-range-given-with-from-and-to.md: the options, the
  summary's range sentence and the JSON `time_range`.
- docs/adr/0107-a-run-that-does-not-finish-its-check-exits-with-2-and-writes-no-report.md: a run
  without a verdict exits with 2 and writes no report.
- docs/adr/0357-breaking-changes-stay-allowed-until-1-0-0.md: the behaviour changes before 1.0.0
  without a compatibility alias.
