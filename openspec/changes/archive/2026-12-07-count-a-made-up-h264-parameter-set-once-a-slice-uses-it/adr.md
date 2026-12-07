# Decision review

## Does this change make a lasting decision?

Yes. It narrows when a sequence parameter set takes part in the comparison of colour descriptions,
and picks one of three ways to tell FFmpeg's made-up set from a real conflict.

## Decision records of this change

- Added docs/adr/0340-a-sequence-parameter-set-ffmpeg-made-up-counts-only-once-a-slice-uses-it.md:
  a set FFmpeg made up, known by its bytes, counts from the first slice that uses it.

## Records in force that this change relies on

- docs/adr/0192-a-stream-whose-parameter-sets-describe-the-colours-differently-is-not-read.md:
  the comparison this change narrows.
- docs/adr/0258-h264-picture-sets-retain-their-sequence-description.md: a picture parameter set
  keeps the sequence parameter set it was read with.
- docs/adr/0317-a-damaged-file-or-one-no-tool-writes-is-refused-with-its-reason.md: a file that a
  common tool wrote and finished without trouble gets a verdict.
