# Tasks

## 1. Tests first

- [x] 1.1 PQ and HLG flashing in the band between 160 and 200 cd/m2, with and without a pixel
      above 200 cd/m2
- [x] 1.2 A pixel of exactly 200 cd/m2 and one unit more, a change that ends above 200 cd/m2,
      a darker state below 160 cd/m2, and a bright pixel in the last frame only
- [x] 1.3 The interpretations of a result on dim and on bright PQ and HLG content
- [x] 1.4 The stages before and after a pixel goes above 200 cd/m2

## 2. Implementation

- [x] 2.1 `Numbers`, `RuleSet::hdr_numbers_above_cd_m2`, `RuleSetResult::numbers`
- [x] 2.2 The level per photometry stage, the second states and stages, the result kept
- [x] 2.3 The analysis version of NHK/JBA, the pinned digests on Trace's media, on generated
      content and of the smoke test's report

## 3. Records and docs

- [x] 3.1 ADR 0211, the notes in ADR 0050 and ADR 0165, `docs/README.md`
- [x] 3.2 `CONTEXT.md`, `docs/standards/nhk-jba-2020.md`, `docs/architecture/analysis-model.md`,
      `docs/what-a-pass-does-not-cover.md`
- [x] 3.3 The real footage recorded again
- [x] 3.4 The benchmark against `main`, in alternating pairs
- [x] 3.5 `ci/run`

## Workflow follow-up

The change is archived in the same pull request.
