# Decision review

## Does this change make a lasting decision?

Yes, one.

## Decision records of this change

- Added docs/adr/0234-a-complete-flv-file-whose-metadata-ffmpeg-cannot-read-gets-a-verdict.md:
  an FLV file whose metadata holds a string too long for FFmpeg's reader gets a verdict where the
  metadata reads whole and states the size of the file; an FLV file of FFmpeg's writer to a pipe
  with a keyframe index and a NUT file without an index stay refused.

## Records in force that this change relies on

- docs/adr/0080-an-error-in-ffmpegs-log-ends-the-decoding.md
- docs/adr/0222-a-container-that-states-its-length-refuses-a-file-that-falls-short-of-it.md
