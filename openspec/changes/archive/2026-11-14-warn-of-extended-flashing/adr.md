# Decision review

## Does this change make a lasting decision?

Yes, two.

## Decision records of this change

- Added docs/adr/0149-extended-flashing-is-timed-on-whole-frames.md: a frame lasts until the next,
  a span is the five seconds that end where a frame begins, a video shorter than five seconds draws
  no warning, overlapping spans make one warning, and a time range reads the span before it.
- Added docs/adr/0150-a-warning-is-a-risk-the-text-names-without-a-limit-or-a-finding-the-check-cannot-judge.md:
  which conditions give a warning; near misses and a low frame rate give none.

## Records in force that this change relies on

- docs/adr/0035-extended-flashing-is-a-warning.md
- docs/adr/0051-extended-flashing-warning-at-four-runs-for-80-percent-of-five-seconds.md
- docs/adr/0032-tool-version-and-analysis-version-per-standard.md
- docs/adr/0153-a-time-range-is-analysed-with-margins-the-rule-sets-set.md
