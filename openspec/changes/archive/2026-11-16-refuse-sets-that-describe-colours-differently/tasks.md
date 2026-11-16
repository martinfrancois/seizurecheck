# Tasks

## 1. Tests first

- [x] 1.1 Fixtures: H.264 and HEVC joins of a part whose sets state no colours and one with
      BT.709, both orders, an H.264 join with a full range alone, joins of two alike parts, and
      an AV1 join whose tags change
- [x] 1.2 Unit tests of the reading of the descriptions, the configuration records and the HEVC
      layers

## 2. Implementation

- [x] 2.1 Read the colour description of each H.264 sequence parameter set
- [x] 2.2 Read the sequence parameter sets of HEVC streams
- [x] 2.3 Refuse the stream as not read when two sets differ

## 3. Records

- [x] 3.1 ADR 0192, a note in ADR 0075, `docs/README.md`, `docs/reading-the-output.md`,
      `docs/what-a-pass-does-not-cover.md`, `CONTEXT.md`, the fixtures' README
- [x] 3.2 Frames, times and outcomes of the fixtures, the real footage and 539 samples with H.264
      or HEVC video before and after
- [x] 3.3 `ci/run`
- [x] 3.4 Issues 170 and 171 for what this leaves out

## Workflow follow-up

The change is archived in the same pull request.
