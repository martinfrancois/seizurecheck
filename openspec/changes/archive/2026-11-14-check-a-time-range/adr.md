# Decision review

## Does this change make a lasting decision?

Yes. It fixes how much of a file the analysis reads around a time range, the options and their
spelling, a breaking step of the JSON schema, and how the real-footage check is run.

## Decision records of this change

- Added docs/adr/0153-a-time-range-is-analysed-with-margins-the-rule-sets-set.md: the margins
  come from the rule sets' intervals, frames before the margin are skipped, and findings are cut
  at the range.
- Added docs/adr/0154-the-command-checks-a-time-range-given-with-from-and-to.md: `--from` and
  `--to` with exact times, the cases with exit code 2, the wording of each output, and schema 2.0.
- Added docs/adr/0155-the-real-footage-check-reads-time-ranges-side-by-side.md: time ranges per
  long file in the list, results recorded per range, `--whole-file` for releases, and `--jobs`
  with files larger than 1080p alone.

## Records in force that this change relies on

- docs/adr/0007-definite-verdict-per-standard-and-version.md: one verdict per rule set, now for
  the range checked.
- docs/adr/0060-json-report-is-a-versioned-contract-with-a-generated-schema.md: a changed type is
  a major step.
- docs/adr/0078-animated-images-are-analysed-as-loops.md: an animated image ends after its loop
  tail, which is where a range must end.
- docs/adr/0106-the-command-takes-one-file-and-options-for-rule-sets-viewing-and-reports.md: the
  conventions of the options.
- docs/adr/0107-a-run-that-does-not-finish-its-check-exits-with-2-and-writes-no-report.md: every
  run without a verdict exits with 2 and writes no report.
- docs/adr/0130-real-footage-is-downloaded-by-digest-and-its-verdicts-are-pinned.md: the list,
  the cache and the pinned results.
