---
status: accepted
date: 2026-11-15
decision-makers: ["implementing coding agent, under martinfrancois's standing instruction to have the pull requests reviewed and merged"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Sums over the whole frame are counted on the bands and carried down

Narrowed by [ADR 0371](0371-whole-frame-steps-of-the-flash-analysis-run-on-the-bands.md): the
densest window of a frame is searched on the bands too, in groups of 16 rows of positions joined
in row order.

## Context and Problem Statement

[ADR 0124](0124-work-on-a-frame-runs-in-bands-of-16-rows.md) put the work on each pixel on bands
of 16 rows and left the steps that need sums over the whole frame on one thread: the integral
images of the WCAG fine pattern test, of the Trace synchrony gate and of the windows of the area
limit, and the tests per pixel that read them. On 24 threads those steps held a large share of the
analysis thread's time: on the fast cuts clip of Big Buck Bunny (242 frames of 1920 by 1080, all
six rule sets, `main` at 16f6257, timers patched into a scratch build that no longer exists, load
5.6) the WCAG fine pattern test took 3.7 s and the synchrony gate 2.1 s of a 21.4 s analysis, with
the threads idle. An integral image sums every row with every row above, so a band can't finish
its sums alone. How do these sums move onto the bands without making a result depend on the
number of threads?

## Decision Drivers

* Every result is the same for every number of threads, by construction
  ([ADR 0053](0053-integer-photometry-and-pixel-counts-for-identical-verdicts.md)).
* `bands.rs` is the one place that splits a plane into bands (ADR 0124).
* Plain code ([ADR 0018](0018-cpu-only-and-a-benchmark-instead-of-a-speed-target.md)): no
  `unsafe`, no new dependency, no new shape of the pipeline.
* A gain must show in a measurement of the whole command.

## Considered Options

* Count each band on its own, then add what the bands above hold
* Keep the integral images on one thread

## Decision Outcome

Chosen option: "Count each band on its own, then add what the bands above hold", because it moves
every pass over the whole frame of these steps onto the bands with integer sums only, so the result
can't change, and it cut the CPU time of the analysis thread on the fast cuts clip on 24 threads
by 31%, from 17.4 s to 12.0 s. Waiting for a quiet machine, the fastest of 3 runs on 24 threads
took 16.2 s, at a load of 15 at its start, against 22.0 s on `main`, at a load of 11.

### Consequences

* Good, because the WCAG fine pattern test, the synchrony gate and the windows of the area limit no
  longer hold the threads idle for their passes over the whole frame.
* Good, because every sum is a sum of whole numbers in a fixed order of bands, so the
  integral image is the same on any number of threads.
* Bad, because each integral image is written twice, once per band and once to add the bands
  above, and the threads take part in two hand-outs per image: the CPU time of all threads, user
  and system, grew by 9.6 to 11.1% on three clips on 24 threads.
* Bad, because a step on bands waits for its slowest band: when other work keeps every processor
  busy, the wall time on 24 threads showed no gain.
* Neutral, because what reads single windows stays on one thread: the densest window of a frame,
  and the synchrony gate's test of each pixel against the windows that passed.

### Confirmation

`crates/seizurecheck-core/src/flash/window.rs` has
`every_rectangle_holds_the_members_counted_one_by_one_whatever_the_threads`, which compares every
rectangle of integral images of several sizes on 1, 2, 3 and 16 threads with a count pixel by
pixel. `every_number_of_threads_gives_the_same_analysis` in
`crates/seizurecheck-core/tests/flash/generated_digest.rs` compares the whole analysis on 1, 2, 3 and
16 threads.

## Pros and Cons of the Options

### Count each band on its own, then add what the bands above hold

`Integral::fill` counts the rows of each band of `Bands::of_grid` from 0 on the threads. One
thread then adds up the last row of each band, in the order of the bands, to what lies above each
band, and the threads add that to every row of their band.

* Good, because each step is a sum of whole numbers, so no order of the threads can change it.
* Good, because the fine pattern test's tests per pixel read only the finished images, so they
  can run on the same bands too, each band writing its own pixels.
* Bad, because the carry from band to band is one row per band on one thread, 68 rows at 1920 by
  1080.

### Keep the integral images on one thread

The state before: the analysis thread fills each integral image and tests every pixel while the
other threads wait.

* Good, because it is the simplest code.
* Bad, because those passes held 5.8 s of a 21.4 s analysis on 24 threads on the fast cuts clip,
  with the other threads idle.

## More Information

Measured on `main` at af3665b and the two commits of this change, built in the CI image and run
outside the container on an Intel Core Ultra 9 285 with 24 processors, shared with other work.
`docs/performance.md`, section "Sums over the whole frame on bands", holds the tables with the
load of each run.
