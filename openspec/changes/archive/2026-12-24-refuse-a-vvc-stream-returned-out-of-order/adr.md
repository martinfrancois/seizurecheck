# Decision review

## Does this change make a lasting decision?

Yes. It decides where the picture order counts of a VVC stream come from.

## Decision records of this change

- Added `docs/adr/0620-the-pictures-of-a-vvc-stream-are-held-against-the-order-counts-ffmpeg-logs.md`.

## Records in force that this change relies on

- ADR 0616 has the rule for the counts and the reasons for giving no verdict.
- ADR 0610 reads FFmpeg's log at the debug level.
- ADR 0200 has the decoder return each picture in the call that logs its count.
