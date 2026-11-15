# Decision review

## Does this change make a lasting decision?

Yes, one.

## Decision records of this change

- Added docs/adr/0171-a-repeated-frame-time-shown-for-less-than-one-frame-is-placed-one-frame-on.md:
  a repeated frame time whose decoding time is after the frame before and less than one frame
  after it is placed one frame on, with the players' measured times and the options not taken. It
  supersedes docs/adr/0169-a-frame-time-that-does-not-rise-takes-its-decoding-time-one-frame-on.md,
  whose rule it keeps.

## Records in force that this change relies on

- docs/adr/0015-four-step-procedure-for-interpretations.md
- docs/adr/0032-tool-version-and-analysis-version-per-standard.md
- docs/adr/0080-an-error-in-ffmpegs-log-ends-the-decoding.md
- docs/adr/0107-a-run-that-does-not-finish-its-check-exits-with-2-and-writes-no-report.md
- docs/adr/0111-what-the-decoder-decided-is-an-interpretation-of-every-verdict.md
