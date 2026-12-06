# Proposal

## Why

seizurecheck analyses the chunks of an AVI file that FFmpeg reads from the file. From a pipe,
FFmpeg takes a chunk only if it is no longer than the size the header `RIFF` gives plus 8 bytes,
and searches a longer one byte by byte for chunks stored inside it. A pass on a file with such a
chunk then holds for pictures a player reading from a pipe does not show, also in a file
without an index, which the checks of ADR 0221 do not reach.

Issue:
[FFmpeg reading an AVI file from a pipe finds chunks inside a chunk longer than the RIFF size](https://github.com/martinfrancois/seizurecheck/issues/222).

## What Changes

- seizurecheck finds the list `movi` as FFmpeg does, walks the chunks of an AVI file stored from it
  on, with or without an index, and refuses the file where one is longer than the size the
  header `RIFF` gives plus 8 bytes, or where FFmpeg would search byte by byte at a point after
  which such a chunk still fits. A size of 0 sets no limit.
- The analysis versions stay: the change only refuses files.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: a new requirement covers the size the header `RIFF` gives an AVI file.

## Impact

`crates/seizurecheck-decode` (`avi_indexes.rs`), four fixtures and their digests, ADR 0223, and the
page of what a pass does not cover.
