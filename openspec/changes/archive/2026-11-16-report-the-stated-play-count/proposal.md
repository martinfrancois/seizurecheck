# Proposal

## Why

A GIF, an APNG or an animated WebP can state how often it plays. seizurecheck analyses every animated
image as a loop and does not read the count, so a report on an image that states "play once"
does not say that its verdict rests on a reload playing the image again.

Issue: [Decide what a stated play count of an animated image
means](https://github.com/martinfrancois/seizurecheck/issues/16).

## What Changes

- The decoder reads the play count of a GIF, an APNG and an animated WebP, the way browsers count
  plays, and reports it with the facts of the file.
- The interpretation that the image was analysed as a loop names the count, for example "states
  it plays once, and a reload plays it again".
- The analysis still loops every animated image: no verdict and no analysis version changes.
- The JSON schema stays at 2.5: the count is in the title of an interpretation every such report
  lists already.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: the facts of an animated image include the play count it states.
- `command-line`: the loop interpretation names the play count.

## Impact

- `crates/seizurecheck-decode/src/plays.rs`, `apng.rs`, `info.rs`, `video_file.rs`
- `crates/seizurecheck-cli/src/decoder.rs`
- ADR 0205, a note in ADR 0078, `CONTEXT.md`
