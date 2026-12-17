---
status: accepted
date: 2026-11-14
decision-makers: ["implementing coding agent, under martinfrancois's standing instruction to have the pull requests reviewed and merged"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The benchmark fails when the head takes a quarter longer than the base

Narrowed by [ADR 0405](0405-guard-feature-film-speed-against-a-pinned-baseline-in-ci.md): the
benchmark also guards 1080p25 feature-film `ParallelAnalyzer` core-analysis throughput
(`film_speed`, `<= 105%` for all six rule sets and `<= 115%` for Ofcom Annex 1) against a pinned
baseline commit, switches both `film_speed` and the ten existing microbenchmarks from
fastest-of-three to balanced ABBA blocks with adaptive confirmation, compares total time with the
pattern check for `uniform grey` (whose isolated pattern delta dropped below 0.1 ms/frame and into
flash-pass noise), and runs automatically on matching pull requests, pushes to `main` and a nightly
schedule.

## Context and Problem Statement

[ADR 0018](0018-cpu-only-and-a-benchmark-instead-of-a-speed-target.md) puts a benchmark in CI in
place of a speed target: it reports the measured speed and fails on a clear slowdown, and the
change that adds it must set and record what a clear slowdown is. The
[pattern model](../architecture/pattern-model.md#cost) adds the stripe and the noise frame of its
cost table as pattern cases, and [issue #53](https://github.com/martinfrancois/seizurecheck/issues/53)
the flat frame. Hosted runners differ in speed from one run to the next, and so does a shared
machine. What does the benchmark compare, and when does it fail?

## Decision Drivers

* No fixed speed number ([ADR 0018](0018-cpu-only-and-a-benchmark-instead-of-a-speed-target.md)).
* A change that makes the analysis clearly slower fails; noise between runs does not.
* The benchmark runs on a hosted runner as well as on a maintainer's machine.
* `ci/run` stays fast: a check of speed belongs there only if it adds under a minute to it.

## Considered Options

* The head against the base in the same job, failing above 5/4 of the base's time
* Thresholds in milliseconds per frame, recorded in the repository
* `criterion` and its test for a change
* The head against the base, failing above 11/10 of the base's time

## Decision Outcome

Chosen option: "The head against the base in the same job, failing above 5/4 of the base's time",
because both builds see the same machine and the same load, and a quarter is above the spread
between two runs of the same build.

* `cargo xtask benchmark <base> <head>` takes two directories with the `analysis_speed` and
  `pattern_speed` examples of `seizurecheck-core` built in release mode. Each of 3 rounds runs every
  measurement with the base build and then with the head build, 30 frames at 1920 by 1080 each.
  The fastest time of each build is compared, since other work on the machine slows a run down
  and never speeds it up. The time compared is the whole time per frame for `analysis_speed`, and
  the pattern check's own part of it for `pattern_speed`, so that the stages before the pattern
  check do not hide a slowdown of it.
* It reports milliseconds per frame, where ADR 0018 speaks of frames per second: the two give the
  same comparison, and the time per frame is also how the pattern model gives its targets.
* The measurements are all six rule sets on a still picture, flashes, the pan of SDR video and red
  flashes of PQ content on one thread, a still picture and the pan on four, and the pattern check
  of ITU-R BT.1702-3 on the flat frame, the stripes with a period of 20 pixels and the noise frame
  on one thread, and the noise frame on four. A machine with fewer than four processors runs the
  measurements on four threads with one per processor instead
  ([ADR 0128](0128-commands-that-run-side-by-side-share-the-processors-equally.md)).
* The job runs when someone starts `.github/workflows/benchmark.yml` by hand, against `main` or a
  ref they name. It does not run in `ci/run`: every measurement takes seconds, and it needs a
  release build of a second tree.

### Consequences

* Good, because no number has to fit every machine, and a runner that is slow today is slow for
  both builds.
* Good, because the pattern check has the three frames of its cost table as cases.
* Bad, because a slowdown under a quarter passes, and a run of small slowdowns can add up. Each
  pull request that claims a speed-up still records its own measurement in `docs/performance.md`.
* Bad, because nothing runs the benchmark on every change: hosted Actions cannot run on this
  private repository now, and the job waits for someone to start it.

### Confirmation

`xtask/src/benchmark.rs` tests that a head 5/4 as slow passes and one microsecond more fails, that
it reads the time compared from the lines of both examples, and runs the task on stand-in examples
that pass, fail and are missing.
One build compared with itself on the shared 24-core machine of `docs/performance.md`, at a load
of about 16, gave the head 89 to 104% of the base's time across the ten measurements, with the
pattern cases comparing the whole time per frame. With the pattern cases comparing the pattern
check's own part, as the benchmark does, the same comparison gave 99 to 107% at a load of 0.5 to
1.8. That part is the difference of two timings, so it can vary more under load than either; it
has not been measured under load yet.

## Pros and Cons of the Options

### The head against the base in the same job, failing above 5/4 of the base's time

One job builds both, runs them in turn, and compares the fastest time of each.

* Good, because both builds run in turn under the same load.
* Bad, because it needs two builds, so it takes longer than a run of one.

### Thresholds in milliseconds per frame, recorded in the repository

Each measurement has a time per frame in the repository that the head must stay under.

* Good, because one build is enough.
* Bad, because a hosted runner, a laptop and a shared 24-core machine give different times for the
  same build, so the number fits one machine at best, and ADR 0018 rules out a fixed number.

### `criterion` and its test for a change

The `criterion` crate samples each measurement many times and tests whether the head differs from
the base it saved.

* Good, because it reports the spread of its samples and tests for a change.
* Bad, because its test assumes runs without other work on the machine, a frame at 1920 by 1080
  takes up to half a second so enough samples take minutes per measurement, and it adds a
  dependency for what three rounds and a minimum already do.

### The head against the base, failing above 11/10 of the base's time

As the chosen option, with a limit of a tenth instead of a quarter.

* Good, because it catches smaller slowdowns.
* Bad, because one build compared with itself on the shared machine came out 12% apart on one
  measurement, 141.2 against 125.6 ms per frame, so a limit of a tenth would fail on noise
  whenever the slower run falls on the head.

## More Information

[docs/performance.md](../performance.md#benchmark) says how to run the benchmark and holds the
figures of the pattern frames.
