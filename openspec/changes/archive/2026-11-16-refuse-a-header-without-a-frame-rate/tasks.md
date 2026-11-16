# Tasks

## 1. Tests first

- [x] 1.1 Fixtures `av1-at-30.obu`, `av1-without-a-frame-rate.obu`,
      `unproven-frame-rate-after-none.hevc` and `unproven-no-frame-rate-after-one.hevc`, and their
      tests
- [x] 1.2 Unit tests of the timing fields of each header

## 2. Implementation

- [x] 2.1 `StatedRates` and the timing fields in the H.264, HEVC and AV1 readers
- [x] 2.2 The check after each packet, and `obu` among the readers timed by the frame rate
- [x] 2.3 Timing information in the other `.obu` fixtures

## 3. Records

- [x] 3.1 ADR 0216, the note in ADR 0208, `docs/README.md`,
      `docs/what-a-pass-does-not-cover.md`
- [x] 3.2 `ci/run`

## Workflow follow-up

The change is archived in the same pull request.
