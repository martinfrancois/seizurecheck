# Decision review

## Does this change make a lasting decision?

Yes, one.

## Decision records of this change

- docs/adr/0158-a-luminance-flash-failure-says-how-many-of-its-transitions-balance.md: what is
  counted, in which boxes, from which share a failure names the interpretation and why that share
  is no line between motion and flashing, why the failure does not rest on the interpretation,
  why red flashes get no numbers, why a failure with fewer transitions than a box has pixels
  gets none, and the five options that were not taken.

## Records in force that this change relies on

- docs/adr/0140-motion-stays-in-the-flash-count.md and
  docs/adr/0156-a-shift-test-with-a-return-test-is-not-adopted-either.md: motion stays in the
  count; the box of 128 pixels and the balance limit of 1/4 come from their measurements.
- docs/adr/0015-four-step-procedure-for-interpretations.md: step 4, a report says where an open
  reading affects a verdict.
- docs/adr/0007-definite-verdict-per-standard-and-version.md: what seizurecheck claims about a video,
  and that it never calls one safe.
- docs/adr/0049-flash-area-windows-scale-with-the-frame.md: sizes scale with the frame.
- docs/adr/0124-work-on-a-frame-runs-in-bands-of-16-rows.md: results of bands are combined in
  the order of the bands.
- docs/adr/0060-json-report-is-a-versioned-contract-with-a-generated-schema.md: an added field
  raises the minor number, to 2.2.
- docs/adr/0061-report-crate-has-its-own-input-model.md: the report checks its content.
- docs/adr/0114-the-summary-uses-the-words-of-the-html-report.md: the summary prints the words
  of the HTML report.
- docs/adr/0032-tool-version-and-analysis-version-per-standard.md: no verdict can change, so no
  analysis version goes up.
