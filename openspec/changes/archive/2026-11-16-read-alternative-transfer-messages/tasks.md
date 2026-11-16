# Tasks

## 1. Tests first

- [x] 1.1 Fixtures: HLG streams with the message in every sequence (HEVC) and every packet
      (H.264), an H.264 stream with it on key frames alone, and HEVC joins with and without the
      message, in both orders, with the message of PQ, and with itself
- [x] 1.2 Unit tests of the reading of the messages and of the parts

## 2. Implementation

- [x] 2.1 Read the messages of H.264 and HEVC SEI units
- [x] 2.2 Hold every packet or coded video sequence against them
- [x] 2.3 Refuse the stream as not read when one lacks the message or names another

## 3. Records

- [x] 3.1 ADR 0197, a note in ADR 0075, `docs/README.md`, `docs/reading-the-output.md`,
      `docs/what-a-pass-does-not-cover.md`, the fixtures' README
- [x] 3.2 Frames and outcomes of the new fixtures and FFmpeg's sample `hevc/atc-sei-reset.hevc`
      before and after
- [x] 3.3 `ci/run`

## Workflow follow-up

The change is archived in the same pull request.
