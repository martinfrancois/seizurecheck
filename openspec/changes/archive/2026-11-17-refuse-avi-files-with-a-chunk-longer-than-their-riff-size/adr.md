# Decision review

## Does this change make a lasting decision?

Yes, one.

## Decision records of this change

- Added docs/adr/0223-an-avi-file-gets-a-verdict-only-where-ffmpeg-reads-its-chunks-alike-from-a-pipe.md:
  an AVI file gets no verdict where a stored chunk is longer than the size its header `RIFF`
  gives plus 8 bytes, or where FFmpeg would search byte by byte at a point after which such a
  chunk still fits, unless that size is 0.

## Records in force that this change relies on

- docs/adr/0015-four-step-procedure-for-interpretations.md
- docs/adr/0032-tool-version-and-analysis-version-per-standard.md
- docs/adr/0169-a-frame-time-that-does-not-rise-takes-its-decoding-time-one-frame-on.md
- docs/adr/0193-a-pass-names-its-limits-on-one-page-that-a-test-ties-to-the-code.md
- docs/adr/0221-an-avi-file-gets-a-verdict-only-where-its-indexes-agree-with-ffmpeg.md
