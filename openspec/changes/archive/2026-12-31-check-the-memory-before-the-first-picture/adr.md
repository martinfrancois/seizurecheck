# Decision review

## Does this change make a lasting decision?

Yes. It decides that a picture too large for the memory is refused before FFmpeg decodes it.

## Decision records of this change

- Added `docs/adr/0737-a-picture-too-large-for-the-memory-is-refused-before-ffmpeg-decodes-it.md`, which narrows ADR 0337.

## Records in force that this change relies on

- ADR 0337 and ADR 0572 hold the estimates and the comparison.
- ADR 0521 gives too little memory exit code 3.
- ADR 0563 enlarges pictures of another size to the largest picture of the video.
