# Decision review

## Does this change make a lasting decision?

Yes, one.

## Decision records of this change

- Added docs/adr/0169-a-frame-time-that-does-not-rise-takes-its-decoding-time-one-frame-on.md:
  which frame times that repeat or step back the decoder places and which stay refused, with the
  fixtures and what ffplay and mpv do with them. It supersedes
  docs/adr/0077-frame-times-are-exact-also-when-the-container-rounds-them.md, whose rule for
  stored times it keeps.

## Records in force that this change relies on

- docs/adr/0015-four-step-procedure-for-interpretations.md
- docs/adr/0032-tool-version-and-analysis-version-per-standard.md
- docs/adr/0080-an-error-in-ffmpegs-log-ends-the-decoding.md
- docs/adr/0107-a-run-that-does-not-finish-its-check-exits-with-2-and-writes-no-report.md
- docs/adr/0111-what-the-decoder-decided-is-an-interpretation-of-every-verdict.md
