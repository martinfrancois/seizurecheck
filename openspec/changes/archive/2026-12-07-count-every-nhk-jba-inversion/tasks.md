# Tasks

## 1. Tests first

- [x] 1.1 `tests/flash/nhk_jba/scene_changes.rs`: inversions with equal parts, one pixel in
      a hundred to either side, a checkerboard, two thirds against one third and the whole frame at 4, 6 and
      3 a second, steps with 80% and 79% of the frame in one direction, steps with a fifth of the frame
      still, a share below half the frame, and a scene change in one direction before and after
      an inversion

## 2. Implementation

- [x] 2.1 `SceneChanges::record` gives a scene change a direction only with 80% of the frame in
      it and starts a run for every other one
- [x] 2.2 The summary of `scene-change-on-most-of-the-frame`, the pinned digests that hold it

## 3. Records

- [x] 3.1 ADR 0338, the note in ADR 0050, `docs/README.md`, `CONTEXT.md`, the NHK/JBA digest,
      the analysis model and `docs/what-a-pass-does-not-cover.md`

## Workflow follow-up

The change is archived in the same pull request. The real-footage results are recorded again as
the last step before the merge.
