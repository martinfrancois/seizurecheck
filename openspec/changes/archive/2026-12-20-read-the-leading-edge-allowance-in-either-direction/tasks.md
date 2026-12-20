# Tasks

## 1. Tests first

- [x] 1.1 `tests/flash/lenient_readings.rs`: the clips of issue 418 and of its comment of
      2026-12-03, rises or falls alone far enough apart at every frame rate of the set, exactly
      334 and 360 ms, variable frame times, and 9 frames at 30 frames per second
- [x] 1.2 `tests/flash/pacing.rs`: a flash 8 frames on and 1 off at 25 frames per second passes

## 2. Implementation

- [x] 2.1 The interpretations `pacing-follows-from-the-count`,
      `ofcom-pacing-follows-from-the-count` and `nine-frames-are-360-ms`
- [x] 2.2 The leading edges kept by time in the counting stages and the batch paths, and the
      stages split by their time
- [x] 2.3 The analysis versions of ITU-R and Ofcom, the pinned digests, the stage counts, the
      Trace dispositions, the CLI's findings test and the report's mapping test

## 3. Records

- [x] 3.1 ADR 0449, the notes in ADR 0157 and ADR 0165, `docs/README.md`, the analysis model,
      `docs/reading-the-output.md` and `docs/what-a-pass-does-not-cover.md`
