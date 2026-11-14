# Decision review

## Does this change make a lasting decision?

Yes. The pattern model says when a short pattern raises a warning in words that hold for every
large pattern in its first 0.5 s, also one that stays. And the motion rule of ADR 0100 does not
give a turning pattern or a pan across unequal stripes the flowing class that record expects.

## Decision records of this change

- Added docs/adr/0116-a-short-pattern-is-one-that-left-before-its-time-on-screen.md: the
  warning for a short pattern needs the pattern pixels on screen to be 25% of the frame or less
  at the first frame after the span.
- Added docs/adr/0117-turning-patterns-and-pans-across-unequal-stripes-stay-partly-changing.md:
  the motion rule stays, and the two cases are known limits that fail.

## Records in force that this change relies on

- docs/adr/0012-regular-patterns-in-version-1.md: patterns are checked in version 1.
- docs/adr/0022-pattern-viewing-distance-default.md: 3.2 picture heights without a stated
  viewing condition.
- docs/adr/0032-tool-version-and-analysis-version-per-standard.md: the analysis versions go up.
- docs/adr/0053-integer-photometry-and-pixel-counts-for-identical-verdicts.md: integers after the
  band setup.
- docs/adr/0054-one-pass-core-with-rule-sets-as-data.md: the pattern rule as data and shared
  detectors.
- docs/adr/0060-json-report-is-a-versioned-contract-with-a-generated-schema.md: schema 1.3.
- docs/adr/0066-a-failure-is-an-unbroken-span-of-frames-over-the-area-limit.md: a pattern
  failure is an unbroken span.
- docs/adr/0093-four-rule-sets-judge-regular-patterns-with-itu-r-numbers-for-nhk-jba.md to
  docs/adr/0100-pattern-motion-classes-from-polarity-flips.md: the pattern model's decisions.
- docs/adr/0110-the-report-says-where-the-cores-result-is-incomplete.md: the command refuses
  what it cannot map.
