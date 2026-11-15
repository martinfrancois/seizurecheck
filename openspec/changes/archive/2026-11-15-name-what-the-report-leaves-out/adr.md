# Decision review

## Does this change make a lasting decision?

Yes, one.

## Decision records of this change

- Added docs/adr/0159-the-report-names-moving-flashes-and-interlaced-fields-as-not-checked.md:
  which hazards the report names as not checked, why motion appears there as moving flashes and
  not as motion compensation, and why an interlaced file gets its own entry.

The two new interpretations need no record of their own: ADR 0044 decided the 9-frame reading, and ADR 0157, which supersedes it, keeps it
and ADR 0052 the 1/17 boundary. This change only lists them on the verdicts.

## Records in force that this change relies on

- docs/adr/0014-fill-gaps-with-named-interpretations.md
- docs/adr/0015-four-step-procedure-for-interpretations.md
- docs/adr/0032-tool-version-and-analysis-version-per-standard.md
- docs/adr/0157-a-pixels-last-direction-expires-after-the-counting-window.md
- docs/adr/0158-a-luminance-flash-failure-says-how-many-of-its-transitions-balance.md
- docs/adr/0052-itu-r-guideline-1-wording-decides-the-hdr-flash-boundary.md
- docs/adr/0060-json-report-is-a-versioned-contract-with-a-generated-schema.md
- docs/adr/0110-the-report-says-where-the-cores-result-is-incomplete.md
- docs/adr/0140-motion-stays-in-the-flash-count.md
- docs/adr/0156-a-shift-test-with-a-return-test-is-not-adopted-either.md
