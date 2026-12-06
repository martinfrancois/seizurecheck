# Decision review

## Does this change make a lasting decision?

Yes, one.

## Decision records of this change

- Added docs/adr/0186-mpeg-video-gets-a-verdict-only-inside-a-set-seizurecheck-reads-itself.md:
  MPEG-1 and MPEG-2 video gets a verdict only when seizurecheck has read every start code, header and
  slice start itself and found each inside a stated set, with the reason for each element and
  each number, the `closed_gop` flag taken at its word as an interpretation, FFmpeg's `explode`
  as a second check, the wording of a refusal, and the layouts that lose their verdict.
- Narrowed docs/adr/0172-zero-stuffing-after-the-last-slice-of-an-mpeg-1-picture-is-left-out.md,
  docs/adr/0174-a-sequence-end-code-after-the-last-slice-of-a-picture-is-left-out.md and
  docs/adr/0185-every-mpeg-sequence-end-code-is-checked-and-a-sequence-header-keeps-its-values.md
  with a sentence under each title.

## Records in force that this change relies on

- docs/adr/0032-tool-version-and-analysis-version-per-standard.md
- docs/adr/0080-an-error-in-ffmpegs-log-ends-the-decoding.md
- docs/adr/0083-decoders-run-bit-exact-with-frame-threads.md
- docs/adr/0107-a-run-that-does-not-finish-its-check-exits-with-2-and-writes-no-report.md
- docs/adr/0165-a-failure-says-which-interpretations-it-rests-on.md
- docs/adr/0172-zero-stuffing-after-the-last-slice-of-an-mpeg-1-picture-is-left-out.md
- docs/adr/0174-a-sequence-end-code-after-the-last-slice-of-a-picture-is-left-out.md
- docs/adr/0185-every-mpeg-sequence-end-code-is-checked-and-a-sequence-header-keeps-its-values.md
