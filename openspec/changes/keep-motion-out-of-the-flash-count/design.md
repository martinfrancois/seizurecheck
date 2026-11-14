# Design

## Context

`docs/architecture/analysis-model.md`, section "Balanced motion and flashing patches", defines
the two steps, and ADR 0140 and ADR 0141 decide them. `psecheck-core` counted every detected
transition. This page says where the two steps sit in the code.

## Goals / Non-Goals

**Goals:**

- The motion test and the join exactly as the analysis model writes them, in integers.
- Both as data of a rule set, so a rule set without a join names none.
- No state between frames, and no second pass.
- Rule sets with the same detection keep sharing it.

**Non-Goals:**

- Motion in the pattern check (issue 52).
- A motion box that follows a stated viewing condition.
- Speed beyond what the shared integral images give. The cost is measured and reported.

## Decisions

- `rule_set.rs` holds the numbers once: `BALANCED_MOTION_TEST` (box side, balance limit, dense
  share) and `FLASHING_PATCH_JOIN` (share). The join has no box of its own: it reads the box of
  the rule's motion test, so the two cannot drift apart.
- `flash::motion` holds the two steps. `MotionFilter::keep` copies the transitions of a frame
  without those of balanced motion, and `PatchFilter::join` adds the joined transitions in
  place. Both count in the integral images of `Scratch` that admission already uses, and mark
  the pixels a keeping box or a patch covers with `Cover::mark_two`, which tests two sets at
  every box position.
- A detection stage is keyed by its motion test as well, and runs the test once per frame into
  a `kept` plane. Each join that a rule set asks of the stage has a plane of its own beside it,
  made from `kept`. A counting stage reads the plane of its rule set's join, or `kept` when it
  has none. So WCAG 2.3.1 and the Trace Center 2024 proposal keep sharing a detection stage on
  HDR content although only one of them joins.
- Scene changes and the strength of a transition keep reading the transitions as detected. A
  joined pixel takes the luminance of the frame before as the origin of its transition, which a
  relaxed tier measures strength from.
- `ViewingCondition::scaled_to_frame` scales the box with the frame under the default viewing
  condition, whatever condition is stated.
- Two `ReliedOn` conditions, `BalancedMotionDropped` and `JoinedAFlashingPatch`, list the two
  interpretations only in an analysis that used them.

## Risks / Trade-offs

- [Fast motion of things about as large as the box still counts] -> ADR 0140 names it, and the
  tracking shot of the reference footage stays a recorded finding.
- [New noise in squares up to a sixteenth of the box passes] -> A test pins both sides, and ADR
  0140 says which texts cover fine noise and that none covers the rest.
- [The area of a soft flash grows under the join] -> ADR 0141 names it. The threshold tests on
  still content keep their areas to the pixel, because a pixel that did not change joins
  nothing.
- [One more plane per detection stage and per join] -> 1 byte per pixel each, stated in the
  analysis model.
