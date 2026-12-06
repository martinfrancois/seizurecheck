## Why

A GIF file cut before its trailer, and an APNG file cut before its `IEND` chunk, got a verdict on
the frames up to the cut and no note, because FFmpeg reads both formats to the end of the file
without the mark. An APNG file cut between two data chunks of its last frame got a verdict on a
part of that frame. [Issue 13](https://github.com/martinfrancois/seizurecheck/issues/13) keeps these
two formats as the last cut files seizurecheck does not see.

## What Changes

- A GIF file whose blocks run to the end of the file without the trailer is refused as damaged.
- An APNG file whose chunks run to the end of the file without the `IEND` chunk is refused as
  damaged.
- Bytes after the trailer or the `IEND` chunk do not make the file count as cut. A GIF whose
  blocks stop at a byte that starts no block is left to FFmpeg's reading.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: a GIF or APNG file without the mark that ends it is refused as damaged.

## Impact

`crates/seizurecheck-decode/src/plays.rs`, `apng.rs` and `stated_length.rs`, new decoder fixtures cut
from a new and an existing one, and the documentation of cut files. No analysis rule, analysis
version or reference verdict changes.
