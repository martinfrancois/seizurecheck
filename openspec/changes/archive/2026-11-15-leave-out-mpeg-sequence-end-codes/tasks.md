# Tasks

## 1. Tests first

- [x] 1.1 Unit tests: a code at the end of the stream, one that waits for the picture after the
      first I picture, a closed and an open group with an I, a P, a B or no picture after its I
      picture, a sequence without a group header, a new sequence that starts with a P or B
      picture, other parameters, the rest of a slice, a bare group header or zero bytes
      after the code, a code after headers only, a code alone, a code that bytes follow, and
      MPEG-1 stuffing before the code in a confirmed group and in the last group
- [x] 1.2 Fixtures in MPEG-1 and MPEG-2: the code at the end and between joined sequences decode
      to the pictures without it; the code before an open group, before a sequence with other
      parameters, a set bit before the code, the last slice cut short before it, the code in a
      slice, and the last row missing before the code are refused

## 2. Implementation

- [x] 2.1 `SequenceEnds` and the endings of `HeldPackets` in
      `crates/seizurecheck-decode/src/stuffing.rs`
- [x] 2.2 MPEG-2 streams get held packets, the decoder zeroes the bytes it leaves out, and it
      refuses a file whose code stays

## 3. Records

- [x] 3.1 ADR 0174 and the fixtures' README
- [x] 3.2 `ci/run`

## Workflow follow-up

Archive the change in the same pull request with
`openspec archive leave-out-mpeg-sequence-end-codes --yes`.
