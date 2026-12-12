---
status: accepted
date: 2026-12-11
decision-makers: [implementing coding agent]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# Report short-pattern warnings from the presence map

Narrowed by [ADR 0391](0391-replay-patterns-from-an-empty-map.md), which limits detailed replay to stretches with inconclusive results.

## Context and Problem Statement

[ADR 0385](0385-bound-pattern-area-before-classifying-motion.md) tracks how long
each mapped pixel has been present. When many pixels appear together for less
than a rule's minimum time, the detector knows their area. In a 1080p scene
from *Dominion*, this happened on two detectors. The CLI restarted the file to
obtain the three short-pattern warnings that belong in the report.

## Decision Drivers

* Keep each warning's interval, peak area and applicable rule.
* Preserve the detailed check for a mature pattern, a held pattern, a stripe turn or a history that ends too early.
* Reuse measurements across overlapping lookbacks within the existing limit of 32 pictures.

## Considered Options

* Count young pixels during the area check
* Restart when the young area reaches a rule's limit

## Decision Outcome

Chosen option: "Count young pixels during the area check", because membership
in a short pattern depends on where and when a pixel appeared. The detailed
check counts short exposures before splitting the mature pixels by motion or
number of pairs.

The number of young pixels equals the mapped count minus the mature count.
When the mature count is below every selected area limit, the detector sends
the young count to the same warning tracker as the detailed check. A later
mature exposure above a limit still triggers detailed analysis, which decides
whether to discard the open warning under
[ADR 0116](0116-a-short-pattern-is-one-that-left-before-its-time-on-screen.md).

On progressive SDR video with several compatible rule groups, four or more
threads can use the area check. When there are fewer than three threads per
group, a single analyzer uses the same photometry for flash measurements and
pattern bounds. Splitting that budget between rule groups would duplicate
photometry. The CLI reserves space for the detector histories and the picture
queues of at most as many workers as there are threads. An inconclusive bound
restarts the detailed check from the beginning.

### Consequences

A short exposure can produce a warning without restarting the file. The
detector follows the same appearance and gap rules in both paths. Overlapping
lookbacks reuse each earlier presence map. Once a picture has been scanned,
one presence bit per pixel fits in the allocation that held its luminance.

### Confirmation

The staggered-panel test compares the complete result of both paths when two
panels appear together and then vanish. The reverse-history test compares
maturity with a forward calculation across variable gaps. The measured film
excerpt compares both complete CLI reports, including the three short warnings.

## Pros and Cons of the Options

### Count young pixels during the area check

The tracker receives an exact area when a warning qualifies. This requires
reading the retained map for each picture that contributes to the count.

### Restart when the young area reaches a rule's limit

The detailed detector already tracks the warning but must read the file again,
including every frame before the first warning.
