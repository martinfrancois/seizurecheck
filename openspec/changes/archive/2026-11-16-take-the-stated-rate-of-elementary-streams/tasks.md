# Tasks

## 1. Tests first

- [x] 1.1 Fixtures `h264-at-30.h264`, `hevc-at-50.hevc`, `hevc-without-a-frame-rate.hevc` and
      `mpeg4-at-30000-over-1001.m4v`, and the tests of their rates, times and refusal
- [x] 1.2 Unit tests of the video object layer header in `mpeg4.rs`

## 2. Implementation

- [x] 2.1 The stated rate of `h264`, `hevc` and `m4v` in the stream facts
- [x] 2.2 `DecodeError::NoFrameRate` for an H.264 or HEVC elementary stream without a rate

## 3. Records

- [x] 3.1 ADR 0208, `docs/README.md`, issue 204 and its row in
      `docs/what-a-pass-does-not-cover.md`
- [x] 3.2 `ci/run`

## Workflow follow-up

The change is archived in the same pull request.
