# Tasks

## 1. Tests first

- [x] 1.1 A pattern in a last frame held until 500 ms and until 499 ms, and without an end
- [x] 1.2 Extended flashing with a last frame held until 5 s and until 4,999 ms
- [x] 1.3 An animated PNG whose last frame is held for 1/2 s and for 49/100 s after 2.2 s of black,
      so the last frame read is shorter than the frame before it
- [x] 1.4 The end of the newest frame in `Timeline`

## 2. Implementation

- [x] 2.1 `Analyzer::finish_at`, `Clock::end_of_newest`, the end of the margin after a time range
- [x] 2.2 `Timeline::end_at`, `ExtendedFlashingState::finish` with the end, the command
- [x] 2.3 The analysis versions, the pinned digests on Trace's media, on generated content and of
      the smoke test's report

## 3. Records and docs

- [x] 3.1 ADR 0214, `docs/README.md`
- [x] 3.2 `docs/architecture/pattern-model.md`, `docs/architecture/analysis-model.md`,
      `docs/what-a-pass-does-not-cover.md`
- [x] 3.3 The real footage recorded again
- [x] 3.4 `ci/run`

## Workflow follow-up

The change is archived in the same pull request.
