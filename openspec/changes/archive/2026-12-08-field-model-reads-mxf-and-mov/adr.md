# Decision review

## Does this change make a lasting decision?

Yes. It decides which containers the field model reads the timing of, that the decoder's flag
gives the field order there, and that a refusal names its condition.

## Decision records of this change

- Added docs/adr/0368-the-field-model-reads-the-clock-of-mxf-mp4-and-mov-files.md. It narrows
  [ADR 0264](../../../../docs/adr/0264-interlaced-presentation-is-an-explicit-spatial-bob-assumption.md).

## Records in force that this change relies on

- docs/adr/0264-interlaced-presentation-is-an-explicit-spatial-bob-assumption.md: the model and
  its conditions.
- docs/adr/0364-an-interlaced-file-is-measured-as-frames-and-as-fields.md: the frames and the
  fields are both measured, so admitting a file can add failures and remove none.
