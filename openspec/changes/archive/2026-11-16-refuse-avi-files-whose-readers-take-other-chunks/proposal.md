# Proposal

## Why

seizurecheck analyses the chunks of an AVI file that FFmpeg reads for the video. Another reader can
take other chunks of the same file, because an AVI file can list its chunks in `idx1` and in the
OpenDML index, and leaves open where the offsets of `idx1` count from. A pass then holds for
pictures a viewer of that reader never sees.

Issue:
[Readers can take other chunks of an AVI file for the video than FFmpeg does](https://github.com/martinfrancois/seizurecheck/issues/213).

## What Changes

- seizurecheck reads `idx1` and the OpenDML index of the video stream itself, as VLC reads them, and
  refuses an AVI file with a stream before the video that VLC leaves out, whose two indexes list
  different chunks for the stream, whose index, as VLC goes by it, gives a chunk another length
  than it stores, lists other chunks than FFmpeg's index or none of the video, in which VLC,
  reading on past that index, finds a chunk of the video, or whose chunks of the video in the
  order they are stored, as a reader reads them from a pipe, are not those of that index.
- The check that each packet is the next entry of FFmpeg's copy of the index, which held for
  MPEG-1 video, holds for every codec in an AVI file.
- The analysis versions stay: the change only refuses files.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: the requirement on the index of an AVI file holds for every codec, and a new
  requirement covers the two indexes and the offsets of `idx1`.

## Impact

`crates/seizurecheck-decode` (the new module `avi_indexes.rs`, `Source::open` and `Source::feed` in
`ffi/mod.rs`), seventeen fixtures and their digests, ADR 0221, the note on ADR 0213, and the page
of what a pass does not cover.
