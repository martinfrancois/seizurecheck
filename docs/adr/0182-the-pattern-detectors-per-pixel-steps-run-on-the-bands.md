---
status: accepted
date: 2026-11-16
decision-makers: ["implementing coding agent, under martinfrancois's standing instruction to have the pull requests reviewed and merged"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The pattern detector's per-pixel steps run on the bands

## Context and Problem Statement

[ADR 0124](0124-work-on-a-frame-runs-in-bands-of-16-rows.md) left the pattern detector's steps
after its frame map on one thread. Three of them go over every pixel of the frame, once per
detector and frame: recording the frames at which each pixel first and last was a pattern pixel,
following the motion of the pattern by comparing each pixel with the frame before, and summing the
pattern pixels of each tile for the pattern area. Under all six rule sets three detectors run, so
the analysis thread makes nine such passes per frame while the other threads wait. Once
[ADR 0181](0181-sums-over-the-whole-frame-are-counted-on-the-bands-and-carried-down.md) moved the
integral images onto the bands, these passes were the largest work left on the analysis thread
that goes over every pixel. Can they move onto the bands without making a result depend on the
number of threads?

## Decision Drivers

* Every result is the same for every number of threads, by construction
  ([ADR 0053](0053-integer-photometry-and-pixel-counts-for-identical-verdicts.md)).
* `bands.rs` is the one place that splits a plane into bands (ADR 0124).
* Plain code ([ADR 0018](0018-cpu-only-and-a-benchmark-instead-of-a-speed-target.md)): no
  `unsafe`, no new dependency, no new shape of the pipeline.
* A gain must show in a measurement of the whole command.

## Considered Options

* Run the passes on the bands, each band counting its own tiles
* Keep the passes on one thread

## Decision Outcome

Chosen option: "Run the passes on the bands, each band counting its own tiles", because each pixel
writes its own entries only, and the counts per tile are whole numbers, minima and maxima, which
combine to the same result in any order. On the fast cuts clip of Big Buck Bunny on 24 threads it
cut the CPU time of the analysis thread from 10.1 to 18.0 s to 6.7 to 7.7 s, in four rounds at
loads of 12 to 57, and on the forest clip at 3840 by 2160 from 90.7 to 28.9 s, with a wall time 25%
shorter.

### Consequences

* Good, because the threads no longer wait while the analysis thread goes over every pixel nine
  times per frame.
* Good, because a tile's counts are whole numbers, minima and maxima combined in the order of the
  bands, so the patterns found are the same on any number of threads.
* Bad, because a tile can lie in several bands, so each band keeps counts for the tiles it reaches
  and the analysis thread adds them up. The user CPU time of all threads stayed within the spread
  between runs: on the forest clip 1,066.6 s on `main` against 1,022.6 and 1,069.7 s in two runs.
* Neutral, because the class of each tile, joining tiles into patterns and the measurement of each
  pattern still run on one thread. They go over tiles and patterns, not pixels.

### Confirmation

`the_patterns_are_the_same_on_any_number_of_threads` in `crates/seizurecheck-core/src/pattern/area.rs`
and `the_window_is_the_same_on_any_number_of_threads` in
`crates/seizurecheck-core/src/pattern/motion.rs` take frames whose tiles cross the edges of the bands or
are taller than a band. They compare the patterns, and the pattern pixels and returned pixels per
tile of the newest frame, with values worked out apart from the code, and the results on 1, 2, 3 and
16 threads with each other. `every_number_of_threads_gives_the_same_analysis_of_patterns` in
`crates/seizurecheck-core/tests/pattern/synthetic.rs` and
`every_number_of_threads_gives_the_same_analysis` in
`crates/seizurecheck-core/tests/flash/generated_digest.rs` compare whole analyses on several numbers of
threads.

## Pros and Cons of the Options

### Run the passes on the bands, each band counting its own tiles

Each band writes its own pixels' frames and pending stripe moves, and counts the tiles its rows
reach, from its first tile on. The analysis thread adds the bands' counts per tile in the order of
the bands. A pixel's neighbours along its stripe are read from the whole frame, across the edges of
the band.

* Good, because no count depends on the order of the threads.
* Bad, because each band holds counts for the tiles it reaches, and these are allocated per frame.

### Keep the passes on one thread

The state before: the analysis thread goes over every pixel in each pass while the other threads
wait.

* Good, because it is the simplest code.
* Bad, because under all six rule sets that is nine passes over every pixel per frame.

## More Information

Measured on `main` at 28eee44 and the two commits of this change, built in the CI image and run
outside the container on an Intel Core Ultra 9 285 with 24 processors, shared with other work.
`docs/performance.md`, section "The pattern detector's passes over every pixel on bands", holds the
tables with the load of each run.
