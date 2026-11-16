# Tasks

## 1. Tests first

- [x] 1.1 Fixtures: AV1 and MPEG-4 Part 2 joins of a part without colours and one with BT.709,
      both orders, an MPEG-4 part without visual object headers before one with BT.709, PNG
      joins with and without colour chunks and Motion JPEG joins with and without the range
      comment, both orders, joins of two alike
      parts, and a ProRes join whose tags change
- [x] 1.2 Unit tests of the readers of AV1 sequence headers, MPEG-4 visual object headers and
      PNG chunks

## 2. Implementation

- [x] 2.1 Name the headers of each codec in the shared message
- [x] 2.2 Read AV1 sequence headers, MPEG-4 visual object headers, PNG colour chunks and the
      Motion JPEG range comment
- [x] 2.3 Refuse the stream as not read when two differ

## 3. Records

- [x] 3.1 ADR 0196, a note in ADR 0075, `docs/README.md`, `docs/reading-the-output.md`,
      `docs/what-a-pass-does-not-cover.md`, `CONTEXT.md`, the fixtures' README
- [x] 3.2 Frames, times and outcomes of the fixtures, the real footage and 44 samples with AV1,
      MPEG-4 Part 2 or PNG video before and after
- [x] 3.3 `ci/run`
- [x] 3.4 Issue 178 for the decoders this leaves out

## Workflow follow-up

The change is archived in the same pull request.
