## Why

The enhancement layer track of a Dolby Vision file with two video tracks got a verdict when it
was the track FFmpeg picks and its configuration said it holds a base layer
([issue 514](https://github.com/martinfrancois/seizurecheck/issues/514)). Such tracks in Matroska
files often say so. FFmpeg picks a track by the flags of its disposition, by the frames it found
and by the bit rate, and takes the first of tracks that are alike in all of these. The two
tracks of the fixture are, so its first track is the one that is picked. The pictures of an
enhancement layer are corrections for the base layer, and no player shows them alone.

## What Changes

- The stream FFmpeg takes for the enhancement layer of a Dolby Vision video in two tracks does
  not open, whatever its configuration says about a base layer.
- The other track of such a pair is read as before, and so is a track in a file where FFmpeg
  pairs nothing. FFmpeg's Matroska reader also takes a track that holds both layers for an
  enhancement layer track when the file has exactly one other HEVC track and that track states
  no enhancement layer of profile 7. ADR 0343 names that case and the tracks FFmpeg does not
  pair.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: the requirement on the Dolby Vision configuration also refuses the enhancement
  layer of a pair of tracks.

## Impact

The opening of a file in `crates/seizurecheck-decode/src/ffi/mod.rs`, four new decoder fixtures,
ADR 0343, which narrows ADR 0342, and the limits page. A file whose picked stream FFmpeg takes
for the enhancement layer of a pair and that had a verdict gets none. That includes a Matroska
track that holds both layers beside exactly one other HEVC track, where that track states no
enhancement layer of profile 7. No other verdict changes.
