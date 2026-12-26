# Decision review

## Does this change make a lasting decision?

Yes. It decides that a wrong order of the pictures takes the verdict away.

## Decision records of this change

- Added `docs/adr/0616-an-hevc-stream-whose-pictures-ffmpeg-returns-out-of-order-gets-no-verdict.md`.

## Records in force that this change relies on

- ADR 0484 numbers the packets, so that each frame leads back to its picture.
- ADR 0610 refuses an H.264 stream whose pictures FFmpeg drops or misplaces.
