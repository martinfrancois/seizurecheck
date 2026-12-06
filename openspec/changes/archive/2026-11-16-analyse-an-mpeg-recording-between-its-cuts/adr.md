# Decision review

## Does this change make a lasting decision?

Yes, one.

## Decision records of this change

- Added docs/adr/0198-an-mpeg-recording-cut-out-of-a-longer-stream-is-analysed-between-its-cuts.md:
  where the analysis of a cut recording starts and stops, why the start is a sequence header,
  what the zero bytes of the last packet mean, which messages of FFmpeg pass while such a file
  opens, and what the report says.
- Narrowed docs/adr/0080-an-error-in-ffmpegs-log-ends-the-decoding.md,
  docs/adr/0183-zero-stuffing-is-judged-by-the-order-the-pictures-are-shown-in.md and
  docs/adr/0186-mpeg-video-gets-a-verdict-only-inside-a-set-seizurecheck-reads-itself.md, with a
  sentence under each title.

## Records in force that this change relies on

- docs/adr/0032-tool-version-and-analysis-version-per-standard.md
- docs/adr/0080-an-error-in-ffmpegs-log-ends-the-decoding.md
- docs/adr/0165-a-failure-says-which-interpretations-it-rests-on.md
- docs/adr/0183-zero-stuffing-is-judged-by-the-order-the-pictures-are-shown-in.md
- docs/adr/0186-mpeg-video-gets-a-verdict-only-inside-a-set-seizurecheck-reads-itself.md
- docs/adr/0193-a-pass-names-its-limits-on-one-page-that-a-test-ties-to-the-code.md
