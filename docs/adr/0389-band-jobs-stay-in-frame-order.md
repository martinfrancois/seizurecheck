---
status: accepted
date: 2026-12-12
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Band jobs stay in frame order

## Context and Problem Statement

The work on a frame is split into bands of 16 rows, and the caller combines the band results in
band order ([ADR 0124](0124-work-on-a-frame-runs-in-bands-of-16-rows.md)). A sharp change in one
part of the picture gives some bands more work than others, so the last bands of a dispatch can
hold up the next stage while other workers are idle. [Issue 685](https://github.com/martinfrancois/seizurecheck/issues/685)
asks whether starting the costly bands first reduces that wait, and whether a band's cost on one
frame predicts its cost on the next enough to justify scheduling it first. The work starts at
`Bands::run` in `crates/seizurecheck-core/src/bands.rs`, the band jobs in
`crates/seizurecheck-core/src/analysis/stages.rs` and `admit_transitions` in
`crates/seizurecheck-core/src/analysis/counting.rs`.

The issue records a screening on a local build of the full-film work of
[issue 584](https://github.com/martinfrancois/seizurecheck/issues/584). It ranked 16-row bands by an
average of their last measured time and their previous score, both by sorting the input to Rayon
and by letting each worker take the most expensive remaining band from a queue, and it also
offered the fine-pattern tests before the red cohorts. The wall times below are for two 140-frame
clips, with startup and both reports included:

| Schedule | Talk | Busy |
|---|---:|---:|
| Original order | 1.375 | 3.230 |
| Sort by prior cost | 1.381 | 3.236 |
| Take next band from queue | 1.430 | 3.182 |
| Queue and earlier fine-pattern jobs | 1.380 | 3.184 |
| Earlier fine-pattern jobs alone | 1.381 | 3.235 |

The reports and exit codes matched. The largest difference on either input is about one 50 ms
polling interval. On the public revision at `9c2b7f61`, tracing the band durations of the pan
picture of SDR video under all six rule sets on 24 threads for 8 frames gave a mean rank
correlation of 0.04 between a band's time in one frame and the same band's time in the next, so
the cost of a band barely carries over from frame to frame on that input. The trace was
temporary and is not in the tree. Should the bands be scheduled in an order other than the frame
order?

## Decision Drivers

* Every result is the same for every schedule, and the analyzer combines band results in band
  order ([ADR 0124](0124-work-on-a-frame-runs-in-bands-of-16-rows.md)).
* A schedule costs time to estimate, sort and restore order, so it must save more than it costs.
* The measurement noise on a shared machine is at least the size of the differences seen.
* A complexity that buys no measured time makes the band code harder to keep correct.

## Considered Options

* Frame order
* Sort by prior cost
* Take the most expensive remaining band from a queue
* Queue and earlier fine-pattern jobs
* Earlier fine-pattern jobs alone

## Decision Outcome

Chosen option: "Frame order", because the screening found no saving beyond the measurement noise,
and the band cost of one frame barely predicts the next, so a schedule ranked by prior cost has
little to gain and adds work to every dispatch.

### Consequences

* Good, because `Bands::run` stays one ordered Rayon map, and a result cannot depend on a
  schedule.
* Good, because there is no per-band score to keep, reset between stages or explain.
* Bad, because a dispatch whose longest band starts last still waits for it.
* Neutral, because Rayon already lets idle workers take the remaining bands, so the tail is one
  band's work and not the whole of the last bands.

### Confirmation

`crates/seizurecheck-core/src/bands.rs` has `the_bands_are_rows_of_the_frame_whatever_the_threads`
and `each_band_writes_its_own_pixels`, which show that results come back in band order. The
screening table above and the conditions in More Information say when to measure again.

## Pros and Cons of the Options

### Frame order

Hand the bands to Rayon in frame order and combine the results in the same order.

* Good, because it needs no state and no extra scheduling work.
* Good, because the order of the results is the order of the bands by construction.
* Bad, because a costly band that starts last delays the next stage.

### Sort by prior cost

Rank the bands by a score from their last measured time and their previous score, hand them out
in that order, and put the results back in band order before combining them.

* Good, because a costly band starts early when the score is right.
* Bad, because the score is shared by stages with different costs unless each stage keeps its own.
* Bad, because the screening took 1.381 s against 1.375 s on the talk clip and 3.236 s against
  3.230 s on the busy clip, with no clear saving.

### Take the most expensive remaining band from a queue

Let each worker take the most expensive band left in a queue until the queue is empty.

* Good, because it adapts to a band that costs more than predicted.
* Bad, because the queue and its ordering cost time on every dispatch.
* Bad, because the screening took 1.430 s on the talk clip, the slowest of the five schedules.

### Queue and earlier fine-pattern jobs

Use the queue and also offer the fine-pattern tests before the red cohorts.

* Good, because the fine-pattern tests may then overlap the red work.
* Bad, because the screening took 1.380 s on the talk clip and 3.184 s on the busy clip, within
  noise of frame order.

### Earlier fine-pattern jobs alone

Keep frame order for the bands and only offer the fine-pattern tests before the red cohorts.

* Good, because it changes only the order of whole jobs, not the bands.
* Bad, because the screening took 1.381 s on the talk clip and 3.235 s on the busy clip, within
  noise of frame order.

## More Information

The screening numbers come from the issue and describe a local build with other changes of
[issue 584](https://github.com/martinfrancois/seizurecheck/issues/584) applied; the public revision
runs different code. Revisit this decision when a profile shows that the last few bands delay the
next stage on a multicore machine. That measurement should report how long the other workers wait
and how well the previous frame predicts band cost, on an input where most motion stays in one
part of the frame and on one where it moves across bands, and it should check partial final bands,
repeated frames and changes of scene. Any schedule must preserve the order in which the analyzer
combines results. Close the revisit with comparative timings if the scheduling work costs as much
time as it saves.
