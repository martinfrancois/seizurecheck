# Tasks

## 1. Tests first

- [x] 1.1 `tests/flash/lenient_readings.rs`: the clips of issue 418 and of its comment of
      2026-12-03, rises or falls alone far enough apart at every frame rate of the set, exactly
      334 and 360 ms, variable frame times, times rounded to milliseconds, 9 frames at 30 frames
      per second, and batches of frames against single frames
- [x] 1.2 `tests/flash/pacing.rs`: a flash 8 frames on and 1 off at 25 frames per second passes

## 2. Implementation

- [x] 2.1 The interpretations `pacing-follows-from-the-count`,
      `ofcom-pacing-follows-from-the-count` and `nine-frames-are-360-ms`
- [x] 2.2 The query for leading edges a time apart on a failing frame, the runs that leave a ring,
      and the limit on batches where 9 frames do not last as long
- [x] 2.3 The analysis versions of ITU-R and Ofcom, the pinned digests and the Trace dispositions

## 3. Records

- [x] 3.1 ADR 0449, the notes in ADR 0157 and ADR 0165, `docs/README.md`, the analysis model,
      and `docs/what-a-pass-does-not-cover.md`
