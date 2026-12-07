---
status: accepted
date: 2026-11-14
decision-makers: ["implementing coding agent; martinfrancois delegated interpretations to the four-step interpretation procedure on 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Turning patterns and pans across unequal stripes stay partly changing

Narrowed by [ADR 0175](0175-a-tile-at-the-edge-of-a-pattern-counts-toward-the-pattern-next-to-it.md):
edge tiles count toward the pattern next to them, so the largest areas of the spokes' failures are
no longer the 57.7% and 37.2% given below; both still fail, and
`spokes_that_turn_at_one_period_a_second_are_partly_changing` in
`crates/seizurecheck-core/tests/pattern/motion.rs` asserts the figures of today.

## Context and Problem Statement

[ADR 0100](0100-pattern-motion-classes-from-polarity-flips.md) sorts each tile into stationary,
changing or flowing by the light-dark flips of its pattern pixels. It expects two kinds of motion
to flow: a pattern that turns about a point in one sense, and a steady pan across a fence. The
generated tests of that record held neither: the turning case was not rendered, and its fence-like
cases had boards and gaps of equal width.

The implementation renders both, as the pattern model's test list asks (group 18), and the motion
rule does not give them the class the record expects:

- 60 light spokes over the whole 1920 x 1080 frame, turning at one period a second for 45 frames
  at 30 frames per second: at the first frame that counts, 41.3% of the frame is in flowing tiles,
  37.3% in changing tiles and 20.5% in stationary ones. Changing tiles over 25% fail, and
  stationary and changing together, 57.8%, are over 40%.
- A fence of light boards 24 pixels wide and dark gaps of 12, panned at one period a second for
  60 frames: up to 34.2% of the frame is in changing tiles, so it fails. The changing tiles come
  and go as the boards pass, so the failure breaks into several spans. With boards and gaps of 18
  pixels each the same pan flows, as ADR 0100 expects.

The throwaway prototype of the pattern model, which is not in the repository, run on the same two
videos with its own code, gives the same shares: 57.78% stationary and changing with 37.28% changing
for the spokes, and 34.17% changing for the fence. So the code applies the rule of ADR 0100 as
written, and the rule itself decides these cases. In the fence, a flip has a side only when the
pixel leaves the wider stripe, so the edges where the boards advance into the narrow gaps give flips
without a side. In the turn, a tile flows only where the flips of its pixels have a side in one
direction, which the spokes give in part of the frame only.

Should seizurecheck change the motion rule so that these cases flow, or keep the rule and record the
two cases as known limits?

## Decision Drivers

* A constant of the design is never tuned to make a test pass. The shares of ADR 0100 were chosen
  on 20 generated tests and stay open points for real footage.
* Ofcom and ITU-R exempt patterns that flow smoothly "into, or out of the screen", and ISO's note
  to 5.3.1 exempts smooth flow in one direction. A turn and a pan are the motions those words mean.
* No real footage with a large turning pattern or a pan across a fence has been measured
  (procedure step 2), so nothing yet says which change of the rule would be right.
* A fail where the texts exempt the motion is the cautious error for a person with photosensitive
  epilepsy. A pass where the motion is in fact changing is not.

## Considered Options

* Keep the motion rule and record both cases as known limits
* Change the shares of ADR 0100 until the two cases flow
* Add a rule that recognises a turn or a pan across unequal stripes as flow

## Decision Outcome

Chosen option: "Keep the motion rule and record both cases as known limits", because every other
option changes a rule without footage to decide it, and the error it keeps is the cautious one.

- The two cases fail under ITU-R BT.1702-3, Ofcom and ISO 9241-391. The tests assert the
  verdicts and, under ITU-R, the largest area of each failure of the spokes, 57.7% and 37.2%,
  and the largest of all failures of the fence, 34.1%, in tenths of a percent rounded down.
- The pattern model lists both under "Known limits" and under "Open points for measurement on
  real footage".
- ADR 0100 keeps its decision. Its sentences that a turn flows and that a steady pan across a
  fence is exempt now point to this record for the cases where they do not hold.

### Consequences

* Good, because the rule stays as decided and tested, and the code matches its record.
* Good, because the failure on these cases is the cautious one.
* Bad, because a spinning logo with spokes or a camera pan across a fence with narrow gaps can
  fail where the texts would exempt it. A user sees a stationary or changing pattern failure,
  with its area, for motion that looks smooth.

### Confirmation

`spokes_that_turn_at_one_period_a_second_are_partly_changing`,
`a_pan_across_a_fence_with_narrow_gaps_is_partly_changing` and
`a_pan_across_a_fence_of_equal_boards_and_gaps_flows` in
`crates/seizurecheck-core/tests/pattern/motion.rs`. When real footage decides the case, a new record
supersedes this one and the tests change with it.

## Pros and Cons of the Options

### Keep the motion rule and record both cases as known limits

The shares, the window and the side rule of ADR 0100 stay, and the two cases fail.

* Good, because nothing is tuned to a generated test.
* Good, because the error is a fail, not a pass.
* Bad, because two motions that the texts exempt fail.

### Change the shares of ADR 0100 until the two cases flow

Move the share of flips with a side, or the share of deep flips, until the spokes and the narrow
fence flow.

* Good, because the two cases would pass with the warning for a flowing pattern.
* Bad, because it tunes a constant to a test, which the design forbids. ADR 0100's step 2 found
  that a share of 1/8 for sided flips changes none of its tests and 1/2 makes both tests of thin
  lines changing, so the generated tests do not say which value is right.

### Add a rule that recognises a turn or a pan across unequal stripes as flow

Count a flip from the narrower stripe as sided when its neighbours flip the same way, or fit a
rotation to the flips of a pattern.

* Good, because it targets the two motions directly.
* Bad, because it is a new mechanism that no generated test or real clip has checked. It could
  make a changing pattern flow, which is the error that harms.
