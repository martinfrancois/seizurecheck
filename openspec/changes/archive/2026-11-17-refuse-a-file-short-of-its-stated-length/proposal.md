# Proposal

## Why

AVI, IVF, FLV, ASF, Ogg and NUT files state how long the whole file is: an index and a frame
count, a file size, a count of data packets, a flag on the last page of the video stream, or an
index at the end. A file cut at a packet boundary falls short of that statement, yet it decoded
without an error and got verdicts for the frames it kept.

Issue: [Notice a stream without an index that ends
early](https://github.com/martinfrancois/seizurecheck/issues/13).

## What Changes

- The decoder reads each container's statement in a function of its own and refuses a file that
  falls short of it as damaged.
- An AVI, IVF, FLV or ASF file whose writer left the statement out, as one that writes to a pipe
  does, gets the note of ADR 0217, which now speaks of the file rather than its format.
- No verdict of a complete file, no analysis version and no schema version changes.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: a file short of its container's stated length is damaged, and a file whose writer
  left the length out gets the note.
- `report`: the note names the file, and covers those files too.

## Impact

- `crates/seizurecheck-decode/src/stated_length.rs`, `ffi/mod.rs`, `info.rs`
- `crates/seizurecheck-report/src/model.rs`, `html/view.rs` and the schema
- Fixtures `damaged-cut-at-a-frame-boundary.*`, `unstated-length-written-to-a-pipe.*` and
  `wmv2-small-packets.asf`
- ADR 0222, `CONTEXT.md`, `docs/reading-the-output.md`, `docs/what-a-pass-does-not-cover.md`
