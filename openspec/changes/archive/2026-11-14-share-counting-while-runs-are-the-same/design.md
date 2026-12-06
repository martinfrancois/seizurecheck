# Design

## Context

ADR 0065 gives each counting stage one plane of runs per ring place, and ADR 0054 shares a stage
between rule sets with equal parameters. See proposal.md for why two more pairs can share.

## Goals / Non-Goals

**Goals:**

- Share a counting stage wherever the runs are the same, with no result changed.

**Non-Goals:**

- A new layout of the rings, or work on the area stage. Both waited for the motion design of
  [issue 37](https://github.com/martinfrancois/seizurecheck/issues/37) when this change was made.

## Decisions

- The stand-in is chosen once every stage exists, so the order of the rule sets does not matter.
  A merging stage looks for a stage with the same detection, transition limit, ring size and
  admission rule and no merge interval.
- Before each frame is offered, a stage with a stand-in checks whether an earlier frame is within
  its merge interval. If one is, it copies the rings and the admission state of its stand-in and
  counts on its own from then on. The stand-in has counted every frame before, because its
  admission rule decides a frame as it arrives. Going back to the stand-in later is not done: the
  rings could differ by then.
- A rule set that asks about a higher limit than the stage it shares makes the rings larger before
  any frame arrives. The first places of a larger ring hold the same runs as a smaller ring.

Alternatives weighed are in ADR 0123.

## Risks / Trade-offs

- [The copy at the parting frame briefly holds the rings twice] → It happens once per stage per
  video, and only where frames come closer than 1/65 s.
- [A later change gives the stand-in an admission rule that holds frames back] → The stand-in is
  only chosen for an admission rule without a synchrony interval, and the digest tests pin
  144 frames per second and frames that come closer in the middle of a video.
