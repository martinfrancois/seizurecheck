# Decision review

## Does this change make a lasting decision?

Yes. It decides what proves that an MXF track has one picture in each edit unit.

## Decision records of this change

- Added `docs/adr/0628-the-descriptor-of-an-mxf-track-states-its-frame-rate-where-ffmpeg-gives-none.md`. It narrows ADR 0368
  and ADR 0626.

## Records in force that this change relies on

- ADR 0482 has the rule for what counts in the descriptors.
- ADR 0364 has the rule that a file is measured as frames and as fields.
- ADR 0032 has the rule for the analysis versions.
