## Why

The check of [ADR 0304](../../../../docs/adr/0304-a-gif-without-its-trailer-and-an-animated-png-without-its-iend-chunk-are-refused-as-cut.md)
took an APNG file as whole as soon as it read the type of the `IEND` chunk. An APNG file cut
inside the CRC of that chunk therefore got a verdict, although FFmpeg 9.0.2 logs nothing
for it and the file is cut. Review of pull request 326 also found two promises of the
requirement that the decoder does not keep: bytes after a GIF's trailer can change the times of
its frames, since a GIF with an image without an extension then keeps the times FFmpeg reads, as
ADR 0227 says, and a complete APNG file whose `acTL` chunk lies past FFmpeg's
probe gets no verdict, as a still image or for another reason seizurecheck finds in that picture
first ([issue 329](https://github.com/martinfrancois/seizurecheck/issues/329)).

Refs: [issue 13](https://github.com/martinfrancois/seizurecheck/issues/13).

## What Changes

- An APNG file whose `IEND` chunk lacks the CRC of an `IEND` chunk, or states data, is refused
  as damaged, as one without the chunk is. A chunk named `IEND` that states data has a damaged length or
  type; after the first `fcTL` chunk FFmpeg stops at it.
- The requirement says that bytes after the mark do not make the file count as cut, where it said
  that they change nothing, and its complete-file scenario covers an APNG file only where FFmpeg
  opens it as an animation.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: an APNG file cut inside its `IEND` chunk is refused as damaged when it is decoded
  to its end; a run with `--to` is refused for it only where its decoding reaches the end of
  the file, as ADR 0154 says.

## Impact

`crates/seizurecheck-decode/src/apng.rs`, three new decoder fixtures made from
`apng-frames-of-two-chunks.apng`, a command test, ADR 0304 and the limits page. No analysis rule,
analysis version or reference verdict changes.
