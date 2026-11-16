# Decision review

## Does this change make a lasting decision?

Yes, one.

## Decision records of this change

- Added docs/adr/0202-av1-is-decoded-in-strict-mode-and-other-codecs-can-hide-damage.md: AV1 is
  decoded in strict mode, and for every other codec the record says what finds damage in its
  coded data and how often. It narrows ADR 0080.

## Records in force that this change relies on

- docs/adr/0080-an-error-in-ffmpegs-log-ends-the-decoding.md
- docs/adr/0200-the-decoder-runs-on-one-thread.md
