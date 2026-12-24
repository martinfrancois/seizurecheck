# Decision review

## Does this change make a lasting decision?

Yes, one.

## Decision records of this change

- Added `docs/adr/0610-an-h264-stream-of-which-ffmpeg-drops-a-picture-gets-no-verdict.md`.

## Records in force that this change relies on

- [ADR 0443](../../../../docs/adr/0443-an-h264-or-hevc-recording-that-starts-inside-a-stream-is-analysed-from-its-first-random-access-picture.md):
  which pictures are left out at the start of a recording. This change narrows it.
- [ADR 0484](../../../../docs/adr/0484-pictures-ffmpeg-drops-where-an-hevc-sequence-starts-are-counted.md):
  pictures dropped in HEVC are counted. This change leaves it as it is.
