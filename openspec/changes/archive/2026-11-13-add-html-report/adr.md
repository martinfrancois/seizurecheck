# Decision review

## Does this change make a lasting decision?

Yes. It fixes how the HTML report is built and where its still frames come from, and it draws the
outline on still frames below the 7:1 of ADR 0028 for a reason that can't be read off the code.

## Decision records of this change

- Added docs/adr/0062-html-report-is-one-templated-file-with-stills-from-the-caller.md: a
  compile-time template that escapes by default, still frames passed in as pixels and embedded as
  PNG, charts as inline SVG, and no script.
- Added docs/adr/0063-still-frame-outline-is-a-white-and-a-black-stroke.md: the outline is a white
  and a black stroke, which guarantees about 4.58:1 against any pixel.

## Records in force that this change relies on

- docs/adr/0021-viewing-condition-default-with-override.md
- docs/adr/0022-pattern-viewing-distance-default.md
- docs/adr/0027-command-defaults-exit-codes-and-report.md
- docs/adr/0028-html-report-follows-the-owners-ui-standards.md
- docs/adr/0032-tool-version-and-analysis-version-per-standard.md
- docs/adr/0060-json-report-is-a-versioned-contract-with-a-generated-schema.md
- docs/adr/0061-report-crate-has-its-own-input-model.md
