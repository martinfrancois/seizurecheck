# Decision review

## Does this change make a lasting decision?

Yes, two.

## Decision records of this change

- docs/adr/0147-the-command-offers-every-rule-set-and-a-failure-names-its-limit.md: the command
  offers all six rule sets; a failure names the limit it breaks with what that limit needs, a
  warning carries its area, a count limit has an effect, and overlapping failures split the count
  stretches. It supersedes ADR 0088.
- docs/adr/0148-the-mapping-matches-the-cores-enums-without-a-wildcard-arm.md: the core's enums
  that the mapping matches are no longer `#[non_exhaustive]`, so the mapping names every variant
  and a new one stops the build. It replaces the bullet of ADR 0110 on the wildcard arm.

## Records in force that this change relies on

- docs/adr/0060-json-report-is-a-versioned-contract-with-a-generated-schema.md: added fields
  raise the minor number, to 2.1 after the time range took 2.0.
- docs/adr/0061-report-crate-has-its-own-input-model.md: the report checks its content.
- docs/adr/0087-a-failure-names-the-limit-it-breaks-and-a-pass-through-a-tier-is-a-warning.md:
  what the core gives for a tier and for scene changes.
- docs/adr/0107-a-run-that-does-not-finish-its-check-exits-with-2-and-writes-no-report.md: a
  mapping mistake still gives exit code 2.
- docs/adr/0110-the-report-says-where-the-cores-result-is-incomplete.md: the count stretches
  are the failures until the core gives the count over the whole video.
- docs/adr/0114-the-summary-uses-the-words-of-the-html-report.md: the summary prints the words
  of the HTML report.
