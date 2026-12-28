---
status: accepted
date: 2026-12-11
decision-makers: [implementing coding agent]
consulted: []
informed: [Future maintainers of the pattern detector]
---

# Reuse pattern worker buffers across frames

Narrowed by [ADR 0702](0702-a-pattern-worker-drops-the-edge-lists-of-a-busy-frame.md):
a worker drops its edge lists when a busy frame made them large.

## Context and Problem Statement

On a 532-frame 1080p excerpt from *Dominion*, the detailed check spent 50 seconds
of CPU time in the kernel on eight threads. The release build for Linux uses
musl. The workers repeatedly allocated and freed buffers for scanning lines,
counting still pixels and measuring motion. Which allocations should survive a
frame boundary?

## Decision Drivers

* A worker must see the dimensions, thresholds and pixels for its current job.
* The CLI must produce the same verdicts, JSON and HTML at each thread count.
* Repeated work at the same frame size should reuse the storage it already paid for.

## Considered Options

* Keep scratch storage across frames for the pattern operations that reset it
* Allocate fresh scratch storage on every dispatch

## Decision Outcome

Chosen option: "Keep scratch storage across frames for the pattern operations that reset it",
because the cost of releasing and reacquiring pages was measurable across hundreds
of frames. Scans that share storage still write their own results in band order.

### Consequences

* The analyzer keeps allocations until it drops the corresponding buffers.
* A caller that opts into reuse must initialize all state its next job will read.

### Confirmation

Run the core pattern tests and compare the CLI's JSON, HTML and exit status on the
same video before and after a change. On Linux, record minor page faults and system
CPU time alongside elapsed time to distinguish allocation costs from pixel processing.

## Pros and Cons of the Options

### Keep scratch storage across frames for the pattern operations that reset it

Workers borrow buffers during a dispatch. Pattern stages can also retain buffers
whose contents belong to a particular band.

* An allocation can serve many frames at the same resolution.
* A buffer can retain capacity after a frame with unusually many candidate patterns.

### Allocate fresh scratch storage on every dispatch

Each dispatch constructs the buffers its workers need and drops them on return.

* Each initializer supplies fresh state.
* On the excerpt, the version with the pixel arithmetic changes but without buffer
  reuse incurred 19.97 million minor page faults. The version with worker and band
  buffer reuse and empty-band skips incurred 2.49 million. System CPU time fell
  from 50.02 to 9.39 seconds in those runs.

## More Information

The measurements used eight threads on an Intel Core Ultra 9 285, 1920 × 1080
progressive video at 25 frames per second, and all six rule sets. The timing
includes both reports. [Feature-film benchmark](https://github.com/martinfrancois/seizurecheck/issues/584)
