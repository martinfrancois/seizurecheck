# Decision review

## Does this change make a lasting decision?

Yes, two. A flash measured on the luminance of a region is not adopted, in any of four forms. And
the motion note says that a failure from motion alone may be a false alarm, which narrows two
earlier records.

## Decision records of this change

- Added docs/adr/0288-a-flash-measured-on-a-region-is-not-adopted.md: the count stays per pixel,
  with the measurements of the four forms and the scene each one gets wrong.
- Added docs/adr/0289-the-motion-note-says-that-a-failure-from-motion-alone-may-be-a-false-alarm.md:
  the words of the note and of the summary's line name both outcomes.
- Narrowed docs/adr/0158-a-luminance-flash-failure-says-how-many-of-its-transitions-balance.md by
  ADR 0289: the words of the motion note and of the summary's line.
- Narrowed docs/adr/0166-report-sentences-name-an-interpretation-by-its-reading.md by ADR 0289:
  the words of the motion note.

## Records in force that this change relies on

- docs/adr/0015-four-step-procedure-for-interpretations.md
- docs/adr/0045-flash-area-is-the-pixels-that-each-exceed-the-limit.md
- docs/adr/0060-json-report-is-a-versioned-contract-with-a-generated-schema.md
- docs/adr/0140-motion-stays-in-the-flash-count.md
- docs/adr/0158-a-luminance-flash-failure-says-how-many-of-its-transitions-balance.md
- docs/adr/0166-report-sentences-name-an-interpretation-by-its-reading.md
- docs/adr/0178-one-shift-for-the-whole-picture-is-not-adopted-either.md
