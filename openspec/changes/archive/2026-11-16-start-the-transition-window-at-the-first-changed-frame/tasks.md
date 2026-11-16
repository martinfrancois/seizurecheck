# Tasks

## 1. Tests first

- [x] 1.1 The most frames a rise can take and one more, at every frame rate of `FRAME_RATES` and
      at variable frame times, also after a level that was shown for longer
- [x] 1.2 The flicker of issue 165, the same pictures at twice the frame rate, rows C, D and E of
      Figure 8, a triangle wave that still passes, fades, dissolves and a slow rise before three
      flashes
- [x] 1.3 A red change over the most frames that count and over one more, at every frame rate
- [x] 1.4 The strength of a run and a scene change under the NHK/JBA guideline at the new limit
- [x] 1.5 No verdict lists a reading for frames further apart than 66 ms

## 2. Implementation

- [x] 2.1 `oldest_frame_compared` in place of `Reach`
- [x] 2.2 Remove `consecutive-frames-are-always-compared` and what it was listed by
- [x] 2.3 The wording and the record of `transition-within-66-ms`
- [x] 2.4 Analysis versions, the pinned digests on Trace's media, on generated content and of
      the smoke test's report

## 3. Records and docs

- [x] 3.1 ADR 0194, the status of ADR 0043 and ADR 0064, the table of ADR 0165, `docs/README.md`
- [x] 3.2 Twelve videos in `NOT_MET` with the reason, eight in `RED_NOT_AS_LISTED`, the
      agreement per set, `docs/research/trace-test-media.md`, `README.md`
- [x] 3.3 `docs/architecture/analysis-model.md`, the six pages under `docs/standards/`,
      `CONTEXT.md`, `docs/what-a-pass-does-not-cover.md`, `docs/performance.md`
- [x] 3.4 The real footage recorded again, `docs/reference-set/real-footage.md`
- [x] 3.5 Issue 181 for the reading without a time
- [x] 3.6 `ci/run`

## Workflow follow-up

The change is archived in the same pull request.
