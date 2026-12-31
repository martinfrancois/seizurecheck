# Proposal

## Why

[Issue 1251](https://github.com/martinfrancois/seizurecheck/issues/1251): FFmpeg moves the frames of a fragmented MP4
file later by the largest negative composition offset it has read so far. In a file with an index of its fragments, or
with pictures in its sample table, that amount differs within the video. A flash sequence across that place was measured
over a longer time than the file states, and a file that FFmpeg wrote passed all six rule sets where the same pictures
without fragments failed five.

## What Changes

- The frames of such a file keep the distances its boxes state, whole and with a time range.
- Such a file gets no verdict where its boxes do not tell by how much FFmpeg moved a frame.
- A file with an index of all its fragments gets no verdict where the header of a `moof` box is damaged, also with a
  time range.
- Such a file gets no verdict either where FFmpeg leaves out a picture because it reads two fragments as overlapping.
- The analysis version of every rule set goes up by one.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: a new requirement on fragments with negative composition offsets of different sizes.

## Impact

Fragmented MP4 and MOV files whose negative composition offsets grow in an indexed file, or whose sample table holds
negative offsets, with an edit list or without one. Every other file keeps its frame times. An edit list on a file with a
negative offset in a fragment still gets no verdict.

A file with an index of all its fragments, or with negative offsets in its sample table, now gets no verdict where a
fragment box does not fit or is cut short, because it cannot be told whether the offsets grow.
