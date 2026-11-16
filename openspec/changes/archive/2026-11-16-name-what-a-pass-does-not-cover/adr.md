# Decision review

## Does this change make a lasting decision?

Yes. The limits of a pass are listed on one page that every report points to, and a test ties
the page to the code's classes of interpretations and to the not-checked list. The JSON report
names the page by its path, not by an address.

## Decision records of this change

- Added docs/adr/0193-a-pass-names-its-limits-on-one-page-that-a-test-ties-to-the-code.md: one
  page of what a pass does not cover, linked from every report, held to the code by a test, with
  a row per open issue on that side.

## Records in force that this change relies on

- docs/adr/0007-definite-verdict-per-standard-and-version.md
- docs/adr/0060-json-report-is-a-versioned-contract-with-a-generated-schema.md
- docs/adr/0138-every-release-archive-checks-a-generated-video-against-a-pinned-digest.md
- docs/adr/0159-the-report-names-moving-flashes-and-interlaced-fields-as-not-checked.md
- docs/adr/0161-a-release-links-the-decision-records-at-its-tag.md
- docs/adr/0165-a-failure-says-which-interpretations-it-rests-on.md
