## Why

Rule 2 of the NHK/JBA guideline limits strong-contrast inversions of the screen to three a
second. A scene change took the direction of the larger part of its pixels, and rising when the
parts were equal, and scene changes in one direction count once. So a picture with equal bright
and dark parts that swap, such as a checkerboard, was a rising scene change at every swap and
passed rule 2 at any rate (issue 442). One column more on one side failed it.

## What Changes

- A scene change has a direction only when at least 80% of the frame goes that way.
- Every other scene change is an inversion. It continues no scene change, and none continues it,
  so each inversion counts against the limit of three within one second.
- The interpretation `scene-change-on-most-of-the-frame` says so in its summary.
- The NHK/JBA analysis version stays 1 (ADR 0329). The pinned digests and the recorded
  real-footage results move.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `nhk-jba-guideline`: the requirement on the direction of a scene change is replaced, and a
  requirement says how an inversion counts.

## Impact

`crates/seizurecheck-core/src/flash/scene.rs` and `detection.rs`, the summary of one
interpretation in `rule_set/interpretation.rs`, `tests/flash/nhk_jba/scene_changes.rs`, the
pinned NHK/JBA digest of `tests/flash/result_digest.rs` and the digests that hold the
interpretation's text, the recorded real-footage results, ADR 0338 with a note in ADR 0050,
`CONTEXT.md`, the NHK/JBA digest, the analysis model and `docs/what-a-pass-does-not-cover.md`.
