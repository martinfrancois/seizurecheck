# Decision review

## Does this change make a lasting decision?

Yes, one.

## Decision records of this change

- Added docs/adr/0212-the-crop-a-stream-states-is-applied-exactly.md: FFmpeg applies the crop a
  video stream states exactly, also a left crop that does not keep the planes aligned.
- Narrowed docs/adr/0081-rotation-and-pixel-shape-are-reported-not-applied.md by ADR 0212.

## Records in force that this change relies on

- docs/adr/0081-rotation-and-pixel-shape-are-reported-not-applied.md
- docs/adr/0204-a-file-whose-container-states-a-crop-gets-no-verdict.md
