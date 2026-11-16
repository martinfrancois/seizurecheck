# Tasks

## 1. Tests first

- [x] 1.1 Fixtures from `generate.sh`: MPEG-1 in AVI with and without B pictures, starting with
      an open group, copied from a program stream, at 24,000/1,001 in ticks of 1/600 s, at
      another rate than its sequence header, leaving a frame out, without an index, leaving a
      chunk or the last one out of its index, and indexing a chunk twice or one it does not
      store
- [x] 1.2 Decoder tests of the times, the ends, the counts and the refusals

## 2. Implementation

- [x] 2.1 No stored time for the frames of MPEG-1 video in an AVI file
- [x] 2.2 The check of each decoding time against the period and the index
- [x] 2.3 The pinned digests, the analysis versions and the real-footage results

## 3. Records

- [x] 3.1 ADR 0213 and the note on ADR 0203
- [x] 3.2 The row of the page of what a pass does not cover
