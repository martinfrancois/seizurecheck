# Decision review

## Does this change make a lasting decision?

Yes, one.

## Decision records of this change

- Added docs/adr/0183-zero-stuffing-is-judged-by-the-order-the-pictures-are-shown-in.md: zero
  bytes after the last slice of an MPEG-1 or MPEG-2 picture stay in the packet and count as
  stuffing where the pictures shown around them are numbered without a gap, with the rule for
  the end of a group, the error detection FFmpeg runs with, the limit of 4 bytes, and what the
  proof does not see.
- Superseded docs/adr/0172-zero-stuffing-after-the-last-slice-of-an-mpeg-1-picture-is-left-out.md
  and narrowed docs/adr/0174-a-sequence-end-code-after-the-last-slice-of-a-picture-is-left-out.md
  and docs/adr/0186-mpeg-video-gets-a-verdict-only-inside-a-set-seizurecheck-reads-itself.md, with a
  sentence under each title.

## Records in force that this change relies on

- docs/adr/0032-tool-version-and-analysis-version-per-standard.md
- docs/adr/0080-an-error-in-ffmpegs-log-ends-the-decoding.md
- docs/adr/0165-a-failure-says-which-interpretations-it-rests-on.md
- docs/adr/0174-a-sequence-end-code-after-the-last-slice-of-a-picture-is-left-out.md
- docs/adr/0186-mpeg-video-gets-a-verdict-only-inside-a-set-seizurecheck-reads-itself.md
