---
status: accepted
date: 2026-12-01
decision-makers: ["implementing coding agent, under martinfrancois's standing instruction to have the pull requests reviewed and merged"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The reading of bounded flat stripes runs on the bands

## Context and Problem Statement

[ADR 0281](0281-count-observed-turns-of-bounded-flat-stripes.md) added a reading of bounded flat
stripes to each pattern detector. It reads every row and every column of the frame, finds the
runs of evenly spaced edges between two levels, matches each with the line's runs of the frame
before, and claims the pixels between two edges that both moved. It ran on the analysis thread
while the threads of the bands waited.

A profile of the `seizurecheck` command on `main` at a9614129, on the fast cuts clip of Big Buck
Bunny with all six rule sets on 4 threads, sampling the cycles in user mode, put 12.2% of all
cycles on the analysis thread. 8.1% of all cycles were in the pattern detector's scan on that
thread, and line tables put nearly all of them in this reading, three detectors' worth per frame.
That was the largest step on the analysis thread. Can it run on the bands without making a claim depend on the number
of threads?

## Decision Drivers

* Every result is the same for every number of threads, by construction
  ([ADR 0053](0053-integer-photometry-and-pixel-counts-for-identical-verdicts.md)).
* `bands.rs` is the one place that splits a plane into bands
  ([ADR 0124](0124-work-on-a-frame-runs-in-bands-of-16-rows.md)).
* Plain code ([ADR 0018](0018-cpu-only-and-a-benchmark-instead-of-a-speed-target.md)): no
  `unsafe`, no new dependency, no new shape of the pipeline.
* A gain must show in a measurement of the whole command.

## Considered Options

* Columns in groups of 16 on the threads, then each band its rows and its pixels' claims
* The same, with each band walking the runs of every column
* Keep the reading on one thread

## Decision Outcome

Chosen option: "Columns in groups of 16 on the threads, then each band its rows and its pixels'
claims", because a line reads only its own samples and its own runs of the frame before, and a
pixel's claim is the union of one bit from its row and one bit from its column, so no claim
depends on which thread read which line. On the fast cuts clip on 4 threads the wall time went
from 64.5 and 61.2 s to 56.1 and 47.1 s in two rounds, and on the first 2 s of the forest clip at
3840 by 2160 from 137.6 and 139.0 s to 106.7 and 107.1 s, with the same reports.

### Consequences

* Good, because the threads no longer wait while the analysis thread reads every row and column
  three times per frame.
* Bad, because a column's claims can fall in any band, so each band looks up the columns that
  have a run that turned within the turn memory and writes only its own rows of them.
* Bad, because the instructions in user mode grew by 0.005% to 0.33% on one thread and by 0.63%
  on the two clips on 4 threads. The processor time of the forest clip fell, 404.6 and 408.8 s
  against 377.9 and 381.6 s, and that of the fast cuts rose in one round and fell in the other,
  175.8 and 166.9 s against 186.5 and 159.0 s.

### Confirmation

`every_number_of_threads_claims_the_pixels_between_the_edges_that_turned` in
`crates/seizurecheck-core/src/pattern/detector/plateau.rs` moves stripes one sample and back, along
the rows and along the columns, in planes 1 and 20 lines across, and checks every pixel on 1, 2,
3 and 16 threads: the turn claims samples 10 to 84 of every moving line, with bit 1 on a row and
bit 2 on a column, for two frames, and nothing else is claimed. One line in the second band or
group holds still and claims nothing. Along the columns the claims reach into all six bands of the
88 rows, the last of them 8 rows.
`every_number_of_threads_gives_the_same_analysis_of_patterns`
in `crates/seizurecheck-core/tests/pattern/synthetic.rs` compares whole analyses on several numbers of
threads, and the pinned report digests of the tests and the real footage stay as they are.

## Pros and Cons of the Options

### Columns in groups of 16 on the threads, then each band its rows and its pixels' claims

The columns go to the threads in groups of 16, as the scan hands out the lines of a direction
([ADR 0126](0126-the-pattern-scan-hands-out-16-lines-of-a-direction-at-a-time.md)), and each
keeps its runs. Then each band reads its rows, writes its rows' claims, and writes the claims of
the columns that cross it.

* Good, because both passes over the frame spread over the threads.
* Bad, because the columns are read before the rows, so the two halves are two hand-outs.

### The same, with each band walking the runs of every column

Each band goes through the runs of all columns of the frame to find the stretches that reach into
its rows.

* Good, because it needs no list of the columns that turned.
* Bad, because every band reads every column's runs, most of which claim nothing. Against `main`
  it counted 1.18% more instructions on the fast cuts on 4 threads where the chosen option counts
  0.63% more, and 2.06% more on the noise frame of `pattern_speed` on one thread where the chosen
  option counts 0.20% more.

### Keep the reading on one thread

The state before: the analysis thread reads every row and every column of the frame and writes
the claims while the other threads wait.

* Good, because it is the simplest code.
* Bad, because under all six rule sets that is three passes over every row and every column per
  frame on one thread.

## More Information

Measured on `main` at a9614129 and this change, built in the CI image and run in turn in
the `seizurecheck-perf-profile` container on 4 processors that no other work used, of an Intel Core
Ultra 9 285 whose other 20 processors ran other work. `docs/performance.md`, section "The reading
of bounded flat stripes on bands", holds the profile and the tables.
