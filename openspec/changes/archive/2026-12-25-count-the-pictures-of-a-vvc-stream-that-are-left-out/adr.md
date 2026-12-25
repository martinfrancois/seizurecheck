# Decision review

## Does this change make a lasting decision?

Yes. It decides which pictures of a VVC stream count as left out, and that the marked ones count too.

## Decision records of this change

- Added `docs/adr/0625-the-pictures-of-a-vvc-stream-that-ffmpeg-does-not-return-are-counted.md`.

## Records in force that this change relies on

- ADR 0484 follows each packet to its frame.
- ADR 0620 finds where a sequence of a VVC stream starts.
- ADR 0443 gives a recording that starts inside a stream a verdict and says what was left out.
