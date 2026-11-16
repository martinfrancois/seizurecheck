# Tasks

## 1. Tests first

- [x] 1.1 Fixtures from `generate.sh`: raw video in AVI with `idx1` alone, with two indexes that
      agree, read by its index, with `idx1` offsets from the start of the file, leaving a chunk
      out of its index, with an `idx1` that lists another chunk or leaves one out against its
      OpenDML index, with an index that gives a chunk another length or lists one twice in a
      row, with an `idx1` that starts at the second chunk, and read by its index with a chunk
      stored after `idx1`
- [x] 1.2 Decoder tests of the refusals and the frames, and unit tests of VLC's rule for the
      offsets and the comparisons

## 2. Implementation

- [x] 2.1 The reading of both indexes in `avi_indexes.rs`
- [x] 2.2 The checks at the opening and of each packet for every codec
- [x] 2.3 The pinned digests

## 3. Records

- [x] 3.1 ADR 0221 and the note on ADR 0213
- [x] 3.2 The row of issue 213 leaves the page of what a pass does not cover
