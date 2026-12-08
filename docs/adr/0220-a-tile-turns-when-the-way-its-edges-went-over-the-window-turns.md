---
status: accepted
date: 2026-11-16
decision-makers: ["implementing coding agent; martinfrancois delegated interpretations to the four-step interpretation procedure on 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A tile turns when the way its edges went over the window turns

## Context and Problem Statement

[ADR 0167](0167-a-tile-is-changing-when-the-edges-of-its-neighbourhood-turn.md) reads a turn
from the edges that moved in one frame: more than three standard deviations of chance of the
edges of a tile's neighbourhood must move one way along one scan direction in that frame, and
later the other way. Over the window of 0.5 s it only reads whether the edges went one way, for
a tile that flows.

[Issue 137](https://github.com/martinfrancois/seizurecheck/issues/137): a pattern that moves to and
fro by less than a sample, or slowly, moves too few edges in any one frame for that test, so its
tiles never turn. Stripes over 1,440 x 720 pixels of a 1920 x 1080 frame, 50% of it, at 30
frames per second, on `main` before this record:

| Stripes | Move each way | Cycle | Share of the pattern that is changing |
| --- | --- | --- | --- |
| period 20, 30 degrees | 0.5 pixels | 30 frames | 58% |
| period 20, 60 degrees | 0.5 pixels | 30 frames | 58% |
| period 20, 22.5 or 67.5 degrees | 0.5 pixels | 90 frames | none |
| period 20, 22.5 degrees | 1 pixel | 90 frames | none |
| period 20, 67.5 degrees | 1 pixel | 90 frames | 59% |
| period 120, 30 degrees | 1 pixel | 90 frames | 54% |
| period 120, 30 degrees | 5 pixels | 450 frames | none |
| period 120, 45 degrees | 0.5 pixels | 60 and 90 frames | 87% and 65% |

Such a pattern passes while it covers more than 25% of the frame and its changing part does not.
How should the motion stage read a turn that no single frame shows?

## Decision Drivers

* Every scene above should be changing in whole.
* Still patterns stay stationary: the 250 encoded still patterns and the 72 drawn ones under noise
  of ADR 0167 and [ADR 0207](0207-an-edge-lies-at-the-middle-between-its-two-stripes.md).
* Drifts and pans stay flowing or stationary: the drift tests of the synthetic set and the
  attack scenes of ADR 0167.
* No new number.

## Considered Options

* A tile turns when the way its edges went over the window turns
* The edges of one frame agree from two standard deviations
* Keep reading turns from one frame

## Decision Outcome

Chosen option: "A tile turns when the way its edges went over the window turns", because it
makes all but the last scene changing in whole and moves no still pattern, no drift and no
attack scene that failed.

The rule. Per tile and scan direction, the motion stage keeps the way the edges went over the
window, by the test a flowing tile passes: the edges of the neighbourhood, or else of the tile
alone, agree on a way by more than three standard deviations of chance, and at most a quarter as
many moved against it. When that way is the other one than it last was, the tile turns at this
frame, unless the edges of one frame turned to that way along that direction and the pixels still
read that turn: the window then sees the same turn some frames later. A tile that holds no pattern
pixel forgets this way too, and takes no way from the window while the window holds a frame from
before then, which would bring the forgotten way back.

Measured on the scenes above with the rule, every scene is changing in all of its pattern but at
most 0.3% at its side, except the last: stripes of 120 pixels at 45 degrees that move by half a
pixel each way, a quarter of a diagonal sample across them, move a quarter of their edges once in
each half of the cycle, and in some neighbourhoods that is too few to agree over 0.5 s as well.
Of the oscillations of the attack scenes, stripes of 20 pixels at 30 degrees that move half a
pixel each way once a second at 6 offsets go from 28% or 29% of the frame changing to 49% or
50%, their whole pattern. No other attack scene and none of the 72 drawn stills under noise
changes its verdict or its changing area. None of the 250 encoded stills changes its verdict;
two that fail as changing grow by 0.1 point of the frame. At 640 x 360, stripes of 20 pixels at
22.5 and 67.5 degrees that move by 0.5 or 1 pixel each way with a cycle of 1 or 3 seconds are
changing in 98% to 100% of their area.

### Consequences

* Good, because a pattern that moves to and fro slowly or by less than a sample is changing
  wherever its edges move enough over half a second to agree.
* Good, because a still pattern under noise stays stationary: its edges agree over the window by
  a small majority at most, and at most a quarter against the way is a share that noise does not
  reach.
* Bad, because stripes of 120 pixels at 45 degrees that move by half a pixel each way with a
  cycle of 2 or 3 seconds stay changing in 87% and 65% of their area.

### Confirmation

`edges_that_move_too_few_at_a_frame_turn_over_the_window` in
`crates/seizurecheck-core/src/pattern/motion.rs` and
`slanted_stripes_that_move_too_few_edges_in_a_frame_are_changing` in
`crates/seizurecheck-core/tests/pattern/oscillation.rs`. `mark_edges` in `motion.rs` points here.

## Pros and Cons of the Options

### A tile turns when the way its edges went over the window turns

A tile turns when its edges went one way over the window and later the other way over it.

* Good, because it reads the moves a frame has too few of where the window has enough of them,
  with the test and the share of ADR 0167.
* Bad, because where only the window shows the turn, the tile turns when the sum of the window
  changes its way, some frames after the pattern did.

### The edges of one frame agree from two standard deviations

`AGREED_SQUARE` goes from 9 to 4.

* Good, because stripes of 20 pixels at 30 degrees that move by half a pixel each way once a
  second are changing in whole.
* Bad, because the slow moves stay as they are: on the scenes above it changes only the first.
* Bad, because it failed 14 more of 150 encoded still patterns when ADR 0167 measured it.

### Keep reading turns from one frame

The motion stage reads a turn only from the edges that moved in one frame, as ADR 0167 has it.

* Good, because nothing changes.
* Bad, because the scenes above keep passing over more than a quarter of the frame.
