# Tasks

## 1. Tests first

- [x] 1.1 x264 streams with the message on key frames, with one and two slices to a picture, and
      a join of two such streams are read as HLG on every frame
- [x] 1.2 Joins of an x264 stream with the message and one without, in both orders, and of HLG and
      PQ, are not read
- [x] 1.3 A picture of two IDR slices needs one message; a picture between IDR pictures needs none
- [x] 1.4 A join of an x264 HLG stream and a copy whose message says unspecified is not read

## 2. Implementation

- [x] 2.1 One rule per coded video sequence for H.264 and HEVC
- [x] 2.2 The H.264 reader holds a picture at its first slice, with IDR as the start of a sequence
- [x] 2.3 A message of an unspecified or unknown transfer function counts as a transfer function;
      pictures before the first message get an error of their own

## 3. Records

- [x] 3.1 ADR 0201, notes in ADRs 0075 and 0197, `docs/README.md`, `docs/reading-the-output.md`,
      `docs/what-a-pass-does-not-cover.md`, the fixtures' README
- [x] 3.2 `ci/run`

## Workflow follow-up

The change is archived in the same pull request.
