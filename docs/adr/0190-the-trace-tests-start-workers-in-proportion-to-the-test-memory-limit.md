---
status: accepted
date: 2026-11-16
decision-makers: ["implementing coding agent, under martinfrancois's standing instruction to have the pull requests reviewed and merged"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The Trace tests start workers in proportion to the test memory limit

## Context and Problem Statement

The Trace tests of the core's flash test program (`tests/flash/trace.rs`) analyse 334 of Trace's
videos, all 1920 by 1080 sRGB, once for the program. Four threads shared them at any memory limit.
Each analysis waits until it fits under the limit
([ADR 0118](0118-the-flash-tests-analyse-without-the-pattern-check-within-a-1-8-gb-limit.md),
[ADR 0187](0187-the-memory-limit-of-the-test-analyses-can-be-raised-from-the-environment.md)) and
takes its memory's share of the processors
([ADR 0129](0129-a-test-analysis-takes-its-memory-s-share-of-the-processors.md)). By the estimate
in `tests/flash/support.rs`, the videos come in three sizes:

| Sets | Videos | Rule sets | Estimate |
| --- | --- | --- | --- |
| `30fps_alternating_01` | 16 | all six | 1,157 MB |
| `broadcast_*` | 122 | ITU-R, Ofcom, ISO and NHK/JBA | 896 MB |
| `trace24_*` and `wcagc_*` | 196 | one | 276 MB |

Under 5,400 MB on 24 processors, four broadcast analyses take 3 threads each, 12 processors, and
four of the small ones take one thread each, 4 processors, though the limit holds six and
nineteen of them. How many threads should share the videos, so that a larger limit is used and
an unset one changes nothing?

## Decision Drivers

* Hosted CI and anyone who sets nothing see no change: four threads under 1.8 GB.
* One mechanism: the count comes from the limit that `tests/memory_limit/mod.rs` reads, with no
  second variable.
* No test changes what it checks, and no pinned result moves.
* Each analysis still takes its memory's share of the processors, at least one thread (ADR 0129).

## Considered Options

* Four threads per 1.8 GB of the limit
* As many threads as the limit holds broadcast analyses
* As many threads as the limit holds of the smallest analysis
* Four threads, as before

## Decision Outcome

Chosen option: "Four threads per 1.8 GB of the limit", because it is the only option that keeps
four threads when the variable is unset and still grows with the limit.

* `analyse_side_by_side` in `tests/flash/support.rs` shares a list of analyses among its threads.
  Their number is `WORKERS_AT_THE_DEFAULT_LIMIT`, four, times the limit over 1.8 GB, rounded down,
  at least one and no more than there are items. It scales the count as `tests/pattern/support.rs`
  scales its pixels (ADR 0187), so under 1.8 GB the count is exactly the old one. `results()` in
  `tests/flash/trace.rs` goes through it.
* Under 5,400 MB that is 12 threads: four of the largest analyses at once on 5 threads each, six
  broadcast analyses on 3 threads each, the most the limit holds, and twelve small ones on one
  thread each.

### Consequences

* Good, because under 5,400 MB the flash program took 169 to 186 s against 213 to 286 s on
  `main`, 13 to 41% less in each of three pairs run one after the other, and kept 14 to 15
  processors busy on average where `main` kept 9 to 11.
* Good, because under the default limit four threads share the videos, and the limits and the
  thread counts are those of `main`.
* Bad, because the peak memory of the flash program under 5,400 MB rose from 3.68 to 3.74 GB on
  `main` to 3.71 to 3.89 GB, still below the limit.
* Bad, because a large limit on few processors starts more analyses of one thread each than there
  are processors, such as twelve on 8 processors under 5,400 MB. ADR 0129 already lets a test
  analysis take one thread whatever its share; a machine with few processors should set a smaller
  limit.
* Neutral, because the CPU time stayed in the range of `main`: 2,553 to 2,653 s against 2,272 to
  2,704 s.
* Neutral, because the small analyses still leave processors idle under a large limit: twelve at
  once where the limit holds nineteen.

### Confirmation

The tests in `support::tests` of the flash program check four threads under 1.8 GB, twelve under
5.4 GB and one under 400 MB. The result digest in `tests/flash/result_digest.rs` and
`every_trace_expectation_is_met_or_listed_as_not_met` in `tests/flash/trace.rs` pin the results at
any limit.

## Pros and Cons of the Options

### Four threads per 1.8 GB of the limit

The count is four times the limit over 1.8 GB, rounded down, at least one.

* Good, because an unset limit keeps exactly four threads.
* Good, because it is the rule the pattern program already follows for its pixels.
* Bad, because under a large limit the small analyses still run fewer at once than fit.

### As many threads as the limit holds broadcast analyses

The count is the limit over 896 MB, as
[issue 153](https://github.com/martinfrancois/seizurecheck/issues/153) proposed.

* Good, because under 5,400 MB it starts six, as many broadcast analyses as fit.
* Bad, because under 1.8 GB it starts two, so the 196 small analyses run two at once where four ran
  before, on hosted CI too.

### As many threads as the limit holds of the smallest analysis

The count is the limit over 276 MB.

* Good, because the limit, not the count, then decides every size of analysis.
* Bad, because under 1.8 GB it starts six, a change for hosted CI.

### Four threads, as before

Four threads share the videos at any limit.

* Good, because nothing changes.
* Bad, because a larger limit leaves half the processors or more idle during the longest test of
  the flash program.

## More Information

Measured on 16 November 2026 in the CI container on an x86-64 Linux machine with 24 processors and
30 GB, shared with other work, with the script and method of ADR 0187: `cargo test -q --locked -p
seizurecheck-core --test flash` after a build, wall time of the run, CPU time as user plus system time
of cargo and the test program, peak memory as the highest `VmHWM` of the test program sampled every
half second, and the one-minute load average at the start and the end. `main` is 237da41. Each pair
ran `main` and then this change, one after the other. Every run passed all its tests; this change
has three tests more, those of `support::tests`. Peak memory is in decimal gigabytes. The busy
processors are the CPU time over the wall time.

| Limit (MB) | Pair | Tree | Wall (s) | CPU (s) | Busy processors | Peak (GB) | Load at start, end |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 5,400 | 1 | `main` | 286 | 2,704 | 9.5 | 3.74 | 19.76, 12.40 |
| 5,400 | 1 | change | 169 | 2,553 | 15.1 | 3.71 | 12.40, 17.22 |
| 5,400 | 2 | `main` | 224 | 2,299 | 10.3 | 3.68 | 17.22, 8.40 |
| 5,400 | 2 | change | 171 | 2,586 | 15.1 | 3.83 | 8.40, 15.35 |
| 5,400 | 3 | `main` | 213 | 2,272 | 10.7 | 3.72 | 15.35, 7.37 |
| 5,400 | 3 | change | 186 | 2,653 | 14.3 | 3.89 | 7.37, 19.59 |
| 1,800 | 1 | `main` | 701 | 3,163 | 4.5 | 2.00 | 65.09, 66.62 |
| 1,800 | 1 | change | 571 | 2,907 | 5.1 | 1.97 | 66.62, 21.48 |

Under the default limit both trees start four threads, so the pair there checks only that nothing
broke; the load fell from 67 to 21 during the second run, which explains its shorter time. At
5,400 MB each run of this change started where the run of `main` before it ended, at a lower load
in all three pairs, partly the decay of that run's own load. The busy processors, which the load
changes less, rose from 9 to 11 to 14 to 15. The
largest number of Trace analyses at once follows from the limit and the estimates, not from the
load: under 5,400 MB, `main` ran four of each size, and this change runs four of the 1,157 MB
analyses, six of the 896 MB ones and twelve of the 276 MB ones.
