# Decision review

## Does this change make a lasting decision?

Yes, one.

## Decision records of this change

- Added docs/adr/0200-the-decoder-runs-on-one-thread.md: the decoder runs on one thread, so that
  a file gets the same outcome in every run and on any number of processors. It narrows ADR 0083
  (no frame threads), ADR 0125 (the decoder runs on the command's decoding thread alone) and ADR
  0196 (a Theora header among the packets of the frames is refused as not read).

## Records in force that this change relies on

- docs/adr/0080-an-error-in-ffmpegs-log-ends-the-decoding.md
- docs/adr/0197-a-stream-gets-a-verdict-on-its-alternative-transfer-function-only-where-every-part-carries-it.md
