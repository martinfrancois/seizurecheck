# Decision review

## Does this change make a lasting decision?

Yes, one.

## Decision records of this change

- Added docs/adr/0222-a-container-that-states-its-length-refuses-a-file-that-falls-short-of-it.md:
  an AVI, IVF, FLV, ASF, Ogg or NUT file that falls short of the length its container states is
  refused as damaged, and one whose writer left the length out gets the note of ADR 0217.

## Records in force that this change relies on

- docs/adr/0060-json-report-is-a-versioned-contract-with-a-generated-schema.md
- docs/adr/0080-an-error-in-ffmpegs-log-ends-the-decoding.md
- docs/adr/0217-a-cut-at-a-frame-boundary-of-a-stream-that-states-no-length-is-named.md
