# Decision review

## Does this change make a lasting decision?

Yes, one: which frame after a placed frame may take its decoding time too, and why no other
does.

## Decision records of this change

- Added docs/adr/0168-the-frame-after-a-placed-repeated-time-may-take-its-decoding-time-too.md:
  the frame after a placed repeat is placed one frame later when it stores the repeat's place or
  an earlier time and its decoding time is exactly there, and the frame after it confirms the
  place.
- Superseded docs/adr/0171-a-repeated-frame-time-shown-for-less-than-one-frame-is-placed-one-frame-on.md
  by docs/adr/0168-the-frame-after-a-placed-repeated-time-may-take-its-decoding-time-too.md

## Records in force that this change relies on

- docs/adr/0015-four-step-procedure-for-interpretations.md
- docs/adr/0032-tool-version-and-analysis-version-per-standard.md
- docs/adr/0107-a-run-that-does-not-finish-its-check-exits-with-2-and-writes-no-report.md
- docs/adr/0111-what-the-decoder-decided-is-an-interpretation-of-every-verdict.md
