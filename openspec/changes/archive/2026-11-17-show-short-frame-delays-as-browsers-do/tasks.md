# Tasks

## 1. Tests first

- [x] 1.1 Unit tests of the limits, the time base and a second pass in `shown_delays.rs`
- [x] 1.2 Fixtures of 10 ms and 20 ms frames in all four formats, of delays of 0 and on the
      limits, and of 1/10,000 s frames in an AVIF sequence, and the decoder tests
- [x] 1.3 The bound on passes at a tail of 300 s and 301 s
- [x] 1.4 The count of delays of 0 in `plays.rs`, and the interpretation in the decoder notes
      and in two reports

## 2. Implementation

- [x] 2.1 `shown_delays.rs` and its place in `VideoFile`
- [x] 2.2 The FFmpeg options of the APNG and WebP readers
- [x] 2.3 The bound on passes, the note and the interpretation
- [x] 2.4 The analysis versions

## 3. Records

- [x] 3.1 ADR 0224, notes in ADR 0078 and ADR 0170, `docs/README.md`, `CONTEXT.md`, the row of
      `docs/what-a-pass-does-not-cover.md`
- [x] 3.2 `ci/run`

## Workflow follow-up

The change is archived in the same pull request.
