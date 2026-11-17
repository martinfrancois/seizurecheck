# Tasks

## 1. Tests first

- [x] 1.1 Fixtures from `generate.sh`: raw video in AVI without an index, with a size in the
      header `RIFF` that with its 8 bytes is as long as a chunk or a byte shorter, with a fifth
      chunk that holds the sixth, and with a size of 0
- [x] 1.2 Decoder tests of the refusal and the frames, and unit tests of the walk

## 2. Implementation

- [x] 2.1 The walk against the size in `avi_indexes.rs`
- [x] 2.2 The pinned digests

## 3. Records

- [x] 3.1 ADR 0223
- [x] 3.2 The row of issue 222 leaves the page of what a pass does not cover
