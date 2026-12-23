# Decision review

## Does this change make a lasting decision?

Yes. It decides which length the report gives for an animated image and how a time in a repeated pass
leads back to the file.

## Decision records of this change

- Added `docs/adr/0491-the-report-gives-the-length-of-an-animated-image-and-the-pass-of-each-time.md`.

## Records in force that this change relies on

- [ADR 0060](../../../../docs/adr/0060-json-report-is-a-versioned-contract-with-a-generated-schema.md)
  raises the major part of the schema version when a field changes its meaning.
- [ADR 0078](../../../../docs/adr/0078-animated-images-are-analysed-as-loops.md) analyses an animated image
  as a loop.
- [ADR 0224](../../../../docs/adr/0224-a-looping-image-shows-a-short-frame-delay-for-100-ms-as-browsers-do.md)
  says how long a frame with a short delay is shown.
- [ADR 0357](../../../../docs/adr/0357-breaking-changes-stay-allowed-until-1-0-0.md) allows the breaking
  change before version 1.0.0.
