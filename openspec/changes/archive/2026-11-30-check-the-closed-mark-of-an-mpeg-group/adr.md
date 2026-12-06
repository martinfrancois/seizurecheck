# Decision review

## Does this change make a lasting decision?

Yes. The `closed_gop` mark is checked through FFmpeg's motion vector export, not through a reader
of seizurecheck's own or a patch to FFmpeg, and a stream whose mark is false for a B picture the
decoder decodes before its second I or P picture is damaged.

## Decision records of this change

- Added docs/adr/0299-the-closed-mark-of-an-mpeg-group-is-checked-through-ffmpegs-motion-vectors.md:
  the check, the three ways weighed, and the measurements that chose one.
- Narrowed docs/adr/0186-mpeg-video-gets-a-verdict-only-inside-a-set-seizurecheck-reads-itself.md by
  ADR 0299: the mark is no longer taken at its word.

## Records in force that this change relies on

- docs/adr/0080-an-error-in-ffmpegs-log-ends-the-decoding.md
- docs/adr/0183-zero-stuffing-is-judged-by-the-order-the-pictures-are-shown-in.md
- docs/adr/0186-mpeg-video-gets-a-verdict-only-inside-a-set-seizurecheck-reads-itself.md
- docs/adr/0198-an-mpeg-recording-cut-out-of-a-longer-stream-is-analysed-between-its-cuts.md
- docs/adr/0200-the-decoder-runs-on-one-thread.md
