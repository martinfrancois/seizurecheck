# Decision review

## Does this change make a lasting decision?

Yes, one.

## Decision records of this change

- Added docs/adr/0185-every-mpeg-sequence-end-code-is-checked-and-a-sequence-header-keeps-its-values.md:
  every sequence end code in an MPEG-1 or MPEG-2 stream is checked, the file is refused where the
  stream goes on after one FFmpeg reads past, and a sequence header or sequence extension may not
  change its values but the quantiser matrices, with the legal layouts this refuses and why no
  analysis version moves.
- Narrowed docs/adr/0174-a-sequence-end-code-after-the-last-slice-of-a-picture-is-left-out.md with
  one sentence under its title.

## Records in force that this change relies on

- docs/adr/0032-tool-version-and-analysis-version-per-standard.md
- docs/adr/0107-a-run-that-does-not-finish-its-check-exits-with-2-and-writes-no-report.md
- docs/adr/0172-zero-stuffing-after-the-last-slice-of-an-mpeg-1-picture-is-left-out.md
- docs/adr/0174-a-sequence-end-code-after-the-last-slice-of-a-picture-is-left-out.md
