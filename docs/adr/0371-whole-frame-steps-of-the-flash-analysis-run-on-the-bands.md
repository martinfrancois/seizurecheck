---
status: accepted
date: 2026-12-09
decision-makers: ["implementing coding agent, under martinfrancois's standing instruction to have the pull requests reviewed and merged"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Whole-frame steps of the flash analysis run on the bands

## Context and Problem Statement

[Issue 584, a feature-length film checked in a reasonable time](https://github.com/martinfrancois/seizurecheck/issues/584),
asks for a 90-minute film at 1920 by 1080 to be checked in 30 minutes or less, about 72
frames per second. On `main` at 33929125, the first 150 s of Sintel (1920 by 818, 24 fps) with all
six rule sets on 8 threads ran at 11.5 frames per second. A profile of the cycles in user mode put
about 70 s of the 313.9 s on the analysis thread. The threads of the bands get their work only from
the analysis thread, which waits for them to finish, so they have none while it runs a step of its
own.
Four of the largest steps there were copies and clears of whole planes (19.5 s in `memmove` and
`memset`), the origins of the turning-point stages (9.3 s), the search for the densest window
(8.9 s) and the counts of the scene changes (4.0 s); the per-tile sums of the pattern motion window
(9.5 s) and the red cohorts (7.2 s) were among them too. Each of the four reads or writes every
pixel of the frame, or every position of a window, in row order. Can they run on the bands without making
a result depend on the number of threads?

## Decision Drivers

* Every result is the same for every number of threads, by construction
  ([ADR 0053](0053-integer-photometry-and-pixel-counts-for-identical-verdicts.md)).
* `bands.rs` is the one place that splits a plane into bands
  ([ADR 0124](0124-work-on-a-frame-runs-in-bands-of-16-rows.md)).
* Plain code ([ADR 0018](0018-cpu-only-and-a-benchmark-instead-of-a-speed-target.md)): no
  `unsafe`, no new dependency.
* No more memory, and a gain that shows in a measurement of the whole command on real footage.

## Considered Options

* Each step on the bands, combined in band order
* Keep the steps on the analysis thread

## Decision Outcome

Chosen option: "Each step on the bands, combined in band order", because each of the four steps
writes only the pixels of its own band, or returns counts or places that are combined in band
order:

* `Bands::copy` and `Bands::fill` copy and clear a plane band by band. Each band writes only its
  own pixels, so the plane is the same.
* The origin of a pixel of a turning-point stage reads only that pixel's state and transition, so
  each band takes its origins right after its transitions.
* The counts of the pixels that take part in a scene change are integers added up in band order.
* The densest window searches the rows of positions in groups of 16 rows. Each group keeps its
  first place in row order with the most pixels, if any of its places holds one, and the groups
  are joined in row order, a later group's place replacing the one before only when it holds
  more. That is the place the search in row order on one thread finds; joined in another order,
  two groups with equally many pixels could give the later place.

On the first 60 s of Sintel on 8 threads, three runs of each build in turn, the wall time went
from 123.76 s to 111.90 s at the fewest, 9.6% less, and from 126.61 s to 111.92 s at the median,
11.6% less, with the same reports and a peak 0.2% lower.

### Consequences

* Good, because the threads of the bands no longer wait for these steps.
* Bad, because a copy or a clear now hands out one job per band where the analysis thread did it in
  one call. On one thread the bands run one after the other on the calling thread, which adds the
  handing out to the same copying. A copy or clear into a plane that grows still writes the new
  values on the analysis thread first; that happens when the frame size is first seen and when the
  synchrony gate takes a plane while it has none spare.
* Neutral, because the rest of admission (the scans of the transitions for a direction, the
  synchrony gate's per-frame bookkeeping), the rest of the red cohorts and the per-tile sums of the
  pattern motion window still run on the analysis thread.

### Confirmation

`a_copy_and_a_fill_reach_every_value_whatever_the_threads` in
`crates/seizurecheck-core/src/bands.rs` and
`the_densest_window_is_the_first_in_row_order_whatever_the_threads` in
`crates/seizurecheck-core/src/flash/window.rs` check the copy, the clear and the densest window on
1, 2, 3 and 16 threads, the latter with two equally dense places in two groups and with a denser
place in the later group. `every_number_of_threads_gives_the_same_analysis` in
`crates/seizurecheck-core/tests/flash/generated_digest.rs` compares whole analyses on several
numbers of threads, and the pinned report digests of the tests and of the real footage stay as
they are.

## Pros and Cons of the Options

### Each step on the bands, combined in band order

Each band copies, clears, takes the origins of and counts its own rows, and the densest window
searches groups of 16 rows of positions, all on the threads of the bands, as the Decision Outcome
describes.

* Good, because the four steps take their share of the threads.
* Bad, because the densest window's groups of rows of positions are not the bands of the frame:
  a position's window reaches into the rows below it.

### Keep the steps on the analysis thread

The state before: the analysis thread copies and clears the planes, takes the origins, counts the
scene changes and searches every window position in row order while the threads of the bands wait.

* Good, because it is the simplest code.
* Bad, because the four steps took about 42 s of the analysis thread's 70 s in the profile, while
  the threads of the bands waited.

## More Information

`docs/performance.md`, section "Whole-frame steps of the flash analysis on the bands", holds the
profile, the measurements and the attempts that were dropped.
