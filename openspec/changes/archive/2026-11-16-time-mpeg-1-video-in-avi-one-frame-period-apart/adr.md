# Decision review

## Does this change make a lasting decision?

Yes, one.

## Decision records of this change

- Added docs/adr/0213-mpeg-1-video-in-an-avi-file-shows-each-frame-one-frame-period-after-the-one-before.md:
  the frames of MPEG-1 video in an AVI file start one frame period after the one before, at the
  rate of the sequence header, in place of the times FFmpeg makes up, and a file whose decoding
  times step by another length, or whose index lists other chunks than it stores, gets no
  verdict. It narrows ADR 0203.

## Records in force that this change relies on

- docs/adr/0015-four-step-procedure-for-interpretations.md
- docs/adr/0032-tool-version-and-analysis-version-per-standard.md
- docs/adr/0111-what-the-decoder-decided-is-an-interpretation-of-every-verdict.md
- docs/adr/0169-a-frame-time-that-does-not-rise-takes-its-decoding-time-one-frame-on.md
- docs/adr/0193-a-pass-names-its-limits-on-one-page-that-a-test-ties-to-the-code.md
- docs/adr/0203-an-mpeg-1-elementary-stream-shows-each-frame-one-frame-period-after-the-one-before.md
