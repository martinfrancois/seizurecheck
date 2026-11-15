# Decision review

## Does this change make a lasting decision?

Yes, one.

## Decision records of this change

- Added docs/adr/0172-zero-stuffing-after-the-last-slice-of-an-mpeg-1-picture-is-left-out.md:
  zero bytes after the last slice of an MPEG-1 picture are left out before FFmpeg reads the
  packet where the groups of pictures show that no picture is missing, with what stays
  unproven and the options not taken.

## Records in force that this change relies on

- docs/adr/0032-tool-version-and-analysis-version-per-standard.md
- docs/adr/0080-an-error-in-ffmpegs-log-ends-the-decoding.md
- docs/adr/0107-a-run-that-does-not-finish-its-check-exits-with-2-and-writes-no-report.md
